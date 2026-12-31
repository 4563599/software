use super::{Config, Selection, config, local, network};
use crate::{desktop::folder, diagnostics};
use reqwest::{blocking::Client, redirect::Policy};
use serde_json::{Value, json};
use std::{
    io::{self, Error, Read},
    ptr::{null, null_mut},
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::LocalFree, Security::Cryptography::*, UI::Shell::FOLDERID_Profile,
};

const SNAPSHOT: &str = "check-settings.dpapi.json";
fn protect(mut bytes: Vec<u8>, encrypt: bool) -> io::Result<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_mut_ptr(),
    };
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        let ok = if encrypt {
            CryptProtectData(
                &input,
                null(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &input,
                null_mut(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        if ok == 0 {
            return Err(Error::other(
                "快照加解密失败，请使用原 Windows 用户及未修改的快照",
            ));
        }
        if out.pbData.is_null() {
            return Err(Error::other("未读取到设置快照"));
        }
        let result = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(out.pbData.cast());
        Ok(result)
    }
}
pub fn backup(cfg: &Config) -> io::Result<String> {
    let data =
        serde_json::to_vec(&json!({"format":"ClaudeHelp-Checks-1","selection":cfg.selection()}))?;
    config::save(&cfg.data, SNAPSHOT, &protect(data, true)?)?;
    Ok(format!(
        "已保存检查设置快照。仅限当前 Windows 用户还原，不含账号、密钥或登录资料。\n\n{}",
        cfg.data.join(SNAPSHOT).display()
    ))
}
pub fn restore(cfg: &mut Config) -> io::Result<String> {
    let raw = config::read(&cfg.data.join(SNAPSHOT), 65536)?
        .ok_or_else(|| Error::other("未找到已保存的检查设置快照"))?;
    let bytes: Vec<u8> = serde_json::from_str(&raw)?;
    let doc: Value = serde_json::from_slice(&protect(bytes, false)?)?;
    if doc["format"] != "ClaudeHelp-Checks-1" {
        return Err(Error::other("不是本程序的检查设置快照"));
    }
    let selection: Selection = serde_json::from_value(doc["selection"].clone())?;
    cfg.options.disabled = selection.disabled.clone();
    cfg.validate()?;
    cfg.save_selection(&selection)?;
    Ok("已还原检测开关、降级选项和日志设置。".into())
}

fn version(v: &str) -> io::Result<[u32; 3]> {
    let mut parts = v.trim().trim_start_matches(['v', 'V']).split('.');
    let mut result = [0; 3];
    for part in &mut result {
        *part = parts
            .next()
            .and_then(|n| n.parse().ok())
            .ok_or_else(|| Error::other("无法解析原版版本号"))?;
    }
    if parts.next().is_some() {
        return Err(Error::other("原版版本格式不支持"));
    }
    Ok(result)
}
fn release(current: &str, doc: &Value) -> io::Result<String> {
    let latest = doc["tag_name"].as_str().unwrap_or_default();
    let available = version(latest)? > version(current)?;
    let status = if !available {
        "已是最新版本"
    } else {
        let assets = doc["assets"]
            .as_array()
            .ok_or_else(|| Error::other("更新资源缺失"))?;
        let prefix =
            format!("https://github.com/YOURSJEYO/claude-switcher/releases/download/{latest}/");
        for suffix in ["-windows.zip", "SHA256SUMS-release.txt"] {
            if !assets.iter().any(|a| {
                let file = a["name"].as_str().unwrap_or_default();
                file.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
                    && (if suffix.starts_with('-') {
                        file.ends_with(suffix)
                    } else {
                        file == suffix
                    })
                    && a["browser_download_url"] == format!("{prefix}{file}")
            }) {
                return Err(Error::other("缺少可信的 Windows 发布包或校验文件地址"));
            }
        }
        "发现原版更新，请交由管理员审核安装"
    };
    Ok(format!(
        "{status}\n已安装原版：{}\nGitHub 最新版：{latest}\n\n这是原版 PowerShell 的版本信息，不是 Rust 更新包。",
        current.trim()
    ))
}
pub fn update() -> io::Result<String> {
    let cfg = Config::load()?;
    let current = config::read(
        &folder(&FOLDERID_Profile)?.join(r".claude-switcher\version.txt"),
        128,
    )?
    .ok_or_else(|| Error::other("未找到原版安装版本"))?;
    version(&current)?;
    let response = Client::builder()
        .user_agent("ClaudeHelp-ReleaseCheck")
        .redirect(Policy::none())
        .timeout(Duration::from_secs(8))
        .build()
        .map_err(Error::other)?
        .get("https://api.github.com/repos/YOURSJEYO/claude-switcher/releases/latest")
        .send()
        .map_err(Error::other)?;
    if !response.status().is_success() {
        return Err(Error::other(format!("GitHub 返回 {}", response.status())));
    }
    let doc: Value = serde_json::from_reader(response.take(1_048_576))?;
    let msg = release(&current, &doc)?;
    config::save(
        &cfg.data,
        "upstream.json",
        &json!({"checked":network::now(),"version":doc["tag_name"]}),
    )?;
    Ok(msg)
}
pub fn cached(cfg: &Config) -> Option<String> {
    let doc: Value =
        serde_json::from_str(&config::read(&cfg.data.join("upstream.json"), 256).ok()??).ok()?;
    let current = config::read(
        &folder(&FOLDERID_Profile)
            .ok()?
            .join(r".claude-switcher\version.txt"),
        128,
    )
    .ok()??;
    let latest = doc["version"].as_str()?;
    let age = network::now().checked_sub(doc["checked"].as_u64()?)?;
    (age < 86400 && version(latest).ok()? > version(&current).ok()?)
        .then(|| format!("原版有更新：{latest}"))
}

pub fn proxy() -> io::Result<String> {
    let cfg = Config::load()?;
    let core = local::core_online(&cfg.mode);
    let tun = diagnostics::interfaces().is_some_and(|a| a.tun);
    let rules = local::rules(&cfg.mode);
    Ok(format!(
        "客户端：{}\n代理内核：{}\nTUN 网卡：{}\n规则状态：{:?} · {}\n\n未更改代理配置。",
        cfg.mode,
        if core { "运行中" } else { "未检测到" },
        if tun { "在线" } else { "未检测到" },
        rules.status,
        rules.detail
    ))
}

pub struct Region {
    country: String,
    locale: &'static str,
    timezone: &'static str,
    source: &'static str,
}
impl Region {
    fn from_country(country: String, iana: &str, source: &'static str) -> io::Result<Self> {
        let (locale, default) = match country.as_str() {
            "US" => ("en-US", "Eastern Standard Time"),
            "JP" => ("ja-JP", "Tokyo Standard Time"),
            "TW" => ("zh-TW", "Taipei Standard Time"),
            "HK" => ("zh-HK", "China Standard Time"),
            "SG" => ("en-SG", "Singapore Standard Time"),
            "GB" => ("en-GB", "GMT Standard Time"),
            "DE" => ("de-DE", "W. Europe Standard Time"),
            "FR" => ("fr-FR", "Romance Standard Time"),
            "KR" => ("ko-KR", "Korea Standard Time"),
            "AU" => ("en-AU", "AUS Eastern Standard Time"),
            "CA" => ("en-CA", "Eastern Standard Time"),
            "MY" => ("ms-MY", "Singapore Standard Time"),
            _ => return Err(Error::other("未匹配原版地区表，未修改设置")),
        };
        let timezone = match (country.as_str(), iana) {
            ("US", "America/Chicago") => "Central Standard Time",
            ("US", "America/Denver") => "Mountain Standard Time",
            ("US", "America/Los_Angeles") | ("CA", "America/Vancouver") => "Pacific Standard Time",
            _ => default,
        };
        Ok(Self {
            country,
            locale,
            timezone,
            source,
        })
    }
    pub fn preview(&self) -> String {
        format!(
            "出口地区：{}（{}）\n地区格式：{}\n目标时区：{}\n\n仅更新本程序的检测目标，保留 IP 绑定。是否保存？",
            self.country, self.source, self.locale, self.timezone
        )
    }
    pub fn save(&self, cfg: &Config) -> io::Result<String> {
        let targets = json!({"mode":cfg.mode,"country":self.country,"timezone":self.timezone,"locale":self.locale,"boundIp":cfg.bound});
        config::save(&cfg.data, "targets.json", &targets)?;
        Ok(format!(
            "检测目标已更新：{} · {} · {}\n未修改系统地区和时区。",
            self.country, self.locale, self.timezone
        ))
    }
}
pub fn locate() -> io::Result<Region> {
    let cfg = Config::load()?;
    let path = network::Path {
        cfg: &cfg,
        client: Client::builder()
            .redirect(Policy::none())
            .user_agent("ClaudeHelp")
            .timeout(Duration::from_secs(8))
            .build()
            .map_err(Error::other)?,
    };
    for (url, key) in [
        ("https://ipinfo.io/json", "country"),
        ("https://ipapi.co/json/", "country_code"),
        ("https://ifconfig.co/json", "country_iso"),
        ("https://www.cloudflare.com/cdn-cgi/trace", ""),
    ] {
        let Some(text) = path.fetch(url, None) else {
            continue;
        };
        if key.is_empty() {
            if let Some((_, cc)) = network::parse_ip(&text) {
                return Region::from_country(cc, "", url);
            }
        } else if let Ok(data) = serde_json::from_str::<Value>(&text)
            && let Some(cc) = data[key].as_str()
            && cc.len() == 2
            && cc.bytes().all(|b| b.is_ascii_alphabetic())
        {
            return Region::from_country(
                cc.to_ascii_uppercase(),
                data["timezone"].as_str().unwrap_or_default(),
                url,
            );
        }
    }
    Err(Error::other("无法确认出口地区，请检查代理、TUN 状态及连接"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn region_settings() {
        let dir = tempfile::tempdir().unwrap();
        let mut cfg = Config::parse("", "{}", dir.path().to_owned()).unwrap();
        cfg.bound = Some("192.0.2.1".parse().unwrap());
        let region = Region::from_country("US".into(), "America/Denver", "test").unwrap();
        region.save(&cfg).unwrap();
        let saved: Value = serde_json::from_str(
            &config::read(&cfg.data.join("targets.json"), 4096)
                .unwrap()
                .unwrap(),
        )
        .unwrap();
        assert_eq!(saved["boundIp"], "192.0.2.1");
        assert_eq!(saved["timezone"], "Mountain Standard Time");
        assert!(Region::from_country("CN".into(), "", "test").is_err());
    }
    #[test]
    fn update_manifest() {
        let mut doc = json!({"tag_name":"v1.11.0","assets":[]});
        assert!(release("1.10.0", &doc).is_err());
        for name in ["cs-windows.zip", "SHA256SUMS-release.txt"] {
            doc["assets"].as_array_mut().unwrap().push(json!({"name":name,"browser_download_url":format!("https://github.com/YOURSJEYO/claude-switcher/releases/download/v1.11.0/{name}")}));
        }
        assert!(release("1.10.0", &doc).unwrap().contains("发现"));
        assert!(release("1.11.0", &doc).unwrap().contains("最新"));
        doc["assets"][0]["browser_download_url"] = json!("https://example.org/a");
        assert!(release("1.10.0", &doc).is_err());
    }
    #[test]
    fn settings_only_roundtrip() {
        let temp = tempfile::tempdir().unwrap();
        let mut cfg = Config::parse(
            "",
            r#"{"disabled":["DNS"],"logging":true}"#,
            temp.path().to_owned(),
        )
        .unwrap();
        backup(&cfg).unwrap();
        cfg.options.disabled.clear();
        restore(&mut cfg).unwrap();
        assert_eq!(cfg.options.disabled, ["DNS"]);
        let mut data: Vec<u8> = serde_json::from_str(
            &config::read(&temp.path().join(SNAPSHOT), 65536)
                .unwrap()
                .unwrap(),
        )
        .unwrap();
        data[0] ^= 1;
        config::save(temp.path(), SNAPSHOT, &data).unwrap();
        assert!(restore(&mut cfg).is_err());
    }
}
