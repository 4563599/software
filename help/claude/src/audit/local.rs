use super::{Row, config::read};
use crate::desktop::{discover, folder, process_exists};
use reqwest::{blocking::Client, redirect::Policy};
use serde::Deserialize;
use serde_json::Value;
use std::{
    io::Read,
    net::SocketAddr,
    ptr::{null, null_mut},
    time::Duration,
};
use windows::Win32::{
    Foundation::VARIANT_BOOL,
    System::{Com::*, TaskScheduler::*, Variant::VARIANT},
};
use windows::core::BSTR;
use windows_sys::Win32::{
    System::Services::*,
    UI::Shell::{FOLDERID_LocalAppData, FOLDERID_Profile, FOLDERID_RoamingAppData},
};

fn wireguard() -> std::io::Result<bool> {
    // Read the running service names, not service paths or command lines.
    unsafe {
        let scm = OpenSCManagerW(null(), null(), SC_MANAGER_ENUMERATE_SERVICE);
        if scm.is_null() {
            return Err(std::io::Error::last_os_error());
        }
        let mut buf = vec![0u64; 32768];
        let (mut needed, mut count) = (0, 0);
        let ok = EnumServicesStatusExW(
            scm,
            SC_ENUM_PROCESS_INFO,
            SERVICE_WIN32,
            SERVICE_ACTIVE,
            buf.as_mut_ptr().cast(),
            262144,
            &mut needed,
            &mut count,
            null_mut(),
            null(),
        );
        let error = std::io::Error::last_os_error();
        CloseServiceHandle(scm);
        if ok == 0 {
            return Err(error);
        }
        let rows = std::slice::from_raw_parts(
            buf.as_ptr().cast::<ENUM_SERVICE_STATUS_PROCESSW>(),
            count as usize,
        );
        Ok(rows.iter().any(|r| {
            r.ServiceStatusProcess.dwCurrentState == SERVICE_RUNNING
                && !r.lpServiceName.is_null()
                && "wireguardtunnel".bytes().enumerate().all(|(i, b)| {
                    *r.lpServiceName.add(i) == b as u16
                        || *r.lpServiceName.add(i) == b.to_ascii_uppercase() as u16
                })
        }))
    }
}

pub fn core_online(mode: &str) -> bool {
    core_state(mode).unwrap_or(false)
}
pub(super) fn core_state(mode: &str) -> std::io::Result<bool> {
    if mode == "other" {
        return Ok(true);
    }
    if mode == "wireguard" {
        return wireguard();
    }
    let found = process_exists(|name| {
        let found = match name {
            n if n.starts_with("verge-mihomo") => "clash-verge",
            "flclash.exe" | "flclashcore.exe" => "flclash",
            "sing-box.exe" => "sing-box",
            "clashx.exe" => "clashx",
            "surge.exe" => "surge",
            _ => return false,
        };
        mode == "auto" || mode == found
    })?;
    if !found && mode == "auto" {
        wireguard()
    } else {
        Ok(found)
    }
}

fn query_task(release_110: bool) -> windows::core::Result<Row> {
    unsafe {
        let service: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
        let blank = VARIANT::default();
        service.Connect(&blank, &blank, &blank, &blank)?;
        let root = service.GetFolder(&BSTR::from("\\"))?;
        let task = root.GetTask(&BSTR::from("ClaudeBodyguard"))?;
        let state = task.State()?;
        if state == TASK_STATE_DISABLED {
            return Ok(Row::fail("计划任务已禁用"));
        }
        if state != TASK_STATE_RUNNING {
            return Ok(Row::fail("计划任务未运行"));
        }
        let s = task.Definition()?.Settings()?;
        let (mut stop, mut prevent) = (VARIANT_BOOL::default(), VARIANT_BOOL::default());
        let mut limit = BSTR::default();
        s.DisallowStartIfOnBatteries(&mut prevent)?;
        s.StopIfGoingOnBatteries(&mut stop)?;
        s.ExecutionTimeLimit(&mut limit)?;
        if stop.0 != 0
            || prevent.0 != 0
            || !matches!(limit.to_string().as_str(), "" | "PT0S" | "P0D" | "00:00:00")
        {
            return Ok(task_limit(release_110));
        }
        Ok(Row::pass("计划任务运行中"))
    }
}

fn task_limit(release_110: bool) -> Row {
    if release_110 {
        Row::pass("原版 1.10.0：已注册，正在运行。有电池或超时限制。")
    } else {
        Row::warn("任务在运行，但有电池或超时限制")
    }
}

#[test]
fn running_task_limits_are_reported_per_version() {
    assert_eq!(task_limit(true).status, super::Status::Pass);
    assert!(task_limit(true).detail.contains("限制"));
    assert_eq!(task_limit(false).status, super::Status::Warn);
}

pub fn bodyguard(release_110: bool) -> Row {
    if let Some(row) = super::guard_task::audit_status() {
        return row;
    }
    unsafe {
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
            return Row::fail("无法连接任务计划程序");
        }
        let result = query_task(release_110);
        CoUninitialize();
        result.unwrap_or_else(|_| Row::fail("未安装 ClaudeBodyguard 或无权读取"))
    }
}

pub fn language(target: &str) -> Row {
    #[derive(Deserialize)]
    struct Settings {
        locale: String,
    }
    let locale = discover()
        .ok()
        .and_then(|s| {
            read(&s.live.join("config.json"), 1024 * 1024)
                .ok()
                .flatten()
        })
        .and_then(|text| serde_json::from_str::<Settings>(&text).ok())
        .map(|v| v.locale);
    let Some(locale) = locale.filter(|v| {
        v.len() <= 48
            && v.split('-').enumerate().all(|(i, part)| {
                if i == 0 {
                    (2..=3).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_alphabetic())
                } else {
                    (2..=8).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_alphanumeric())
                }
            })
    }) else {
        return Row::warn("未能读取客户端语言");
    };
    let want = target.split('-').next().unwrap_or_default();
    if locale
        .split('-')
        .next()
        .unwrap_or_default()
        .eq_ignore_ascii_case(want)
    {
        Row::pass(locale)
    } else {
        Row::warn(format!("{locale}，期望 {want} 语系"))
    }
}

pub(super) const DOMAINS: [&str; 13] = [
    "claude.ai",
    "claude.com",
    "anthropic.com",
    "claudeusercontent.com",
    "challenges.cloudflare.com",
    "datadoghq.com",
    "segment.io",
    "stripe.com",
    "stripe.network",
    "stripecdn.com",
    "intercom.io",
    "intercomcdn.com",
    "intercomassets.com",
];
pub(super) const PORTS: [&str; 3] = ["3478", "5349", "19302"];

pub(super) fn pinned(rules: &[Value]) -> bool {
    if rules.len() < 16 {
        return false;
    }
    let mut domains = [false; 13];
    let mut ports = [false; 3];
    for r in &rules[..16] {
        let ty = r["type"]
            .as_str()
            .unwrap_or_default()
            .to_ascii_lowercase()
            .replace(['-', '_'], "");
        let val = r["payload"]
            .as_str()
            .unwrap_or_default()
            .to_ascii_lowercase();
        if ty == "domainsuffix"
            && let Some(i) = DOMAINS.iter().position(|s| *s == val)
        {
            domains[i] = true;
        }
        for (i, port) in PORTS.iter().enumerate() {
            ports[i] |= ty == "dstport" && val == *port
                || val
                    .split("dst-port,")
                    .skip(1)
                    .any(|t| t.split([',', ')']).next() == Some(port));
        }
    }
    domains.into_iter().all(|v| v) && ports.into_iter().all(|v| v)
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
struct Controller {
    mode: String,
    external_controller: String,
    secret: String,
}

pub(super) fn loopback(addr: &str) -> Option<SocketAddr> {
    let addr = addr
        .trim()
        .trim_start_matches("http://")
        .trim_end_matches('/');
    let s = if let Ok(port) = addr.trim_start_matches(':').parse::<u16>() {
        SocketAddr::from(([127, 0, 0, 1], port))
    } else {
        addr.replacen("localhost:", "127.0.0.1:", 1).parse().ok()?
    };
    if s.port() == 0 {
        return None;
    }
    if s.ip().is_unspecified() {
        return Some(SocketAddr::from(([127, 0, 0, 1], s.port())));
    }
    s.ip().is_loopback().then_some(s)
}

fn set_endpoint(config: &mut Controller, endpoint: &str) {
    if loopback(endpoint) != loopback(&config.external_controller) {
        config.secret.clear();
    }
    config.external_controller = endpoint.to_string();
}
#[test]
fn endpoint_override_does_not_forward_credentials() {
    let mut c = Controller {
        external_controller: "127.0.0.1:9090".into(),
        secret: "test".into(),
        ..Default::default()
    };
    set_endpoint(&mut c, "9090");
    assert_eq!(c.secret, "test");
    set_endpoint(&mut c, "9091");
    assert!(c.secret.is_empty());
}
fn controller(mode: &str) -> (Controller, bool) {
    let fl = mode == "flclash"
        || (mode == "auto" && core_online("flclash") && !core_online("clash-verge"));
    let mut config = Controller::default();
    let mut managed = false;
    for id in [FOLDERID_RoamingAppData, FOLDERID_LocalAppData] {
        let Ok(base) = folder(&id) else { continue };
        let root = base.join(if fl {
            r"com.follow\clash"
        } else {
            "io.github.clash-verge-rev.clash-verge-rev"
        });
        managed |= read(&root.join(r"profiles\Script.js"), 2_000_000)
            .ok()
            .flatten()
            .is_some_and(|s| s.contains("// >>> claude-switcher managed rules >>>"));
        for name in ["clash-verge.yaml", "config.yaml", "verge.yaml"] {
            if fl && name != "config.yaml" {
                continue;
            }
            if let Some(c) = read(&root.join(name), 8_000_000)
                .ok()
                .flatten()
                .and_then(|s| serde_yaml_ng::from_str::<Controller>(&s).ok())
            {
                if config.mode.is_empty() {
                    config.mode = c.mode;
                }
                if config.external_controller.is_empty() && !c.external_controller.is_empty() {
                    config.external_controller = c.external_controller;
                    config.secret = c.secret;
                }
            }
        }
    }
    if fl
        && let Ok(base) = folder(&FOLDERID_Profile)
        && let Ok(Some(v)) = read(&base.join(r".claude-switcher\flclash-controller.txt"), 128)
        && !v.trim().is_empty()
    {
        set_endpoint(&mut config, v.trim());
    }
    if fl
        && let Ok(base) = folder(&FOLDERID_LocalAppData)
        && let Ok(Some(v)) = read(&base.join(r"ClaudeHelp\flclash-controller.txt"), 128)
        && !v.trim().is_empty()
    {
        set_endpoint(&mut config, v.trim());
    }
    (config, managed)
}

pub fn rules(mode: &str) -> Row {
    let (mode, rules, managed) = rules_snapshot(mode, false);
    rule_status(&mode, rules.as_ref(), managed)
}

pub(super) fn rules_snapshot(mode: &str, live_only: bool) -> (String, Option<Value>, bool) {
    let (config, managed) = controller(mode);
    let local = loopback(&config.external_controller);
    let client = Client::builder()
        .redirect(Policy::none())
        .no_proxy()
        .timeout(Duration::from_secs(4))
        .build()
        .ok();
    let get = |path: &str| -> Option<Value> {
        let mut r = client.as_ref()?.get(format!("http://{}{path}", local?));
        if !config.secret.is_empty() {
            r = r.bearer_auth(&config.secret);
        }
        let res = r.send().ok()?;
        if !res.status().is_success() {
            return None;
        }
        serde_json::from_reader(res.take(8_000_000)).ok()
    };
    let live = get("/configs");
    let mode = live
        .as_ref()
        .and_then(|v| v["mode"].as_str())
        .unwrap_or(if live_only { "" } else { &config.mode })
        .to_ascii_lowercase();
    let rules = if mode == "rule" { get("/rules") } else { None };
    (mode, rules, managed)
}

pub(super) fn rule_status(mode: &str, rules: Option<&Value>, managed: bool) -> Row {
    match mode {
        "global" | "direct" => Row::pass(format!("{mode} 模式，规则不适用")),
        "rule" => match rules.and_then(|v| v["rules"].as_array()) {
            Some(rows) if pinned(rows) => Row::pass("前 16 条含 13 个域名与 3 个端口"),
            Some(_) => Row::fail("内核未加载完整置顶规则"),
            None if managed => Row::warn("已有配置，无法核实内核规则"),
            _ => Row::fail("未配置或无法读取规则"),
        },
        _ => Row::warn("无法确认 Clash 模式"),
    }
}
