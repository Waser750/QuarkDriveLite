//! Original file bytes for Lite's local renderers. The cloud-transcoded players
//! and optional upstream preview settings are independent of these grants.
use super::{bad, gone, range, validated_url, Part, IDLE, SEGMENT};
use crate::{features::Activity, Core, DownloadHandoff, Error, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use reqwest::header;
use serde_json::Value;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::{Mutex, Semaphore};

pub(crate) struct Original {
    id: String,
    generation: u64,
    fid: String,
    size: u64,
    media: Option<&'static str>,
    extension: String,
    touched: std::sync::Mutex<Instant>,
    active: Activity,
    slots: Semaphore,
    signed: Mutex<Arc<DownloadHandoff>>,
}

// Only these inert types are served to audio/video. All other files can only
// be read as bytes over IPC, never navigated to as a document in the webview.
fn media_type(name: &str) -> Option<&'static str> {
    Some(match name.rsplit_once('.')?.1.to_ascii_lowercase().as_str() {
        "mp4" | "m4v" | "mp4v" | "f4v" => "video/mp4",
        "mov" | "qt" => "video/quicktime",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "ogv" => "video/ogg",
        "3gp" | "3gpp" => "video/3gpp",
        "3g2" => "video/3gpp2",
        "avi" => "video/x-msvideo",
        "mpg" | "mpeg" => "video/mpeg",
        "ts" | "m2ts" => "video/mp2t",
        "flv" => "video/x-flv",
        "wmv" => "video/x-ms-wmv",
        "mp3" | "mp2" | "mpga" => "audio/mpeg",
        "m4a" | "m4b" | "m4p" => "audio/mp4",
        "wav" | "wave" => "audio/wav",
        "flac" => "audio/flac",
        "aac" => "audio/aac",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "weba" => "audio/webm",
        "amr" => "audio/amr",
        "aiff" | "aif" => "audio/aiff",
        "wma" => "audio/x-ms-wma",
        "mka" => "audio/x-matroska",
        _ => return None,
    })
}

impl Original {
    pub(crate) fn revoke(&self) {
        self.active.cancel();
    }

    fn alive(&self, renew: bool) -> bool {
        let mut touched = self.touched.lock().unwrap_or_else(|e| e.into_inner());
        if touched.elapsed() >= IDLE {
            self.revoke();
            return false;
        }
        if renew {
            *touched = Instant::now();
        }
        true
    }

    async fn read(&self, core: &Core, offset: u64, length: u64) -> Result<Vec<u8>> {
        if !(1..=SEGMENT).contains(&length) || length > self.size.saturating_sub(offset) {
            return Err(Error::new("PREVIEW_RANGE", "预览范围超出文件大小"));
        }
        let read = self.active.run(async {
            let _slot = self.slots.acquire().await.map_err(|_| gone())?;
            let mut signed = self.signed.lock().await.clone();
            let end = offset + (length - 1);
            for attempt in 0..=1 {
                let response = self.request(core, &signed, offset, end).await?;
                match response.status().as_u16() {
                    401 | 403 | 404 | 410 if attempt == 0 => {
                        drop(response);
                        // Only the first reader encountering an expired URL
                        // should mint a new URL and cookie snapshot.
                        let mut current = self.signed.lock().await;
                        if Arc::ptr_eq(&current, &signed) {
                            let next = core.original_source(self.generation, &self.fid).await?;
                            if next.size.is_some_and(|n| n != self.size)
                                || signed.md5.is_some() && signed.md5 != next.md5
                            {
                                return Err(Error::new("PREVIEW_CHANGED", "文件已更改，请重新打开"));
                            }
                            *current = Arc::new(next);
                        }
                        signed = current.clone();
                    }
                    _ => {
                        let data = checked_body(response, offset, end, self.size, &self.extension).await?;
                        core.ensure_session(self.generation)?;
                        core.original(&self.id)?;
                        return Ok(data);
                    }
                }
            }
            Err(bad())
        });
        tokio::time::timeout(Duration::from_secs(45), read)
            .await
            .map_err(|_| Error::new("TIMEOUT", "预览读取超时，请稍后重试"))?
            .map_err(|err| if err.code == "FEATURE_DISABLED" { gone() } else { err })
    }

    async fn request(
        &self,
        core: &Core,
        signed: &DownloadHandoff,
        start: u64,
        end: u64,
    ) -> Result<reqwest::Response> {
        let mut url = validated_url(&signed.url)?;
        let client = core.http_client();
        for _ in 0..=5 {
            core.ensure_session(self.generation)?;
            let mut request = client
                .get(url.clone())
                .timeout(Duration::from_secs(30))
                .header(header::REFERER, "https://pan.quark.cn/")
                .header(header::ACCEPT_ENCODING, "identity")
                .header(header::RANGE, format!("bytes={start}-{end}"));
            let cookie = signed.cookie_header_for_url(&url);
            if !cookie.is_empty() {
                let mut value = header::HeaderValue::from_str(&cookie).map_err(|_| bad())?;
                value.set_sensitive(true);
                request = request.header(header::COOKIE, value);
            }
            let response = request.send().await.map_err(crate::network_error)?;
            if !matches!(response.status().as_u16(), 301 | 302 | 303 | 307 | 308) {
                return Ok(response);
            }
            let location = response.headers().get(header::LOCATION)
                .and_then(|h| h.to_str().ok()).ok_or_else(bad)?;
            url = validated_url(url.join(location).map_err(|_| bad())?.as_str())?;
        }
        Err(bad())
    }
}

async fn checked_body(
    mut response: reqwest::Response,
    offset: u64,
    end: u64,
    size: u64,
    ext: &str,
) -> Result<Vec<u8>> {
    let length = end - offset + 1;
    let headers = response.headers();
    let expected = format!("bytes {offset}-{end}/{size}");
    let mut ranges = headers.get_all(header::CONTENT_RANGE).iter();
    let matches_range = match response.status().as_u16() {
        206 => ranges.next().is_some_and(|v| v == expected.as_str()) && ranges.next().is_none(),
        200 => offset == 0 && length == size && !headers.contains_key(header::CONTENT_RANGE),
        _ => false,
    };
    // Login/error pages must not be mistaken for a media or document segment.
    let mime = headers.get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(';').next())
        .unwrap_or("").trim().to_ascii_lowercase();
    if !matches_range
        || response.content_length().is_some_and(|n| n != length)
        || headers.get_all(header::CONTENT_ENCODING).iter()
            .any(|v| !v.as_bytes().eq_ignore_ascii_case(b"identity"))
        || mime == "text/html" && !matches!(ext, "html" | "htm")
        || mime == "application/json" && !matches!(ext, "json" | "jsonl" | "ndjson" | "geojson" | "ipynb")
    {
        return Err(bad());
    }
    let length = length as usize;
    let mut bytes = Vec::with_capacity(length);
    while let Some(chunk) = response.chunk().await.map_err(crate::network_error)? {
        if chunk.len() > length - bytes.len() {
            return Err(bad());
        }
        bytes.extend_from_slice(&chunk);
    }
    if bytes.len() != length {
        return Err(bad());
    }
    Ok(bytes)
}

impl Core {
    async fn original_source(&self, generation: u64, fid: &str) -> Result<DownloadHandoff> {
        // Use the same signed request snapshot as downloads, without consuming
        // any one-shot offline transfer target or adding a queue entry.
        let endpoint = crate::api_url("/1/clouddrive/file/download", &[])?;
        let source = self.download_handoff_at_url(generation, fid, endpoint).await?;
        validated_url(&source.url)?;
        Ok(source)
    }

    pub async fn open_original_preview(&self, file: &Value) -> Result<(String, u64)> {
        let fid = file["fid"].as_str()
            .filter(|s| !s.trim().is_empty() && s.len() <= 256 && file["dir"] != true)
            .ok_or_else(bad)?;
        let name = file["name"].as_str().filter(|n| !n.is_empty()).ok_or_else(bad)?;
        let generation = self.session_generation();
        self.account_key().ok_or_else(|| Error::new("NEED_LOGIN", "请先登录夸克网盘"))?;
        let source = self.original_source(generation, fid).await?;
        let listed = file["size"].as_u64().filter(|_| file["sizeKnown"] != false);
        let size = source.size.or(listed).filter(|v| *v <= (1 << 53) - 1).ok_or_else(bad)?;
        let changed = source.md5.as_deref().zip(file["md5"].as_str())
            .is_some_and(|(fresh, old)| !old.is_empty() && !fresh.eq_ignore_ascii_case(old));
        if changed || listed.is_some_and(|n| n != size) {
            return Err(Error::new("PREVIEW_CHANGED", "文件已更改，请刷新文件列表"));
        }
        let id = uuid::Uuid::new_v4().simple().to_string();
        let grant = Arc::new(Original {
            id: id.clone(),
            generation,
            fid: fid.to_owned(),
            size,
            media: media_type(name),
            extension: name.rsplit_once('.').map(|(_, ext)| ext.to_ascii_lowercase()).unwrap_or_default(),
            touched: std::sync::Mutex::new(Instant::now()),
            slots: Semaphore::new(3),
            active: Activity::default(),
            signed: Mutex::new(Arc::new(source)),
        });
        let mut state = self.lock_state();
        if generation != state.session_generation || state.document["expired"] == true {
            return Err(gone());
        }
        state.originals.retain(|g| g.alive(false));
        if state.originals.len() >= 4 {
            state.originals.remove(0).revoke();
        }
        state.originals.push(grant);
        Ok((id, size))
    }

    fn original(&self, token: &str) -> Result<Arc<Original>> {
        let state = self.lock_state();
        if state.document["expired"] == true {
            return Err(gone());
        }
        state.originals.iter()
            .find(|g| g.id == token && g.alive(true))
            .cloned().ok_or_else(gone)
    }

    pub fn close_original_preview(&self, token: Option<&str>) {
        self.lock_state().originals.retain(|g| {
            if token.is_some_and(|id| id != g.id) {
                return true;
            }
            g.revoke();
            false
        });
    }

    pub async fn read_original_preview(&self, params: &Value) -> Result<Value> {
        let grant = self.original(params["token"].as_str().ok_or_else(gone)?)?;
        let offset = params["offset"].as_u64().ok_or_else(bad)?;
        let length = params["length"].as_u64().ok_or_else(bad)?;
        let bytes = grant.read(self, offset, length).await?;
        Ok(Value::String(STANDARD.encode(bytes)))
    }

    pub async fn original_media_part(&self, token: &str, header: Option<&str>, head: bool) -> Part {
        let Ok(grant) = self.original(token) else { return Part::error(404) };
        let Some(mime) = grant.media else { return Part::error(404) };
        let size = grant.size;
        let cap = if head { size } else { SEGMENT };
        let Some((start, end)) = range(header, size, cap) else {
            return Part {
                content_range: Some(format!("bytes */{size}")),
                ..Part::error(416)
            };
        };
        let length = end - start + 1;
        let bytes = if head {
            Vec::new()
        } else {
            match grant.read(self, start, length).await {
                Ok(bytes) => bytes,
                Err(e) if e.code == "ABORTED" => return Part::error(410),
                Err(_) => return Part::error(502),
            }
        };
        let partial = header.is_some() || length != size;
        Part {
            status: if partial { 206 } else { 200 },
            mime,
            length,
            content_range: partial.then(|| format!("bytes {start}-{end}/{size}")),
            bytes,
        }
    }
}
