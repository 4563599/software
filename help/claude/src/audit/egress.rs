use super::{config, local, network};
use crate::desktop::folder;
use reqwest::{
    blocking::{Client, ClientBuilder},
    redirect::Policy,
};
use serde::Deserialize;
use serde_json::Value;
use std::{
    io::{self, Error, Read},
    net::IpAddr,
    time::Duration,
};
use windows_sys::Win32::UI::Shell::FOLDERID_RoamingAppData;

pub fn public_ip(text: &str) -> Option<IpAddr> {
    let ip = text.trim().parse::<IpAddr>().ok()?.to_canonical();
    let valid = match ip {
        IpAddr::V4(v) => {
            let [a, b, ..] = v.octets();
            !(a == 0
                || a >= 224
                || v.is_loopback()
                || v.is_private()
                || v.is_link_local()
                || v.is_documentation()
                || (a == 100 && (64..128).contains(&b))
                || (a == 198 && matches!(b, 18 | 19)))
        }
        IpAddr::V6(v) => {
            (v.segments()[0] & 0xe000 == 0x2000) && v.segments()[..2] != [0x2001, 0x0db8]
        }
    };
    valid.then_some(ip)
}

// Never reuse a tunnel established before a proxy switch. The probe has no API key or cookies.
pub(super) fn probe() -> Option<IpAddr> {
    let client = Client::builder()
        .https_only(true)
        .redirect(Policy::none())
        .timeout(Duration::from_secs(2))
        .pool_max_idle_per_host(0)
        .build()
        .ok()?;
    let response = client
        .get(network::TRACE)
        .header(reqwest::header::CACHE_CONTROL, "no-cache, no-store")
        .send()
        .ok()?;
    if response.status() != reqwest::StatusCode::OK {
        return None;
    }
    let mut body = String::new();
    response.take(4097).read_to_string(&mut body).ok()?;
    if body.len() > 4096 || body.lines().filter(|s| s.starts_with("ip=")).count() != 1 {
        return None;
    }
    let (ip, _) = network::parse_ip(&body)?;
    public_ip(&ip.to_string())
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "kebab-case")]
struct Runtime {
    external_controller_pipe: String,
    external_controller: String,
    secret: String,
    proxies: Vec<Node>,
    proxy_groups: Vec<Group>,
}
#[derive(Deserialize)]
struct Node {
    name: String,
    server: Option<String>,
}
#[derive(Deserialize)]
struct Group {
    name: String,
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    proxies: Vec<String>,
}

fn pipe_names(value: &str) -> Vec<String> {
    let Some(suffix) = value.strip_prefix(r"\\.\pipe\verge-mihomo-") else {
        return vec![];
    };
    if suffix.is_empty()
        || suffix.len() > 120
        || !suffix
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-')
    {
        return vec![];
    }
    let mut names = vec![value.to_owned()];
    if let Some(id) = suffix.strip_prefix("sidecar-release-") {
        names.insert(0, format!(r"\\.\pipe\verge-mihomo-production-{id}"));
    }
    names
}

fn query(client: &Client, base: &str, secret: &str, path: &str) -> Option<Value> {
    let mut req = client.get(format!("{base}{path}"));
    if !secret.is_empty() {
        req = req.bearer_auth(secret);
    }
    let response = req.send().ok()?;
    if !response.status().is_success() {
        return None;
    }
    serde_json::from_reader(response.take(8_000_000)).ok()
}

impl Runtime {
    fn live(&self) -> Option<(Value, Value)> {
        let builder = || {
            reqwest::Client::builder()
                .no_proxy()
                .redirect(Policy::none())
                .timeout(Duration::from_millis(1200))
        };
        let read = |client: Client, base: &str, secret: &str| {
            let configs = query(&client, base, secret, "/configs")?;
            let proxies = query(&client, base, secret, "/proxies")?;
            Some((configs, proxies))
        };
        for pipe in pipe_names(&self.external_controller_pipe) {
            // Never send the TCP controller token to a named pipe.
            if let Ok(client) = ClientBuilder::from(builder().windows_named_pipe(pipe)).build()
                && let Some(pair) = read(client, "http://localhost", "")
            {
                return Some(pair);
            }
        }
        let addr = local::loopback(&self.external_controller)?;
        read(
            ClientBuilder::from(builder()).build().ok()?,
            &format!("http://{addr}"),
            &self.secret,
        )
    }

    fn selected_ip(&self, configs: &Value, tree: &Value) -> io::Result<IpAddr> {
        if configs["mode"].as_str() != Some("global") || configs["tun"]["enable"] != true {
            return Err(Error::other("当前不是全局 TUN，可手动填写公网 IP"));
        }
        let mut name = "GLOBAL";
        let nodes = &tree["proxies"];
        for _ in 0..24 {
            let active = &nodes[name];
            let Some(kind) = active["type"].as_str() else {
                break;
            };
            if kind.eq_ignore_ascii_case("relay") {
                let Some(last) = self
                    .proxy_groups
                    .iter()
                    .find(|g| g.name == name && g.kind.eq_ignore_ascii_case("relay"))
                    .and_then(|g| g.proxies.last())
                else {
                    break;
                };
                name = last;
                continue;
            }
            if let Some(next) = active["now"].as_str().filter(|v| !v.is_empty()) {
                name = next;
                continue;
            }
            if active["all"].is_array()
                || matches!(
                    kind.to_ascii_lowercase().as_str(),
                    "direct" | "reject" | "pass"
                )
            {
                break;
            }
            // dialer-proxy is an upstream hop, not the final server.
            let mut matches = self.proxies.iter().filter(|p| p.name == name);
            let Some(node) = matches.next() else { break };
            if matches.next().is_some() {
                break;
            }
            if let Some(ip) = node.server.as_deref().and_then(public_ip) {
                return Ok(ip);
            }
            break;
        }
        Err(Error::other("无法确定末端公网 IP，请手动填写"))
    }
}

pub fn suggest() -> io::Result<IpAddr> {
    let dir = folder(&FOLDERID_RoamingAppData)?.join("io.github.clash-verge-rev.clash-verge-rev");
    let yaml = config::read(&dir.join("clash-verge.yaml"), 8_000_000)?
        .ok_or_else(|| Error::other("未找到 Clash Verge 运行配置"))?;
    let runtime: Runtime = serde_yaml_ng::from_str(&yaml)
        .map_err(|_| Error::other("无法解析 Clash Verge 运行配置"))?;
    let (configs, tree) = runtime
        .live()
        .ok_or_else(|| Error::other("无法读取代理实时状态，请手动填写"))?;
    runtime.selected_ip(&configs, &tree)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn resolves_global_chain_without_using_the_dialer() {
        let runtime: Runtime = serde_yaml_ng::from_str(
            r#"
proxies:
  - { name: hop, server: 1.1.1.1 }
  - { name: exit, server: 8.8.8.8, dialer-proxy: hop }
  - { name: host, server: example.org }
proxy-groups:
  - {name: chain, type: relay, proxies: [hop, exit]}
"#,
        )
        .unwrap();
        let configs = json!({"mode":"global","tun":{"enable":true}});
        let mut tree = json!({"proxies":{"GLOBAL":{"type":"Selector","now":"group"},
            "group":{"type":"Selector","now":"chain"}, "chain":{"type":"Relay"},
            "exit":{"type":"Http"},"hop":{"type":"Socks5"},"host":{"type":"Http"}}});
        for end in ["chain", "exit"] {
            tree["proxies"]["group"]["now"] = json!(end);
            assert_eq!(
                runtime.selected_ip(&configs, &tree).unwrap().to_string(),
                "8.8.8.8"
            );
            assert!(
                runtime
                    .selected_ip(&json!({"mode":"rule","tun":{"enable":true}}), &tree)
                    .is_err()
            );
            assert!(
                runtime
                    .selected_ip(&json!({"mode":"global","tun":{"enable":false}}), &tree)
                    .is_err()
            );
        }
        for end in ["host", "GLOBAL", "unknown"] {
            tree["proxies"]["group"]["now"] = json!(end);
            assert!(runtime.selected_ip(&configs, &tree).is_err());
        }
        for invalid in [
            "10.0.0.1",
            "198.18.0.4",
            "::1",
            "127.0.0.1",
            "8.8.8.8:7890",
            "",
        ] {
            assert!(public_ip(invalid).is_none());
        }
        assert!(pipe_names(r"\\other\pipe\verge-mihomo-service").is_empty());
    }

    #[test]
    #[ignore = "read-only local Clash Verge integration; does not contact the Internet"]
    fn local_suggestion() {
        let ip = suggest().expect("local suggestion");
        assert_eq!(
            ip.to_string(),
            std::env::var("CLAUDE_HELP_EXPECTED_NODE").unwrap()
        );
    }
}
