use super::{NAMES, OPTIONAL};
use crate::desktop::{directory, folder, metadata, validate_parent};
use reqwest::Url;
use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    io::{self, Error, Read, Write},
    net::IpAddr,
    path::{Path, PathBuf},
};
use windows_sys::Win32::UI::Shell::{FOLDERID_LocalAppData, FOLDERID_Profile};

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct Options {
    pub disabled: Vec<String>,
    pub allow_optional_failures: bool,
    #[serde(rename = "logging")]
    pub logging: bool,
    pub ip_reputation: Option<Source>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Source {
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub threshold: f64,
    #[serde(default = "week")]
    pub cache_days: u32,
}
fn week() -> u32 {
    7
}

pub struct Config {
    pub release_110: bool,
    pub mode: String,
    pub(super) proxy_group: String,
    pub country: String,
    pub timezone: String,
    pub locale: String,
    pub bound: Option<IpAddr>,
    pub options: Options,
    pub data: PathBuf,
}

#[derive(Deserialize, Serialize, Clone, Default)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Selection {
    #[serde(default)]
    pub logging: Option<bool>,
    pub disabled: Vec<String>,
    pub allow_optional_failures: bool,
}

pub fn read(path: &Path, limit: u64) -> io::Result<Option<String>> {
    let Some(m) = metadata(path)? else {
        return Ok(None);
    };
    validate_parent(path.parent().ok_or_else(|| Error::other("路径错误"))?)?;
    if !m.is_file() || m.len() > limit {
        return Err(Error::other("检查文件过大或无效"));
    }
    let mut text = String::new();
    File::open(path)?
        .take(limit + 1)
        .read_to_string(&mut text)?;
    if text.len() as u64 > limit {
        return Err(Error::other("检查文件过大"));
    }
    Ok(Some(text.trim_start_matches('\u{feff}').to_owned()))
}

pub fn save(dir: &Path, name: &str, data: &impl Serialize) -> io::Result<()> {
    let parent = dir.parent().ok_or_else(|| Error::other("缺少缓存目录"))?;
    validate_parent(parent)?;
    if !directory(dir)? {
        std::fs::create_dir(dir)?;
    }
    validate_parent(dir)?;
    let path = dir.join(name);
    if metadata(&path)?.is_some_and(|m| !m.is_file()) {
        return Err(Error::other("数据路径冲突"));
    }
    let mut out = tempfile::NamedTempFile::new_in(dir)?;
    out.write_all(&serde_json::to_vec(data)?)?;
    out.as_file().sync_all()?;
    out.persist(path).map_err(|e| e.error)?;
    Ok(())
}

fn constant<'a>(script: &'a str, name: &str, default: &'a str) -> &'a str {
    // Read only the fixed literal settings near the top. Never execute the installed script.
    script
        .lines()
        .take(15)
        .find_map(|line| {
            let (key, value) = line.split_once('=')?;
            if key.trim() != name {
                return None;
            }
            let value = value.trim();
            let q = value.chars().next()?;
            if !matches!(q, '"' | '\'') {
                return None;
            }
            Some(value[1..].split_once(q)?.0)
        })
        .unwrap_or(default)
}

impl Config {
    pub fn load() -> io::Result<Self> {
        let base = folder(&FOLDERID_Profile)?.join(".claude-switcher");
        let data = folder(&FOLDERID_LocalAppData)?.join("ClaudeHelp");
        let script = read(&base.join("claude-switch.ps1"), 1_048_576)?.unwrap_or_default();
        let options = match read(&data.join("checks.json"), 65536)? {
            Some(s) => s,
            None => read(&base.join("checks.json"), 65536)?.unwrap_or_else(|| "{}".into()),
        };
        let mut cfg = Self::parse(&script, &options, data)?;
        cfg.release_110 = !script.is_empty()
            && read(&base.join("version.txt"), 128)?
                .is_some_and(|v| matches!(v.trim(), "1.10.0" | "v1.10.0"));
        if let Some(text) = read(&cfg.data.join("selection.json"), 4096)? {
            let selection: Selection =
                serde_json::from_str(&text).map_err(|_| Error::other("检测开关配置无效"))?;
            cfg.options.disabled = selection.disabled;
            if let Some(enabled) = selection.logging {
                cfg.options.logging = enabled;
            }
            cfg.options.allow_optional_failures = selection.allow_optional_failures;
        }
        if let Some(targets) = read(&cfg.data.join("targets.json"), 4096)? {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields, rename_all = "camelCase")]
            struct Targets {
                mode: String,
                country: String,
                timezone: String,
                locale: String,
                bound_ip: Option<IpAddr>,
            }
            let targets: Targets = serde_json::from_str(&targets)
                .map_err(|_| Error::other("targets.json 格式无效"))?;
            cfg.mode = targets.mode;
            cfg.country = targets.country.to_ascii_uppercase();
            cfg.timezone = targets.timezone;
            cfg.locale = targets.locale;
            cfg.bound = targets.bound_ip;
        }
        if let Some(text) = read(&cfg.data.join("client.json"), 256)? {
            cfg.mode = serde_json::from_str(&text)?;
        }
        cfg.validate()?;
        Ok(cfg)
    }

    pub fn set_client(mut self, mode: &str) -> io::Result<()> {
        self.mode = mode.into();
        self.validate()?;
        save(&self.data, "client.json", &self.mode)
    }
    pub(super) fn parse(script: &str, raw: &str, data: PathBuf) -> io::Result<Self> {
        let options: Options =
            serde_json::from_str(raw).map_err(|_| Error::other("checks.json 检查配置无效"))?;
        let raw_bound = constant(script, "$BOUND_IP", "");
        let bound = if raw_bound.is_empty() {
            None
        } else {
            Some(
                raw_bound
                    .parse()
                    .map_err(|_| Error::other("绑定 IP 配置无效"))?,
            )
        };
        let cfg = Self {
            release_110: false,
            mode: constant(script, "$PROXY_MODE", "clash-verge").to_owned(),
            proxy_group: constant(script, "$PROXY_GROUP", "GLOBAL").to_owned(),
            country: constant(script, "$COUNTRY_TARGET", "US").to_ascii_uppercase(),
            timezone: constant(script, "$TZ_TARGET", "Eastern Standard Time").to_owned(),
            locale: constant(script, "$LOCALE_TARGET", "en-US").to_owned(),
            bound,
            options,
            data,
        };
        cfg.validate()?;
        Ok(cfg)
    }

    pub(super) fn validate(&self) -> io::Result<()> {
        if !matches!(
            self.mode.as_str(),
            "clash-verge"
                | "flclash"
                | "sing-box"
                | "clashx"
                | "surge"
                | "wireguard"
                | "other"
                | "auto"
        ) || self.country.len() != 2
            || !self.country.bytes().all(|c| c.is_ascii_uppercase())
            || [&self.timezone, &self.locale]
                .into_iter()
                .any(|v| v.is_empty() || v.len() > 90 || v.chars().any(char::is_control))
        {
            return Err(Error::other("代理或地区检测目标无效"));
        }
        for (i, name) in self.options.disabled.iter().enumerate() {
            if !OPTIONAL.iter().any(|&idx| name == NAMES[idx])
                || self.options.disabled[..i].contains(name)
            {
                return Err(Error::other("非关键检测项配置无效"));
            }
        }
        if let Some(s) = &self.options.ip_reputation {
            if !s.url.is_empty()
                && (!Url::parse(&s.url).is_ok_and(|u| {
                    u.scheme() == "https"
                        && u.host().is_some()
                        && u.username().is_empty()
                        && u.password().is_none()
                        && u.fragment().is_none()
                }) || s.url.chars().any(|c| c.is_control() || c.is_whitespace()))
            {
                return Err(Error::other("信誉数据源必须使用有效 HTTPS 地址"));
            }
            if s.key.chars().any(char::is_control)
                || !(0.0..=100.0).contains(&s.threshold)
                || !(1..=90).contains(&s.cache_days)
            {
                return Err(Error::other("信誉参数无效"));
            }
        }
        Ok(())
    }
    pub fn disabled(&self, i: usize) -> bool {
        self.options.disabled.iter().any(|s| s == NAMES[i])
    }
    pub fn selection(&self) -> Selection {
        Selection {
            logging: Some(self.options.logging),
            disabled: self.options.disabled.clone(),
            allow_optional_failures: self.options.allow_optional_failures,
        }
    }
    pub fn save_selection(&self, s: &Selection) -> io::Result<()> {
        save(&self.data, "selection.json", s)
    }
    pub fn save_bound(&self, bound: Option<IpAddr>) -> io::Result<()> {
        let targets = serde_json::json!({
            "mode": self.mode, "country": self.country, "timezone": self.timezone,
            "locale": self.locale, "boundIp": bound,
        });
        save(&self.data, "targets.json", &targets)
    }
    pub fn optional_warnings(&self) -> bool {
        self.options.allow_optional_failures
    }
    pub fn source(&self) -> Option<&Source> {
        self.options
            .ip_reputation
            .as_ref()
            .filter(|s| !s.url.is_empty())
    }
    pub fn notice(&self) -> String {
        let host = self
            .source()
            .and_then(|s| Url::parse(&s.url).ok())
            .and_then(|u| u.host_str().map(str::to_string))
            .unwrap_or_else(|| "未配置".into());
        format!(
            "代理：{}    目标：{} / {} / {}\n绑定 IP：{}    信誉来源：{}\n\n将读取本机网络、代理和客户端语言配置。联网项会向公网 IP、ASN、STUN、信誉服务及 Claude 官网和 API 发送探测，可能暴露出口 IP。IP 历史在本机保存 48 小时。\n\n不启动 Claude，不带账号凭据。继续检测？",
            self.mode,
            self.country,
            self.timezone,
            self.locale,
            if self.bound.is_some() {
                "已绑定"
            } else {
                "无"
            },
            host
        )
    }
}
