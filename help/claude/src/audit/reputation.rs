use super::{
    Config, Row, config,
    network::{Path, clean, now},
};
use reqwest::Url;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::net::IpAddr;

#[derive(Serialize, Deserialize)]
struct Facts {
    score: Option<f64>,
    level: Option<String>,
    proxy: Option<bool>,
    vpn: Option<bool>,
    tor: Option<bool>,
    hosting: Option<bool>,
    blacklist: Option<f64>,
}

#[derive(Serialize, Deserialize)]
struct Entry {
    time: u64,
    ip: IpAddr,
    origin: String,
    facts: Facts,
}

fn field<T>(payload: &Value, names: &[&str], parse: impl Fn(&Value) -> Option<T>) -> Option<T> {
    let data = payload.as_object()?;
    for exact in [true, false] {
        for name in names {
            for (k, v) in data {
                let k = k.to_ascii_lowercase();
                if (if exact { k == *name } else { k.ends_with(name) })
                    && let Some(n) = parse(v)
                {
                    return Some(n);
                }
            }
        }
    }
    None
}

fn number(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_str()?.trim().parse().ok())
        .filter(|n| n.is_finite())
}
fn flag(v: &Value) -> Option<bool> {
    v.as_bool()
        .or_else(|| match v.as_str()?.trim().to_ascii_lowercase().as_str() {
            "true" | "yes" | "1" => Some(true),
            "false" | "no" | "0" => Some(false),
            _ => None,
        })
}

fn parse(data: &Value) -> Facts {
    Facts {
        score: field(
            data,
            &[
                "fraud_score",
                "fraudscore",
                "risk_score",
                "riskscore",
                "score",
                "threat_score",
                "threatscore",
            ],
            number,
        ),
        level: field(
            data,
            &["risk_level", "risklevel", "level", "verdict", "ai_verdict"],
            |v| Some(clean(v.as_str()?).chars().take(40).collect()),
        ),
        proxy: field(
            data,
            &[
                "is_proxy",
                "proxy",
                "is_residential_proxy",
                "residential_proxy",
                "residential_proxy_access",
            ],
            flag,
        ),
        vpn: field(
            data,
            &[
                "is_vpn",
                "vpn",
                "is_anonymous_vpn",
                "anonymous_vpn",
                "privacy",
            ],
            flag,
        ),
        tor: field(data, &["is_tor", "tor", "is_tor_exit", "tor_exit"], flag),
        hosting: field(
            data,
            &[
                "is_datacenter",
                "datacenter",
                "is_hosting",
                "hosting",
                "is_cloud",
                "cloud",
                "is_server",
                "server",
            ],
            flag,
        ),
        blacklist: field(
            data,
            &[
                "blacklist",
                "blacklists",
                "blacklist_count",
                "dnsbl",
                "abuse_score",
                "abuse_confidence_score",
            ],
            number,
        ),
    }
}
fn result(facts: Facts, threshold: f64) -> [Row; 4] {
    let score = match facts.score {
        Some(n) => {
            let s = format!("风险分 {n} {}", facts.level.unwrap_or_default());
            if threshold > 0.0 && n >= threshold {
                Row::fail(s)
            } else {
                Row::pass(s)
            }
        }
        None => Row::warn("数据源未提供风险分"),
    };
    let tags = [facts.proxy, facts.vpn, facts.tor];
    let text = ["代理", "VPN", "Tor"]
        .into_iter()
        .zip(tags)
        .map(|(name, value)| {
            format!(
                "{name} {}",
                match value {
                    Some(true) => "是",
                    Some(false) => "否",
                    None => "未知",
                }
            )
        })
        .collect::<Vec<_>>()
        .join(" · ");
    let flags = if tags.contains(&Some(true)) {
        Row::fail(text)
    } else if tags.contains(&None) {
        Row::warn(text)
    } else {
        Row::pass(text)
    };
    let hosting = match facts.hosting {
        Some(true) => Row::warn("数据中心地址"),
        Some(false) => Row::pass("非机房地址"),
        None => Row::warn("缺少机房属性"),
    };
    let list = match facts.blacklist {
        Some(n) if n >= 1. => Row::fail(format!("命中 {n} 项")),
        Some(n) if n >= 0. => Row::pass("未命中"),
        _ => Row::warn("缺少黑名单信息"),
    };
    [score, flags, hosting, list]
}

fn lookup(path: &Path, ip: IpAddr, source: &config::Source) -> Option<Facts> {
    let mut url = Url::parse(&source.url).ok()?;
    // Cache normalized facts only. Never persist a URL query, response payload or key.
    let origin = url.origin().ascii_serialization();
    let now = now();
    let dir = &path.cfg.data;
    let mut cache: Vec<Entry> = config::read(&dir.join("reputation.json"), 512_000)
        .ok()
        .flatten()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    cache.retain(|e| {
        e.time <= now && now - e.time < source.cache_days as u64 * 86400 && e.origin == origin
    });
    if let Some(i) = cache.iter().position(|e| e.ip == ip) {
        return Some(cache.swap_remove(i).facts);
    }
    url.query_pairs_mut().append_pair("ip", &ip.to_string());
    let raw = path.fetch(url.as_str(), Some(&source.key))?;
    let data: Value = serde_json::from_str(&raw).ok()?;
    if !data.is_object()
        || data
            .get("ip")
            .is_some_and(|v| v.as_str().and_then(|s| s.parse::<IpAddr>().ok()) != Some(ip))
    {
        return None;
    }
    cache.truncate(127);
    cache.insert(
        0,
        Entry {
            time: now,
            ip,
            origin,
            facts: parse(&data),
        },
    );
    let _ = config::save(dir, "reputation.json", &cache);
    Some(cache.swap_remove(0).facts)
}

pub fn check(cfg: &Config, path: Option<&Path>, ip: Option<IpAddr>) -> [Row; 4] {
    if (14..18).all(|i| cfg.disabled(i)) {
        return std::array::from_fn(|_| Row::skip("设置中已关闭"));
    }
    let warn = |s: &str| std::array::from_fn(|_| Row::warn(s));
    let Some(src) = cfg.source() else {
        return warn("未配置信誉数据源");
    };
    let (Some(p), Some(ip)) = (path, ip) else {
        return warn("无法核实出口，未查询信誉");
    };
    if !p.online() {
        return warn("代理路径失效，未查询信誉");
    }
    match lookup(p, ip, src) {
        Some(facts) => result(facts, src.threshold),
        None => warn("信誉服务未返回可用数据"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit::Status::*;
    #[test]
    fn reputation_is_not_assumed_clean() {
        let evaluate = |v| result(parse(&v), 50.).map(|r| r.status);
        assert_eq!(evaluate(serde_json::json!({})), [Warn; 4]);
        assert_eq!(
            evaluate(serde_json::json!({"vpn":false,"score":"0"})),
            [Pass, Warn, Warn, Warn]
        );
        assert_eq!(
            evaluate(
                serde_json::json!({"is_proxy":false,"vpn":false,"tor":false,"score":2,"hosting":false,"dnsbl":0})
            ),
            [Pass; 4]
        );
        assert_eq!(
            evaluate(serde_json::json!({"is_tor":"YES","score":50,"hosting":true,"blacklist":2})),
            [Fail, Fail, Warn, Fail]
        );
    }
}
