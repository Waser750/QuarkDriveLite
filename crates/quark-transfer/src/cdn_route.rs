//! Prefer IPv6 on the known download host. Keep system fallback addresses,
//! the original URL and TLS hostname. Only synthetic DNS needs discovery.
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use std::{
    net::{IpAddr, SocketAddr},
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::Mutex;

const HOST: &str = "dl-pc-zb.drive.quark.cn";
const PDS: &str = "dl-pc-zb.pds.quark.cn";
fn origin(name: &str) -> Option<(&'static str, usize)> {
    if name.eq_ignore_ascii_case(HOST) { Some((HOST, 0)) }
    else if name.eq_ignore_ascii_case(PDS) { Some((PDS, 1)) }
    else { None }
}

pub(crate) fn entry(link: &str) -> Option<usize> {
    let url = reqwest::Url::parse(link).ok()?;
    if url.scheme() != "https" || url.port_or_known_default() != Some(443) {return None}
    Some(origin(url.host_str()?)?.1)
}

const FLAG: &str = "quark-ipv6.enabled";
type Cache = Option<(Instant, Vec<SocketAddr>)>;
pub(crate) fn trial_cost(elapsed: Duration, setup: Duration, chunks: u32) -> Duration {
    elapsed.saturating_sub(setup) + setup / chunks.clamp(1, 8)
}

// Charge setup once per expected series of chunks. A second, warm request
// carries twice the weight of the first without ignoring a slow first sample.
pub(crate) fn sample_cost(first: Duration, warm: Duration) -> Duration {
    (first + warm * 2) / 3
}

pub(crate) fn preferred(costs: &[(&str, Duration)]) -> Option<usize> {
    let (winner, &(_, best)) = costs.iter().enumerate().min_by_key(|(_, p)| p.1)?;
    // Within the noise of a short trial, conserve metered tunnel traffic.
    costs.iter().enumerate()
        .filter(|(_, (name, cost))| matches!(*name, "网卡 IPv4" | "网卡 IPv6") && *cost <= best + best / 10)
        .min_by_key(|(_, p)| p.1)
        .map(|(i, _)| i).or(Some(winner))
}
#[derive(Default)]
pub(crate) struct CdnResolver {
    cached: Arc<Mutex<Cache>>,
}

pub(crate) fn enabled() -> bool {
    std::env::current_exe().is_ok_and(|p| p.with_file_name(FLAG).is_file())
}

fn eligible(host: &str, system: &[SocketAddr]) -> bool {
    host.eq_ignore_ascii_case(HOST)
        && !system.is_empty()
        && system
            .iter()
            .all(|a| matches!(a.ip(),IpAddr::V4(ip) if matches!(ip.octets(),[198,18|19,_,_])))
}

fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            let [a,b,c,_] = v.octets();
            !v.is_private() && !v.is_loopback() && !v.is_link_local() && !v.is_documentation()
                && !matches!(a, 0 | 224..=255)
                && !matches!((a,b,c), (100,64..=127,_) | (198,18..=19,_) | (192,0,0) | (192,88,99))
        }
        IpAddr::V6(v) => {
            let [a,b,..] = v.segments();
            a >> 13 == 1 && a != 0x2002 && !(a == 0x2001 && (b < 0x200 || b == 0xdb8))
                && !(a == 0x3fff && b < 0x1000)
        }
    }
}

fn parse_response(data: &serde_json::Value, v6: bool) -> Option<(Duration, Vec<SocketAddr>)> {
    if data["Status"] != 0 || data["TC"] == true {
        return None;
    }
    let mut ips = Vec::new();
    let mut ttl = 60;
    for a in data["Answer"].as_array()? {
        if a["type"] != (if v6 { 28 } else { 1 }) {
            continue;
        }
        let Some(ip) = a["data"].as_str().and_then(|s| s.parse::<IpAddr>().ok()) else {
            continue;
        };
        if ip.is_ipv6() != v6 || !public(ip) {
            continue;
        }
        let addr = SocketAddr::new(ip, 0);
        if !ips.contains(&addr) {
            ips.push(addr);
        }
        ttl = ttl.min(a["TTL"].as_u64().unwrap_or(0));
        if ips.len() == 8 {
            break;
        }
    }
    (!ips.is_empty()).then_some((Duration::from_secs(ttl), ips))
}

async fn query(host: &'static str, v6: bool) -> Option<(Duration, Vec<SocketAddr>)> {
    // A separate client avoids recursion. No cookies, file identifiers,
    // signed URLs or account headers are sent to the DNS provider.
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_millis(1500))
        .build()
        .ok()?;
    let mut r = client
        .get("https://dns.alidns.com/resolve")
        .query(&[("name", host), ("type", if v6 { "AAAA" } else { "A" })])
        .header("Accept", "application/dns-json")
        .send()
        .await
        .ok()?;
    if !r.status().is_success() {
        return None;
    }
    let mut body = Vec::new();
    while let Some(part) = r.chunk().await.ok()? {
        if body.len() + part.len() > 32768 {
            return None;
        }
        body.extend_from_slice(&part);
    }
    parse_response(&serde_json::from_slice(&body).ok()?, v6)
}

impl Resolve for CdnResolver {
    fn resolve(&self, name: Name) -> Resolving {
        let cache = self.cached.clone();
        Box::pin(async move {
            let mut system = tokio::net::lookup_host((name.as_str(), 0))
                .await?
                .collect::<Vec<_>>();
            if name.as_str().eq_ignore_ascii_case(HOST) {
                // Hyper races the second IP family if the first one stalls.
                system.sort_by_key(|addr| addr.is_ipv4());
            }
            if !eligible(name.as_str(), &system) {
                return Ok(Box::new(system.into_iter()) as Addrs);
            }
            let mut guard = cache.lock().await;
            if !guard
                .as_ref()
                .is_some_and(|(deadline, _)| Instant::now() < *deadline)
            {
                let (ttl, addresses) = query(HOST, true)
                    .await
                    .unwrap_or((Duration::from_secs(10), Vec::new()));
                *guard = Some((Instant::now() + ttl, addresses));
            }
            let mut out = Vec::new();
            if let Some((_, addresses)) = guard.as_mut() {
                out.extend_from_slice(addresses);
                if addresses.len() > 1 {
                    addresses.rotate_left(1);
                }
            }
            out.extend(system);
            Ok(Box::new(out.into_iter()) as Addrs)
        })
    }
}


// Only override resolution for the known download domain. HTTPS still verifies
// the original hostname and all redirects pass through the normal allowlist.
struct FamilyDns {
    v6: bool,
    cached: Arc<[Mutex<Cache>; 2]>,
}
fn family_addresses(system: Vec<SocketAddr>, v6: bool) -> Vec<SocketAddr> {
    system.into_iter().filter(|a| a.is_ipv6() == v6 && public(a.ip())).collect()
}
impl Resolve for FamilyDns {
    fn resolve(&self, name: Name) -> Resolving {
        let v6 = self.v6;
        let cache = self.cached.clone();
        Box::pin(async move {
            let known = origin(name.as_str());
            let system = match tokio::net::lookup_host((name.as_str(),0)).await {
                Ok(ips) => ips.collect(),
                Err(_) if known.is_some() => Vec::new(),
                Err(e) => return Err(e.into()),
            };
            let mut addresses = family_addresses(system, v6);
            if let Some((host, index)) = known.filter(|_| addresses.is_empty()) {
                let cache = &cache[index];
                // One query per family and trial, even when many ranges start together.
                let mut guard = cache.lock().await;
                if !guard.as_ref().is_some_and(|(until,_)| Instant::now() < *until) {
                    let (ttl, ips) = query(host, v6).await.unwrap_or((Duration::from_secs(5), Vec::new()));
                    *guard = Some((Instant::now() + ttl, ips));
                }
                if let Some((_, ips)) = guard.as_mut() {
                    addresses.clone_from(ips);
                    if ips.len() > 1 { ips.rotate_left(1); }
                }
            }
            Ok(Box::new(addresses.into_iter()) as Addrs)
        })
    }
}

#[cfg(windows)]
pub(crate) fn proxy_key() -> Vec<u8> {
    #[link(name="advapi32")]
    extern "system" {
        fn RegGetValueW(key:isize, sub:*const u16, name:*const u16, flags:u32, kind:*mut u32,
                        data:*mut u8, size:*mut u32) -> i32;
    }
    let sub:Vec<u16>=r"Software\Microsoft\Windows\CurrentVersion\Internet Settings".encode_utf16().chain([0]).collect();
    let read=|name:&str,flags:u32|{
        let key:Vec<u16>=name.encode_utf16().chain([0]).collect();
        let mut bytes=vec![0u8;4096];
        let mut size=bytes.len() as u32;
        // HKCU, read-only. Both strings are NUL terminated and size bounds the output.
        let rc=unsafe{RegGetValueW(0x80000001u32 as i32 as isize,sub.as_ptr(),key.as_ptr(),flags,
            std::ptr::null_mut(),bytes.as_mut_ptr(),&mut size)};
        if rc!=0{return vec![]}
        bytes.truncate(size as usize);bytes
    };
    if read("ProxyEnable",16).first()==Some(&1) {read("ProxyServer",2)} else {vec![]}
}
#[cfg(not(windows))]
pub(crate) fn proxy_key()->Vec<u8>{vec![]}

pub(crate) fn paths() -> Vec<(&'static str,reqwest::Client)> {
    make_paths(None)
}

pub(crate) fn observed(r:&reqwest::Response)->Option<IpAddr> {
    let u=r.url();
    if u.scheme()!="https" || u.host_str()!=Some(HOST) || u.port_or_known_default()!=Some(443) {return None}
    let addr=r.remote_addr()?;
    (addr.port()==443 && public(addr.ip())).then_some(addr.ip())
}

pub(crate) fn repair(ip:IpAddr)->Option<reqwest::Client> {
    if !public(ip) {return None}
    make_paths(Some(ip)).into_iter().next().map(|(_,c)|c)
}

fn make_paths(pin:Option<IpAddr>)->Vec<(&'static str,reqwest::Client)> {
    use reqwest::{Client,redirect::Policy};
    let base=|| Client::builder().redirect(Policy::none()).tcp_nodelay(true)
        .connect_timeout(Duration::from_secs(5)).tcp_keepalive(Duration::from_secs(30));
    let interfaces=if_addrs::get_if_addrs().unwrap_or_default();
    let mut paths=Vec::new();
    for v6 in [true,false] {
        if pin.is_some_and(|ip| ip.is_ipv6()!=v6) {continue}
        let source=interfaces.iter().find(|a|{
            let name=a.name.to_ascii_lowercase();
            a.is_oper_up() && !a.is_p2p() && !a.is_loopback() && !a.is_link_local() &&
            a.mac_addr.is_some() && a.ip().is_ipv6()==v6 &&
            (!v6 || matches!(a.ip(),IpAddr::V6(ip) if ip.segments()[0]>>13==1)) &&
            !["tun","tailscale","vpn","virtual","wsl","vethernet","wireguard","tap-","vmware"]
                .iter().any(|bad|name.contains(bad))
        });
        if let Some(source)=source {
            let mut builder=base().no_proxy().local_address(source.ip())
                .dns_resolver(Arc::new(FamilyDns { v6, cached: Arc::default() }));
            if let Some(ip)=pin {
                // Only pin the exact TLS origin that has already served a validated range.
                builder=builder.resolve(HOST,SocketAddr::new(ip,443));
            }
            if let Ok(c)=builder.build(){
                paths.push((if v6{"网卡 IPv6"}else{"网卡 IPv4"},c));
            }
        }
    }
    if pin.is_some() {return paths}
    if let Ok(c)=base().no_proxy().build(){paths.push(("系统解析直连",c))}
    if !proxy_key().is_empty() || ["HTTPS_PROXY","ALL_PROXY","https_proxy","all_proxy"].iter()
        .any(|k|std::env::var_os(k).is_some()){
        if let Ok(c)=base().build(){paths.push(("跟随系统代理",c))}
    }
    paths
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn warm_sample_and_tie_break() {
        let ms = Duration::from_millis;
        assert_eq!(sample_cost(ms(150), ms(300)), ms(250));
        assert!(sample_cost(ms(80), ms(320)) > sample_cost(ms(200), ms(110)));
        assert_eq!(preferred(&[]),None);
        assert_eq!(preferred(&[("系统解析直连",ms(100)),("网卡 IPv6",ms(110)),("网卡 IPv4",ms(106))]),Some(2));
        assert_eq!(preferred(&[("跟随系统代理",ms(100)),("网卡 IPv6",ms(111))]),Some(0));
    }
    #[test]
    fn startup_is_shared_only_for_large_transfers() {
        let ms = Duration::from_millis;
        assert_eq!(trial_cost(ms(300),ms(200),1),ms(300));
        assert_eq!(trial_cost(ms(300),ms(200),12),ms(125));
        assert!(trial_cost(ms(300),ms(200),8) < trial_cost(ms(240),ms(40),8));
        assert!(trial_cost(ms(950),ms(400),8) > trial_cost(ms(240),ms(40),8));
    }
    #[test]
    fn discovery_only_for_known_synthetic_download_answers() {
        let synthetic = "198.18.1.2:0".parse().unwrap();
        assert!(eligible(HOST, &[synthetic]));
        assert!(!eligible("drive-pc.quark.cn", &[synthetic]));
        assert!(!eligible("dl-pc-zb.drive.quark.cn.invalid", &[synthetic]));
        assert!(!eligible(HOST, &[]));
        assert!(!eligible(
            HOST,
            &[synthetic, "192.0.2.1:0".parse().unwrap()]
        ));
        assert!(!eligible(HOST, &["[::1]:0".parse().unwrap()]));
    }
    #[test]
    fn ignore_invalid_and_scope_limited_answers() {
        assert!(parse_response(&json!({"Status":3}), true).is_none());
        for ip in [
            "::1",
            "fd00::1",
            "fe80::1",
            "::ffff:127.0.0.1",
            "2001:db8::5",
            "127.0.0.1",
            "broken",
        ] {
            assert!(
                parse_response(&json!({"Status":0,"Answer":[{"type":28,"data":ip}]}), true).is_none()
            );
        }
    }
    #[test]
    fn respect_ttl_and_deduplicate() {
        let (ttl,ips)=parse_response(&json!({"Status":0,"Answer":[{"type":28,"data":"2400::abcd","TTL":300},{"type":28,"data":"2400::abcd","TTL":15}]}),true).unwrap();
        assert_eq!(ttl, Duration::from_secs(15));
        assert_eq!(ips.len(), 1);
        assert_eq!(ips[0].port(), 0);
    }
    #[test]
    fn fake_ip_and_mixed_families() {
        let fake = "198.18.0.72:0".parse().unwrap();
        let real = "223.5.5.5:0".parse().unwrap();
        for v6 in [false,true] { assert!(family_addresses(vec![fake],v6).is_empty()); }
        assert_eq!(family_addresses(vec![fake, real],false),vec![real]);
        let data = json!({"Status":0,"Answer":[{"type":1,"data":"198.19.255.1"},
            {"type":1,"data":"223.5.5.5","TTL":20},{"type":28,"data":"2400::1234"},
            {"type":1,"data":"::1"},{"type":1,"data":"10.0.0.1"},{"type":28,"data":"3fff::1"}]});
        assert_eq!(parse_response(&data,false).unwrap().1, vec![real]);
        assert_eq!(parse_response(&data,true).unwrap().1.len(),1);
        assert!(parse_response(&json!({"Status":0,"TC":true,"Answer":data["Answer"]}),false).is_none());
    }
}
