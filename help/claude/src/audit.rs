mod config;
pub mod egress;
pub mod guard;
mod guard_task;
mod local;
pub mod maintenance;
mod network;
mod proxy_repair;
pub mod repair;
mod reputation;
pub mod tools;

use crate::diagnostics;
pub use config::{Config, Selection};
use std::{sync::mpsc::Sender, time::SystemTime};

pub const NAMES: [&str; 18] = [
    "代理内核",
    "TUN网卡",
    "出口IP",
    "IP一致",
    "时区",
    "地区",
    "IPv6",
    "DNS",
    "WebRTC",
    "保镖",
    "规则置顶",
    "客户端语言",
    "ASN属性",
    "生态可达性",
    "IP纯净度",
    "IP代理标记",
    "IP机房属性",
    "IP黑名单",
];
pub const OPTIONAL: [usize; 10] = [3, 7, 8, 11, 12, 13, 14, 15, 16, 17];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Status {
    #[default]
    Waiting,
    Pass,
    Warn,
    Fail,
    Skip,
}

#[derive(Clone, Debug, Default)]
pub struct Row {
    pub status: Status,
    pub detail: String,
}
impl Row {
    fn pass(s: impl Into<String>) -> Self {
        Self {
            status: Status::Pass,
            detail: s.into(),
        }
    }
    fn warn(s: impl Into<String>) -> Self {
        Self {
            status: Status::Warn,
            detail: s.into(),
        }
    }
    fn fail(s: impl Into<String>) -> Self {
        Self {
            status: Status::Fail,
            detail: s.into(),
        }
    }
    fn skip(s: impl Into<String>) -> Self {
        Self {
            status: Status::Skip,
            detail: s.into(),
        }
    }
    fn compare(actual: &str, target: &str) -> Self {
        if actual.eq_ignore_ascii_case(target) {
            Self::pass(actual)
        } else {
            Self::fail(format!("{actual}，期望 {target}"))
        }
    }
}

#[derive(Clone, Default)]
pub struct Report {
    pub rows: [Row; 18],
    pub finished: Option<SystemTime>,
}
impl Report {
    pub fn ready(&self) -> bool {
        self.finished.is_some()
            && self
                .rows
                .iter()
                .enumerate()
                .all(|(i, row)| match row.status {
                    Status::Pass | Status::Warn => true,
                    Status::Skip => OPTIONAL.contains(&i),
                    _ => false,
                })
    }
    pub fn count(&self, s: Status) -> usize {
        self.rows.iter().filter(|v| v.status == s).count()
    }
    pub fn summary(&self) -> String {
        let pending = self.count(Status::Waiting);
        if pending == 18 {
            return "等待检测".into();
        }
        if pending != 0 {
            return format!("已检测 {} / 18", 18 - pending);
        }
        format!(
            "通过 {}   失败 {}   警告 {}   跳过 {}",
            self.count(Status::Pass),
            self.count(Status::Fail),
            self.count(Status::Warn),
            self.count(Status::Skip)
        )
    }
    fn record(&mut self, i: usize, mut result: Row, cfg: &Config) {
        if cfg.disabled(i) {
            result = Row::skip("设置中已关闭");
        } else if OPTIONAL.contains(&i) && cfg.optional_warnings() && result.status == Status::Fail
        {
            result = Row::warn(format!("非关键失败：{}", result.detail));
        }
        self.rows[i] = result;
    }
    pub fn interrupted(&mut self) {
        if self.count(Status::Waiting) == 0 {
            self.rows[0] = Row::fail("检测线程未正常完成，请重新检测");
        }
        self.finish();
    }
    fn finish(&mut self) {
        for row in &mut self.rows {
            if row.status == Status::Waiting {
                *row = Row::fail("检测中断，缺少结果");
            }
        }
        self.finished = Some(SystemTime::now());
    }
}

pub fn run(cfg: Config, tx: Sender<Report>) {
    let mut report = Report::default();
    let mut send = |i: usize, row: Row| {
        if report.rows[i].status != Status::Waiting {
            report.rows[i] = Row::fail("检测结果重复");
        } else {
            report.record(i, row, &cfg);
        }
        let _ = tx.send(report.clone());
    };
    let alive = inspect_local(&cfg, &mut send);
    send(10, local::rules(&cfg.mode));
    network::run(&cfg, alive, &mut send);
    report.finish();
    if cfg.options.logging
        && let Err(e) = tools::log(&cfg, &report)
    {
        report.rows[0]
            .detail
            .push_str(&format!("（本地日志写入失败：{e}）"));
    }
    let _ = tx.send(report);
}

fn inspect_local(cfg: &Config, send: &mut impl FnMut(usize, Row)) -> bool {
    let core = local::core_online(&cfg.mode);
    let interfaces = diagnostics::interfaces();
    let tun = interfaces.as_ref().is_some_and(|v| v.tun);
    let mode = cfg.mode.as_str();
    send(
        0,
        match (mode, core, tun) {
            ("other", _, true) => Row::pass("其他客户端，仅校验 TUN"),
            ("other", _, false) => Row::fail("其他客户端，未检测到 TUN"),
            (_, true, _) => Row::pass(format!("{mode} 运行中")),
            _ => Row::fail(format!("{mode} 未运行或不可读")),
        },
    );
    send(
        1,
        if tun {
            Row::pass("检测到在线虚拟网卡")
        } else {
            Row::fail("未检测到在线 TUN")
        },
    );
    send(4, Row::compare(&diagnostics::timezone(), &cfg.timezone));
    send(5, Row::compare(&diagnostics::locale(), &cfg.locale));
    send(6, repair::binding_row(repair::bindings()));
    send(9, local::bodyguard(cfg.release_110));
    send(
        11,
        if cfg.disabled(11) {
            Row::default()
        } else {
            local::language(&cfg.locale)
        },
    );
    core && tun
}

#[cfg(test)]
mod tests;
