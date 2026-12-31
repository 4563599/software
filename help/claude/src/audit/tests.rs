use super::{network::*, *};
use serde_json::json;
use std::path::PathBuf;

fn settings(value: &str) -> Config {
    Config::parse("", value, PathBuf::new()).unwrap()
}

#[test]
fn seven_offline_cases_matching_frozen_release_report() {
    // Same observations as the reference run, with documentation-only IPs, not stored identities.
    use Status::{Fail, Pass, Warn};
    let t = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
    let cfg = Config::parse("", "{}", t.path().join("test")).unwrap();
    let (ip, country) = parse_ip("ip=192.0.2.1\nloc=US").unwrap();
    let expected = "192.0.2.1".parse().unwrap();
    history(&cfg, ip, 1000);
    let observations = [
        (2, compare(&cfg, ip, &country), Pass),
        (3, history(&cfg, ip, 1100), Pass),
        (7, dns_status(Some("198.18.0.55".parse().unwrap())), Pass),
        (8, udp_status(expected, &Default::default()), Warn),
        (10, local::rule_status("global", None, false), Pass),
        (12, asn_status("AS64496 Example", None), Warn),
        (13, reach_status(Some(200), Some(401)), Pass),
    ];
    for (i, result, reference) in observations {
        assert_eq!(result.status, reference, "{}", NAMES[i]);
    }
    assert_eq!(dns_status(Some(ip)).status, Fail);
    assert_eq!(udp_status(expected, &[expected].into()).status, Pass);
    assert_eq!(
        udp_status(expected, &["192.0.2.99".parse().unwrap()].into()).status,
        Fail
    );
    assert_eq!(reach_status(None, Some(401)).status, Fail);
    assert_eq!(local::rule_status("rule", None, false).status, Fail);
    assert_eq!(
        asn_status("AS64496 Example", Some("Cable/DSL/ISP")).status,
        Pass
    );
}

// Manual regression with an installed version. Only names and status codes are printed.
#[test]
#[ignore = "uses the local installation and historical report"]
fn compare_installed_offline() {
    let cfg = Config::load().unwrap();
    let mut report = Report::default();
    inspect_local(&cfg, &mut |i, r| report.record(i, r, &cfg));
    if cfg.source().is_none() {
        for (i, row) in reputation::check(&cfg, None, None).into_iter().enumerate() {
            report.record(14 + i, row, &cfg);
        }
    }
    compare_history(report);
}

fn compare_history(report: Report) {
    let home = crate::desktop::folder(&windows_sys::Win32::UI::Shell::FOLDERID_Profile).unwrap();
    let text = config::read(&home.join(r".claude-switcher\last-check.txt"), 65536)
        .unwrap()
        .unwrap();
    let mut seen = [false; 18];
    let (mut checked, mut matched) = (0, 0);
    for line in text.lines() {
        let Some((name, result)) = line.split_once('=') else {
            continue;
        };
        let Some(i) = NAMES.iter().position(|s| *s == name) else {
            continue;
        };
        assert!(!seen[i]);
        seen[i] = true;
        let expected = match result.split(':').next() {
            Some("ok") => Status::Pass,
            Some("warn") => Status::Warn,
            Some("fail") => Status::Fail,
            Some("skip") => Status::Skip,
            _ => panic!("invalid status"),
        };
        let got = report.rows[i].status;
        if got != Status::Waiting {
            println!("{name}: {expected:?} -> {got:?}");
            checked += 1;
            matched += usize::from(expected == got);
        }
    }
    assert!(seen.iter().all(|v| *v));
    println!("matched {matched}/{checked}, total {}", seen.len());
}

#[test]
fn windows_contract_is_identical_to_checkout() {
    let checkout = std::env::var_os("CLAUDE_SWITCHER_SOURCE");
    let src = checkout
        .as_ref()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../claude-switcher"))
        .join("windows/claude-switch.ps1");
    if checkout.is_none() && !src.is_file() {
        return;
    }
    let script = std::fs::read_to_string(src).unwrap();
    let fields = |prefix: &str| {
        let line = script
            .split_once(prefix)
            .unwrap()
            .1
            .split_once("@(")
            .unwrap()
            .1
            .split_once(')')
            .unwrap()
            .0;
        line.split(',')
            .map(|v| v.trim().trim_matches('\''))
            .collect::<Vec<_>>()
    };
    assert_eq!(fields("function Get-CheckItemNames"), NAMES);
    assert_eq!(
        fields("function ConvertTo-CheckConfig"),
        OPTIONAL.map(|i| NAMES[i])
    );
}

#[test]
fn incomplete_and_failed_checks_cannot_unlock() {
    let cfg = settings("{}");
    let mut report = Report::default();
    for i in 0..18 {
        report.record(i, Row::pass("ok"), &cfg);
    }
    assert!(!report.ready());
    report.finish();
    assert!(report.ready());
    for i in 0..18 {
        let mut failed = report.clone();
        failed.record(i, Row::fail("fail"), &cfg);
        assert!(!failed.ready());
        failed.record(i, Row::default(), &cfg);
        failed.finish();
        assert!(!failed.ready());
    }
}
#[test]
fn only_optional_items_may_skip_or_downgrade() {
    let cfg = settings(r#"{"disabled":["WebRTC"],"allowOptionalFailures":true}"#);
    let mut report = Report::default();
    for i in 0..18 {
        report.record(i, Row::fail("failure"), &cfg);
        let expected = if i == 8 {
            Status::Skip
        } else if OPTIONAL.contains(&i) {
            Status::Warn
        } else {
            Status::Fail
        };
        assert_eq!(report.rows[i].status, expected);
        if !OPTIONAL.contains(&i) {
            report.record(i, Row::pass("ok"), &cfg);
        }
    }
    report.finish();
    assert!(report.ready());
    report.rows[0] = Row::skip("invalid");
    assert!(!report.ready());
}
#[test]
fn confirmed_ip_keeps_region_and_is_not_in_exported_switches() {
    let tmp = tempfile::tempdir().unwrap();
    let mut cfg = settings("{}");
    cfg.data = tmp.path().join("prefs");
    let ip: std::net::IpAddr = "192.0.2.1".parse().unwrap();
    cfg.save_bound(Some(ip)).unwrap();
    let saved = || -> serde_json::Value {
        let text = config::read(&cfg.data.join("targets.json"), 4096)
            .unwrap()
            .unwrap();
        serde_json::from_str(&text).unwrap()
    };
    assert_eq!(saved()["country"], cfg.country);
    assert_eq!(saved()["timezone"], cfg.timezone);
    assert_eq!(saved()["mode"], cfg.mode);
    assert_eq!(saved()["boundIp"], "192.0.2.1");
    cfg.save_bound(Some("192.0.2.2".parse().unwrap())).unwrap();
    assert_eq!(saved()["boundIp"], "192.0.2.2");
    cfg.save_bound(None).unwrap();
    assert!(saved()["boundIp"].is_null());
    cfg.bound = Some(ip);
    assert!(
        !serde_json::to_string(&cfg.selection())
            .unwrap()
            .contains("192.0.2.1")
    );
}

#[test]
fn invalid_or_sensitive_config_is_handled() {
    for value in [
        r#"{"disabled":["出口IP"]}"#,
        r#"{"disabled":["DNS","DNS"]}"#,
        r#"{"ipReputation":{"url":"http://example.com"}}"#,
        r#"{"ipReputation":{"key":"a\nb"}}"#,
        r#"{"ipReputation":{"threshold":120}}"#,
        r#"{"ipReputation":{"cacheDays":0}}"#,
    ] {
        assert!(Config::parse("", value, PathBuf::new()).is_err());
    }
    let cfg = settings(
        r#"{"ipReputation":{"url":"https://example.com/?secret=sensitive","key":"private-test"}}"#,
    );
    let notice = cfg.notice();
    assert!(
        notice.contains("example.com")
            && !notice.contains("private-test")
            && !notice.contains("sensitive")
    );
}
#[test]
fn parses_four_egress_formats_and_bound_ip() {
    let ip = "1.1.1.1".parse().unwrap();
    let cfg = Config::parse(
        "$COUNTRY_TARGET = \"US\"\r\n$BOUND_IP = '1.1.1.1' # test",
        "{}",
        PathBuf::new(),
    )
    .unwrap();
    for response in [
        "ip=1.1.1.1\r\nloc=US\r\n",
        r#"{"ip":"1.1.1.1","country":"US"}"#,
        r#"{"ip":"1.1.1.1","country_code":"US","country":"United States"}"#,
        r#"{"ip":"1.1.1.1","country_code":"us"}"#,
    ] {
        assert_eq!(parse_ip(response), Some((ip, "US".to_string())));
    }
    assert!(parse_ip("loc=US").is_none());
    assert_eq!(compare(&cfg, ip, "US").status, Status::Pass);
    assert_eq!(compare(&cfg, ip, "JP").status, Status::Fail);
    assert_eq!(
        compare(&cfg, "1.0.0.1".parse().unwrap(), "US").status,
        Status::Fail
    );
}
#[test]
fn history_is_bounded_and_skips_expired_days() {
    let t = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
    let cfg = Config::parse("", "{}", t.path().join("history")).unwrap();
    let a = "192.0.2.1".parse().unwrap();
    assert_eq!(history(&cfg, a, 1).status, Status::Pass);
    for n in [2, 3] {
        assert_eq!(
            history(&cfg, format!("192.0.2.{n}").parse().unwrap(), n).status,
            Status::Warn
        );
    }
    assert_eq!(
        history(&cfg, "192.0.2.3".parse().unwrap(), 4).status,
        Status::Warn
    );
    assert_eq!(history(&cfg, a, 172810).status, Status::Pass);
}
#[test]
fn validates_stun_transaction_and_ip() {
    let mut buf = vec![1, 1, 0, 12, 0x21, 0x12, 0xa4, 0x42];
    buf.extend([0; 12]);
    buf.extend([0, 0x20, 0, 8, 0, 1, 0, 0, 0x20, 0x10, 0xa7, 0x46]);
    assert_eq!(stun_answer(&buf, &[0; 12]).unwrap().octets(), [1, 2, 3, 4]);
    assert!(stun_answer(&buf, &[1; 12]).is_none());
    for n in 0..buf.len() {
        assert!(stun_answer(&buf[..n], &[0; 12]).is_none());
    }
}
#[test]
fn no_proxy_path_means_zero_external_probes() {
    let cfg = settings("{}");
    let mut report = Report::default();
    network::run(&cfg, false, &mut |i, r| report.record(i, r, &cfg));
    assert_eq!(report.rows[2].status, Status::Fail);
    assert_eq!(report.rows[13].status, Status::Fail);
    for row in &report.rows[14..] {
        assert_eq!(row.detail, "未配置信誉数据源");
    }
}
#[test]
fn clash_requires_complete_prefix() {
    for invalid in ["https://example.org:9000", "127.0.0.1:0", "192.0.2.1:80"] {
        assert!(local::loopback(invalid).is_none());
    }
    assert!(local::loopback(":9090").unwrap().ip().is_loopback());
    let mut v: Vec<_> = [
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
    ]
    .iter()
    .map(|n| json!({"type":"DOMAIN-SUFFIX","payload":n}))
    .collect();
    for p in ["3478", "5349"] {
        v.push(json!({"type":"DstPort","payload":p}));
    }
    v.push(json!({"type":"AND","payload":"((NETWORK,UDP),(DST-PORT,19302))"}));
    assert!(local::pinned(&v));
    v.insert(0, v[1].clone());
    assert!(!local::pinned(&v));
}
