//! Only accept a single, typed shell argument. No shell, tracker contact or metainfo upload.
use serde_json::{json, Value};
use sha1::{Digest, Sha1};
use std::{collections::VecDeque, fs::File, io::Read, path::Path, sync::Mutex};
type Check<T> = Result<T, &'static str>;
const BAD: &str = "种子文件不完整或格式有误";
const V2: &str = "夸克离线接口需要 BTIH，暂不支持纯 v2 种子。请使用 v1 或混合种子。";
const MAX: u64 = 16 * 1024 * 1024;

#[derive(Default)]
pub struct Inbox(Mutex<VecDeque<(String, String)>>);
impl Inbox {
    pub fn push(&self, args: &[String]) {
        if args.len() <= 1 {
            return;
        }
        let item = match args {
            [_, kind, arg] if (kind == "--magnet" || kind == "--torrent") && arg.len() <= 32768 => {
                (kind.clone(), arg.clone())
            }
            _ => ("invalid".into(), String::new()),
        };
        let mut q = self.0.lock().unwrap();
        if q.len() < 16 && !q.contains(&item) {
            q.push_back(item)
        }
    }
    pub fn take(&self) -> Value {
        let Some((kind, arg)) = self.0.lock().unwrap().pop_front() else {
            return Value::Null;
        };
        let result = match kind.as_str() {
            "--magnet" => magnet(&arg).map(|m| json!({"magnet":m})),
            "--torrent" => torrent(&arg),
            _ => Err("一次只能打开一条磁链或一个种子文件"),
        };
        result.unwrap_or_else(|msg| json!({"error":msg}))
    }
}
fn magnet(s: &str) -> Check<String> {
    let bad = "无法识别磁链，请检查 BTIH。";
    if s.len() > 16384
        || s.chars().any(char::is_control)
        || !s
            .get(..8)
            .is_some_and(|v| v.eq_ignore_ascii_case("magnet:?"))
    {
        return Err(bad);
    }
    let url = url::Url::parse(s).map_err(|_| bad)?;
    let mut v2 = false;
    for (key, v) in url.query_pairs() {
        if !key.eq_ignore_ascii_case("xt") {
            continue;
        }
        let xt = v.to_ascii_lowercase();
        v2 |= xt.starts_with("urn:btmh:");
        if let Some(h) = xt.strip_prefix("urn:btih:") {
            if h.len() == 40 && h.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Ok(format!("magnet:?xt=urn:btih:{h}"));
            }
            if h.len() == 32
                && h.bytes()
                    .all(|b| b.is_ascii_lowercase() || matches!(b, b'2'..=b'7'))
            {
                return Ok(format!("magnet:?xt=urn:btih:{}", h.to_ascii_uppercase()));
            }
        }
    }
    Err(if v2 { V2 } else { bad })
}

// Scan bencode without deserializing payloads. Hash exactly the original info bytes.
struct Scan<'a> {
    b: &'a [u8],
    i: usize,
    left: usize,
}
impl<'a> Scan<'a> {
    fn head(&self) -> Check<u8> {
        self.b.get(self.i).copied().ok_or(BAD)
    }
    fn digits(&mut self, end: u8) -> Check<u64> {
        let start = self.i;
        while self.head()?.is_ascii_digit() {
            self.i += 1;
            if self.i - start > 20 {
                return Err(BAD);
            }
        }
        let bytes = &self.b[start..self.i];
        if bytes.is_empty() || self.head()? != end || (bytes.len() > 1 && bytes[0] == b'0') {
            return Err(BAD);
        }
        self.i += 1;
        std::str::from_utf8(bytes)
            .map_err(|_| BAD)?
            .parse()
            .map_err(|_| BAD)
    }
    fn bytes(&mut self) -> Check<&'a [u8]> {
        let n = usize::try_from(self.digits(b':')?).map_err(|_| BAD)?;
        let end = self.i.checked_add(n).ok_or(BAD)?;
        let s = self.b.get(self.i..end).ok_or(BAD)?;
        self.i = end;
        Ok(s)
    }
    fn number(&mut self) -> Check<u64> {
        if self.head()? != b'i' {
            return Err(BAD);
        }
        self.i += 1;
        self.digits(b'e')
    }
    fn skip(&mut self, level: usize) -> Check<()> {
        if level > 64 || self.left == 0 {
            return Err(BAD);
        }
        self.left -= 1;
        match self.head()? {
            b'i' => {
                self.i += 1;
                let neg = self.head()? == b'-';
                if neg {
                    self.i += 1
                }
                if self.digits(b'e')? == 0 && neg {
                    return Err(BAD);
                }
            }
            b'0'..=b'9' => {
                self.bytes()?;
            }
            t @ (b'd' | b'l') => {
                self.i += 1;
                while self.head()? != b'e' {
                    if t == b'd' {
                        self.bytes()?;
                    }
                    self.skip(level + 1)?;
                }
                self.i += 1
            }
            _ => return Err(BAD),
        }
        Ok(())
    }
    fn file_total(&mut self) -> Check<u64> {
        if self.head()? != b'l' || self.b.get(self.i + 1) != Some(&b'd') {
            return Err(BAD);
        }
        self.i += 1;
        let mut total = 0u64;
        while self.head()? != b'e' {
            if self.head()? != b'd' { return Err(BAD); }
            self.left = self.left.checked_sub(1).ok_or(BAD)?;
            self.i += 1;
            let mut length = None;
            while self.head()? != b'e' {
                if self.bytes()? == b"length" {
                    if length.replace(self.number()?).is_some() { return Err(BAD); }
                } else {
                    self.skip(2)?;
                }
            }
            self.i += 1;
            total = total.checked_add(length.ok_or(BAD)?).ok_or(BAD)?;
        }
        self.i += 1;
        Ok(total)
    }
    fn info(&mut self) -> Check<([u8; 20], bool)> {
        let start = self.i;
        if self.head()? != b'd' {
            return Err(BAD);
        }
        self.i += 1;
        let (mut name, mut private, mut v2) = (false, false, false);
        let (mut pieces, mut total, mut piece_len) = (None, None, None);
        while self.head()? != b'e' {
            match self.bytes()? {
                b"name" => name = !self.bytes()?.is_empty(),
                b"pieces" => {
                    let n = self.bytes()?.len();
                    if n % 20 != 0 || pieces.replace((n / 20) as u64).is_some() { return Err(BAD); }
                }
                b"piece length" => {
                    if piece_len.replace(self.number()?).is_some() { return Err(BAD); }
                }
                b"length" => {
                    if total.replace(self.number()?).is_some() { return Err(BAD); }
                }
                b"files" => {
                    if total.replace(self.file_total()?).is_some() { return Err(BAD); }
                }
                b"private" => private |= self.number()? != 0,
                b"meta version" => v2 = self.number()? == 2,
                _ => self.skip(0)?,
            }
        }
        self.i += 1;
        if v2 && pieces.is_none() {
            return Err(V2);
        }
        let size = total.ok_or(BAD)?;
        let per_piece = piece_len.filter(|n| *n > 0).ok_or(BAD)?;
        if !name || pieces != Some(size.div_ceil(per_piece)) {
            return Err(BAD);
        }
        Ok((Sha1::digest(&self.b[start..self.i]).into(), private))
    }
}
fn parse(bytes: &[u8]) -> Check<(String, bool)> {
    if !bytes.starts_with(b"d") {
        return Err(BAD);
    }
    let mut r = Scan {
        b: bytes,
        i: 1,
        left: 500000,
    };
    let mut found = None;
    while r.head()? != b'e' {
        if r.bytes()? == b"info" {
            if found.is_some() {
                return Err(BAD);
            }
            found = Some(r.info()?);
        } else {
            r.skip(0)?
        }
    }
    if r.i + 1 != bytes.len() {
        return Err(BAD);
    }
    let (hash, private) = found.ok_or(BAD)?;
    let hex = hash.iter().map(|b| format!("{b:02x}")).collect::<String>();
    Ok((format!("magnet:?xt=urn:btih:{hex}"), private))
}
fn torrent(arg: &str) -> Check<Value> {
    let path = Path::new(arg);
    let err = "请打开本地磁盘上的 .torrent 文件";
    let bytes = arg.as_bytes();
    if !path.is_absolute()
        || !bytes[0].is_ascii_alphabetic()
        || bytes.get(1) != Some(&b':')
        || arg[2..].contains(':')
        || !path
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("torrent"))
    {
        return Err(err);
    }
    let meta = path.symlink_metadata().map_err(|_| err)?;
    if !meta.is_file() {
        return Err(err);
    }
    let mut buf = Vec::new();
    File::open(path)
        .map_err(|_| err)?
        .take(MAX + 1)
        .read_to_end(&mut buf)
        .map_err(|_| err)?;
    if buf.len() as u64 > MAX {
        return Err("种子文件超过 16 MiB，无法解析");
    }
    let (link, private) = parse(&buf)?;
    Ok(json!({"magnet":link,"file":path.file_name().and_then(|s|s.to_str()),"private":private}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn encoded_and_extra() {
        let h = "183b68f910ff6d73eaac7e06d65042324b09c413";
        assert_eq!(
            magnet(&format!(
                "MAGNET:?tr=https://example.org&xt=urn%3Abtih%3A{h}&dn=abc"
            ))
            .unwrap(),
            format!("magnet:?xt=urn:btih:{h}")
        );
        assert!(magnet("magnet:?xt=urn:btih:ABCDEFGHIJKLMNOPQRSTUVWXYZ234567").is_ok());
        assert_eq!(magnet("magnet:?xt=urn:btmh:1220"), Err(V2));
        assert!(magnet("file:///C:/foo.torrent").is_err());
    }
    #[test]
    fn exact_bytes() {
        let info =
            b"d6:lengthi1e4:name1:x12:piece lengthi1e6:pieces20:123456789012345678907:privatei1ee";
        let raw = [&b"d8:announce3:abc4:info"[..], info, &b"e"[..]].concat();
        assert_eq!(
            parse(&raw),
            Ok((
                format!("magnet:?xt=urn:btih:{:x}", Sha1::digest(info)),
                true
            ))
        );
        for n in 0..raw.len() {
            assert!(parse(&raw[..n]).is_err())
        }
        assert!(parse(&[&b"d4:info"[..], info, b"4:info", info, b"e"].concat()).is_err());
        assert_eq!(parse(b"d4:infod12:meta versioni2eee"), Err(V2));
        assert!(parse(b"d99999999999999999999:x").is_err());
        assert!(parse(&[&b"d1:x"[..], &[b'l'; 1000]].concat()).is_err());
        assert!(parse(b"d4:infod5:filesld6:lengthi1eee12:meta versioni2e4:name1:x12:piece lengthi1e6:pieces20:12345678901234567890ee").is_ok());
    }
    #[test]
    fn shell_input() {
        let inbox = Inbox::default();
        inbox.push(&[
            "lite".into(),
            "--magnet".into(),
            "invalid".into(),
            "extra".into(),
        ]);
        assert!(inbox.take()["error"].is_string());
        assert!(inbox.take().is_null());
        assert!(torrent(r"\\example.org\foo.torrent").is_err());
        assert!(torrent(r"C:\temp\test:secret.torrent").is_err());
    }
}

#[cfg(test)]
#[path = "length_cases.rs"]
mod length_cases;

#[cfg(test)]
mod consistency {
    use super::parse;
    fn fixture(size: &str, hashes: usize) -> Vec<u8> {
        format!("d4:infod{size}4:name1:x12:piece lengthi4e6:pieces{}:{}ee",
                hashes*20,"z".repeat(hashes*20)).into_bytes()
    }
    #[test]
    fn fixed_size_pieces() {
        assert!(parse(&fixture("6:lengthi5e",2)).is_ok());
        assert!(parse(&fixture("6:lengthi5e",1)).is_err());
        assert!(parse(&fixture("6:lengthi1e",0)).is_err());
        assert!(parse(&fixture("6:lengthi4e",2)).is_err());
    }
    #[test]
    fn multi_file_pieces_cover_the_concatenation() {
        let two="5:filesld6:lengthi3eed6:lengthi2eee";
        assert!(parse(&fixture(two,2)).is_ok());
        assert!(parse(&fixture(two,1)).is_err());
        assert!(parse(&fixture("5:filesld6:lengthi3eei1ee",1)).is_err());
        assert!(parse(&fixture("5:filesld6:lengthi18446744073709551615eed6:lengthi1eee",1)).is_err());
    }
    #[test]
    fn ambiguous_lengths_are_rejected() {
        assert!(parse(&fixture("6:lengthi1e6:lengthi2e",1)).is_err());
        assert!(parse(&fixture("5:filesld6:lengthi1e6:lengthi2eee",1)).is_err());
    }
}
