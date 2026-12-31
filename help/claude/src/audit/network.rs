use super::{Config, Row, config, local, reputation};
use crate::diagnostics;
use reqwest::{blocking::Client, redirect::Policy};
use serde_json::Value;
use std::{
    collections::HashSet,
    io::Read,
    net::{IpAddr, Ipv4Addr, ToSocketAddrs, UdpSocket},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub(super) const TRACE: &str = "https://www.cloudflare.com/cdn-cgi/trace";

pub(super) struct Path<'a> {
    pub cfg: &'a Config,
    pub client: Client,
}
impl Path<'_> {
    pub fn online(&self) -> bool {
        local::core_online(&self.cfg.mode) && diagnostics::interfaces().is_some_and(|a| a.tun)
    }
    pub fn fetch(&self, url: &str, key: Option<&str>) -> Option<String> {
        let mut q = self.client.get(url);
        if let Some(key) = key.filter(|s| !s.is_empty()) {
            q = q.header("X-API-Key", key);
        }
        if !self.online() {
            return None;
        }
        let response = q.send().ok()?;
        if !response.status().is_success() {
            return None;
        }
        let mut data = String::new();
        response.take(262145).read_to_string(&mut data).ok()?;
        (data.len() <= 262144).then_some(data)
    }
    fn code(&self, url: &str) -> Option<u16> {
        for _ in 0..2 {
            if !self.online() {
                break;
            }
            if let Ok(r) = self.client.get(url).send() {
                return Some(r.status().as_u16());
            }
        }
        None
    }
    fn egress(&self) -> Option<(IpAddr, String)> {
        for url in [
            TRACE,
            "https://ipinfo.io/json",
            "https://ipwho.is/",
            "https://api.ip.sb/geoip",
        ] {
            for _ in 0..2 {
                if let Some(answer) = self.fetch(url, None).and_then(|v| parse_ip(&v)) {
                    return Some(answer);
                }
            }
        }
        None
    }
}

pub(super) fn parse_ip(body: &str) -> Option<(IpAddr, String)> {
    let (ip, loc) = if body.trim_start().starts_with('{') {
        let v: Value = serde_json::from_str(body).ok()?;
        (
            v["ip"].as_str()?.trim().parse().ok()?,
            v["country_code"]
                .as_str()
                .or_else(|| v["country"].as_str())?
                .trim()
                .to_ascii_uppercase(),
        )
    } else {
        let value = |key: &str| {
            body.lines()
                .find_map(|s| s.strip_prefix(key))
                .map(str::trim)
        };
        (
            value("ip=")?.parse().ok()?,
            value("loc=")?.to_ascii_uppercase(),
        )
    };
    (loc.len() == 2 && loc.bytes().all(|c| c.is_ascii_uppercase())).then_some((ip, loc))
}

pub(super) fn compare(cfg: &Config, ip: IpAddr, country: &str) -> Row {
    if country != cfg.country {
        return Row::fail(format!("{ip} / {country}，期望 {}", cfg.country));
    }
    if let Some(expected) = cfg.bound
        && ip != expected
    {
        return Row::fail(format!("{ip}，与绑定 IP {expected} 不一致"));
    }
    Row::pass(format!(
        "{ip} / {country}{}",
        if cfg.bound.is_some() {
            " · 已绑定"
        } else {
            ""
        }
    ))
}

pub(super) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub(super) fn history(cfg: &Config, ip: IpAddr, ts: u64) -> Row {
    let mut list: Vec<(u64, IpAddr)> = match config::read(&cfg.data.join("egress.json"), 2_000_000)
    {
        Ok(Some(text)) => match serde_json::from_str(&text) {
            Ok(v) => v,
            Err(_) => return Row::warn("历史记录格式异常"),
        },
        Ok(None) => vec![],
        Err(_) => return Row::warn("无法读取 IP 历史"),
    };
    list.retain(|(t, _)| *t <= ts && ts - *t <= 172800);
    let last = list.last().map(|v| v.1);
    list.retain(|(_, v)| *v != ip);
    list.push((ts, ip));
    if config::save(&cfg.data, "egress.json", &list).is_err() {
        return Row::warn("无法写入 IP 历史");
    }
    let msg = match last {
        Some(old) if old != ip => format!("{old} → {ip}"),
        Some(_) => "与上次一致".into(),
        None => "首次记录".into(),
    };
    if list.len() >= 3 {
        Row::warn(format!("{msg}，48 小时内 {} 个出口", list.len()))
    } else if last.is_some_and(|old| old != ip) {
        Row::warn(msg)
    } else {
        Row::pass(msg)
    }
}

fn asn(path: &Path, ip: IpAddr) -> Row {
    let Some(org) = path
        .fetch(&format!("https://ipinfo.io/{ip}/json"), None)
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .filter(|v| v["ip"].as_str().and_then(|s| s.parse::<IpAddr>().ok()) == Some(ip))
        .and_then(|v| v["org"].as_str().map(clean))
    else {
        return Row::warn("未获取 ASN");
    };
    let kind = org
        .split_whitespace()
        .next()
        .and_then(|s| s.strip_prefix("AS"))
        .and_then(|s| s.parse::<u32>().ok())
        .and_then(|n| {
            let body = path.fetch(
                &format!("https://www.peeringdb.com/api/net?asn={n}&fields=asn,info_type"),
                None,
            )?;
            let value: Value = serde_json::from_str(&body).ok()?;
            let row = value["data"]
                .as_array()?
                .iter()
                .find(|v| v["asn"].as_u64() == Some(n.into()))?;
            Some(clean(row["info_type"].as_str()?))
        });
    asn_status(&org, kind.as_deref())
}

pub(super) fn asn_status(org: &str, kind: Option<&str>) -> Row {
    match kind {
        Some("Cable/DSL/ISP") => Row::pass(format!("ISP · {org}，未验证具体 IP 用途")),
        Some(k) if !k.is_empty() => Row::warn(format!("{k} · {org}，不代表具体 IP 用途")),
        _ => Row::warn(format!("网络类型未确认 · {org}")),
    }
}

pub(super) fn clean(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() && !matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
        .take(100)
        .collect()
}

fn dns(path: &Path) -> Row {
    if !path.online() {
        return Row::fail("代理路径失效，未发起 DNS 请求");
    }
    let addr = ("claude.ai", 443)
        .to_socket_addrs()
        .ok()
        .and_then(|mut a| a.find(|s| s.is_ipv4()));
    dns_status(addr.map(|a| a.ip()))
}

pub(super) fn dns_status(addr: Option<IpAddr>) -> Row {
    match addr {
        Some(IpAddr::V4(a)) if a.octets()[..2] == [198, 18] => Row::pass("命中 198.18 假 IP 段"),
        Some(a) => Row::fail(format!("{a} 不在原版预期网段")),
        None => Row::fail("未获得 IPv4 解析结果"),
    }
}

const MAGIC: [u8; 4] = [0x21, 0x12, 0xa4, 0x42];
pub(super) fn stun_answer(bytes: &[u8], txn: &[u8]) -> Option<Ipv4Addr> {
    if bytes.len() < 20 || bytes[..2] != [1, 1] || bytes[4..8] != MAGIC || &bytes[8..20] != txn {
        return None;
    }
    let size = u16::from_be_bytes([bytes[2], bytes[3]]) as usize;
    let mut attrs = bytes.get(20..20 + size)?;
    while attrs.len() >= 4 {
        let kind = u16::from_be_bytes([attrs[0], attrs[1]]);
        let length = u16::from_be_bytes([attrs[2], attrs[3]]) as usize;
        let data = attrs.get(4..4 + length)?;
        if matches!(kind, 0x20 | 1) && length == 8 && data[1] == 1 {
            let mut ip: [u8; 4] = data[4..8].try_into().ok()?;
            if kind == 0x20 {
                for (b, m) in ip.iter_mut().zip(MAGIC) {
                    *b ^= m;
                }
            }
            return Some(ip.into());
        }
        attrs = attrs.get(4 + length.next_multiple_of(4)..)?;
    }
    None
}

fn stun(path: &Path, server: (&str, u16)) -> Option<Ipv4Addr> {
    if !path.online() {
        return None;
    }
    let addr = server.to_socket_addrs().ok()?.find(|s| s.is_ipv4())?;
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    socket.connect(addr).ok()?;
    let mut query = [0u8; 20];
    query[1] = 1;
    query[4..8].copy_from_slice(&MAGIC);
    getrandom::fill(&mut query[8..]).ok()?;
    if !path.online() {
        return None;
    }
    socket.send(&query).ok()?;
    let mut bytes = [0; 2048];
    let n = socket.recv(&mut bytes).ok()?;
    stun_answer(&bytes[..n], &query[8..])
}

fn webrtc(path: &Path, ip: Option<IpAddr>) -> Row {
    let Some(IpAddr::V4(expected)) = ip else {
        return Row::warn("缺少 IPv4 出口，无法比较 STUN");
    };
    let mut found = HashSet::new();
    for addr in [
        ("stun.miwifi.com", 3478),
        ("stun.chat.bilibili.com", 3478),
        ("stun.l.google.com", 19302),
        ("stun.cloudflare.com", 3478),
    ] {
        if let Some(answer) = stun(path, addr) {
            found.insert(answer);
        }
    }
    udp_status(expected, &found)
}
pub(super) fn udp_status(expected: Ipv4Addr, found: &HashSet<Ipv4Addr>) -> Row {
    if found.is_empty() {
        return Row::warn("STUN 无响应，未确认 UDP 出口");
    }
    if let Some(other) = found.iter().find(|&&addr| addr != expected) {
        return Row::fail(format!("UDP 出口 {other} 与 HTTPS 出口不同"));
    }
    Row::pass("STUN 返回的 IPv4 与 HTTPS 出口一致")
}

fn reach(path: &Path) -> Row {
    let web = path.code("https://claude.ai/");
    let api = path.code("https://api.anthropic.com/v1/models");
    reach_status(web, api)
}

pub(super) fn reach_status(web: Option<u16>, api: Option<u16>) -> Row {
    let fmt = |v: Option<u16>| v.map_or_else(|| "无响应".into(), |n| n.to_string());
    let text = format!("官网 {} / API {} · 仅测试连接", fmt(web), fmt(api));
    if matches!(web, Some(100..=599)) && matches!(api, Some(100..=599)) {
        Row::pass(text)
    } else {
        Row::fail(text)
    }
}

pub fn run(cfg: &Config, alive: bool, send: &mut impl FnMut(usize, Row)) {
    let client = Client::builder()
        .timeout(Duration::from_secs(6))
        .redirect(Policy::none())
        .https_only(true)
        .user_agent("ClaudeHelp/0.2 (network diagnostics)")
        .build();
    let path = client
        .ok()
        .filter(|_| alive)
        .map(|client| Path { cfg, client });
    let found = path.as_ref().and_then(Path::egress);
    let ip = found.as_ref().map(|v| v.0);
    send(
        2,
        match found {
            Some((ip, loc)) => compare(cfg, ip, &loc),
            None if !alive => Row::fail("代理路径失效，未发出公网探测"),
            None => Row::fail("未获取完整出口 IP 和国家"),
        },
    );
    for i in [3, 7, 8, 12, 13] {
        send(
            i,
            if cfg.disabled(i) {
                Row::default()
            } else if let Some(p) = &path {
                match i {
                    3 => ip.map_or_else(
                        || Row::fail("未获取到出口 IP"),
                        |ip| history(cfg, ip, now()),
                    ),
                    7 => dns(p),
                    8 => webrtc(p, ip),
                    12 => ip.map_or_else(|| Row::warn("缺少出口 IP"), |ip| asn(p, ip)),
                    _ => reach(p),
                }
            } else if i == 12 || i == 8 {
                Row::warn("代理路径不可用，未进行探测")
            } else {
                Row::fail("代理路径不可用，未进行探测")
            },
        );
    }
    let results = reputation::check(cfg, path.as_ref(), ip);
    for (i, result) in results.into_iter().enumerate() {
        send(14 + i, result);
    }
}
