use super::*;
use crate::audit::guard::{Link, Stats, Worker};
use crate::audit::maintenance::{self, Region};
use crate::audit::{Row, repair::Plan};
use std::net::IpAddr;
enum Task {
    Suggest(io::Result<IpAddr>),
    Info(String),
    Region(Region),
    Preview(Plan),
    Done(Row, String),
    Switched(String),
}
use crate::audit::{self, Config, Report, Selection};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

pub(super) const TIMER: usize = 41;
pub(super) const MONITOR: usize = 42;
type Switch = (Store, View, Slot);

#[derive(Default, PartialEq, Eq, Clone, Copy)]
pub(super) enum Page {
    #[default]
    Home,
    Tools,
    Settings,
}

#[derive(Default)]
pub(super) struct Screen {
    pub page: Page,
    pub state: Option<(Store, View)>,
    pub problem: Option<String>,
    pub proxy: String,
    pub client_ready: bool,
    pub target_info: String,
    pub report: Report,
    pub result_anchor: usize,
    pub selected: Option<usize>,
    pub selection: Selection,
    pub binding: Option<IpAddr>,
    pub ip_hint: String,
    pub ip_seed: String,
    pub tool: usize,
    pub output: String,
    pub notice: String,
    pub guard: Stats,
    worker: Option<Worker>,
    receiver: Option<Receiver<Report>>,
    repair: Option<Receiver<io::Result<Task>>>,
    target: Option<Switch>,
    committing: bool,
}
thread_local! {pub(super) static SCREEN:RefCell<Screen>=RefCell::default();}

impl Screen {
    pub fn view(&self) -> Option<&View> {
        self.state.as_ref().map(|(_, v)| v)
    }
    pub fn busy(&self) -> bool {
        self.receiver.is_some() || self.repairing()
    }
    pub fn accounts_ready(&self) -> bool {
        !self.busy()
            && !self.switching()
            && self.client_ready
            && self
                .view()
                .is_some_and(|v| !v.recovery && v.current.is_some())
            && self.report.ready()
            && self.guard.link == Link::Online
    }
    pub fn repairing(&self) -> bool {
        self.repair.is_some()
    }
    pub fn switching(&self) -> bool {
        self.target.is_some() || self.committing
    }
    pub fn nav(&self) -> usize {
        match self.page {
            Page::Home => HOME,
            Page::Tools => TOOLS,
            Page::Settings => SETTINGS,
        }
    }
    pub fn enabled(&self, id: usize) -> bool {
        if id == LOGGING {
            return self.selection.logging.unwrap_or(false);
        }
        if id == DOWNGRADE {
            self.selection.allow_optional_failures
        } else {
            !self
                .selection
                .disabled
                .iter()
                .any(|n| *n == NAMES[id - FIRST])
        }
    }
    pub fn refresh(&mut self) {
        match discover().and_then(|store| store.inspect().map(|v| (store, v))) {
            Ok(pair) => {
                self.problem = if pair.1.recovery {
                    ensure_closed().err().map(|e| e.to_string())
                } else {
                    None
                };
                self.state = Some(pair);
            }
            Err(e) => {
                self.state = None;
                self.problem = Some(e.to_string());
            }
        }
        match Config::load() {
            Ok(c) => {
                if self.notice.is_empty()
                    && let Some(msg) = maintenance::cached(&c)
                {
                    self.notice = msg;
                }
                self.client_ready = true;
                self.binding = c.bound;
                self.proxy = match c.mode.as_str() {
                    "clash-verge" => "Clash Verge",
                    "flclash" => "FlClash",
                    "clashx" => "ClashX",
                    "wireguard" => "WireGuard",
                    "surge" => "Surge",
                    "other" => "其他 TUN 客户端",
                    "auto" => "自动识别",
                    _ => c.mode.as_str(),
                }
                .to_string();
                self.target_info = format!("{}   /   {}", c.country, c.locale);
            }
            Err(_) => {
                self.client_ready = false;
                self.proxy = "配置不可用".into();
                self.target_info.clear();
            }
        }
    }
    pub fn reset_report(&mut self) {
        self.report = Report::default();
        self.selected = None;
        self.result_anchor = 0;
    }
    pub fn show_results(&self) -> bool {
        self.selected.is_some()
            || self.receiver.is_some()
            || self.report.finished.is_some()
            || self.report.rows.iter().any(|r| r.status != Status::Waiting)
    }
    pub fn result_text(&self, i: usize) -> &str {
        let row = &self.report.rows[i];
        if !row.detail.is_empty() {
            &row.detail
        } else if row.status != Status::Waiting {
            "无详细信息"
        } else if self.receiver.is_some() {
            "等待检测结果"
        } else {
            "尚未检测"
        }
    }
    fn select_result(&mut self, i: usize) {
        self.result_anchor = i;
        self.selected = Some(i);
    }
    pub fn alert(&self) -> Option<String> {
        if self.guard.link == Link::Stopped {
            return Some("网络守护已停止，请重启切换器".into());
        }
        if self.guard.link == Link::IpMismatch && self.guard.failed == 0 {
            return Some("出口 IP 不匹配，已禁止启动 Claude".into());
        }
        if self.guard.link == Link::Unverified {
            return Some("出口 IP 暂未确认，已暂停启动 Claude".into());
        }
        if self.guard.failed > 0 {
            return Some("未能结束全部 Claude 进程，请查看网络守护".into());
        }
        if self.committing {
            return Some("正在确认账号并打开 Claude…".into());
        }
        if self.repairing() {
            return Some("正在处理系统修复，请稍候".into());
        }
        if let Some((_, _, slot)) = &self.target {
            return Some(format!("正在复查账号 {} 的启动环境…", slot.label()));
        }
        if self.view().is_some_and(|v| v.recovery) {
            return Some("发现未完成的切换，请先恢复。".into());
        }
        if let Some(e) = &self.problem {
            return Some(e.clone());
        }
        if !self.notice.is_empty() {
            return Some(self.notice.clone());
        }
        None
    }
    pub fn recent(&self) -> String {
        if let Some(msg) = self.alert() {
            return msg;
        }
        if self.view().is_some_and(|v| !v.managed) {
            return "现有资料将归入账号 A".into();
        }
        "账号资料目录正常".into()
    }
}

pub(super) fn refresh_checks(hwnd: HWND) -> io::Result<()> {
    begin_audit(hwnd, None)
}

fn begin_audit(hwnd: HWND, target: Option<Switch>) -> io::Result<()> {
    // Invalidate the previous result even when the next check cannot start.
    SCREEN.with_borrow_mut(|s| {
        s.reset_report();
        s.notice.clear();
    });
    let cfg = Config::load()?;
    let (tx, rx) = channel();
    if unsafe { SetTimer(hwnd, TIMER, 150, None) } == 0 {
        return Err(Error::last_os_error());
    }
    if let Err(e) = std::thread::Builder::new()
        .name("environment-check".into())
        .spawn(move || audit::run(cfg, tx))
    {
        unsafe {
            KillTimer(hwnd, TIMER);
        }
        return Err(e);
    }
    SCREEN.with_borrow_mut(|s| {
        s.target = target;
        s.receiver = Some(rx);
    });
    Ok(())
}

fn repair(hwnd: HWND, plan: Option<Plan>) -> io::Result<()> {
    let applying = plan.is_some();
    background(hwnd, move || match plan {
        None => Plan::inspect().map(Task::Preview),
        Some(p) => p.apply().map(|(row, msg)| Task::Done(row, msg)),
    })?;
    if applying {
        SCREEN.with_borrow_mut(|s| {
            s.reset_report();
            s.notice.clear();
        });
    }
    Ok(())
}
fn background(
    hwnd: HWND,
    job: impl FnOnce() -> io::Result<Task> + Send + 'static,
) -> io::Result<()> {
    let (tx, rx) = channel();
    if unsafe { SetTimer(hwnd, TIMER, 150, None) } == 0 {
        return Err(Error::last_os_error());
    }
    if let Err(e) = std::thread::Builder::new().spawn(move || {
        let _ = tx.send(job());
    }) {
        unsafe {
            KillTimer(hwnd, TIMER);
        }
        return Err(e);
    }
    SCREEN.with_borrow_mut(|s| {
        s.repair = Some(rx);
    });
    Ok(())
}
fn output(msg: String) {
    SCREEN.with_borrow_mut(|s| s.output = msg);
}
pub(super) fn start_guard(hwnd: HWND) -> io::Result<()> {
    let worker = Worker::start()?;
    if unsafe { SetTimer(hwnd, MONITOR, 500, None) } == 0 {
        return Err(Error::last_os_error());
    }
    SCREEN.with_borrow_mut(|s| s.worker = Some(worker));
    Ok(())
}
pub(super) fn stop_guard(hwnd: HWND) {
    unsafe {
        KillTimer(hwnd, MONITOR);
    }
    SCREEN.with_borrow_mut(|s| s.worker = None);
}
pub(super) fn details(g: &Stats) -> String {
    let date = |time: Option<std::time::SystemTime>| {
        time.and_then(paint::date).unwrap_or_else(|| "无".into())
    };
    let stamp = g
        .checked
        .and_then(|t| {
            let base = paint::date(t)?;
            let sec = t.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() % 60;
            Some(format!("{base}:{sec:02}"))
        })
        .unwrap_or_else(|| "尚未检查".to_owned());
    let pin = g
        .bound
        .map_or_else(|| "未绑定".to_owned(), |ip| ip.to_string());
    let ip = if g.bound.is_none() {
        "未启用".to_string()
    } else if g.ip_delegated {
        "由另一实例检查".to_string()
    } else {
        g.observed
            .map_or_else(|| "未取得".to_string(), |ip| ip.to_string())
    };
    format!(
        "状态：{}    最近检查：{stamp}\n允许出口：{pin}    实测出口：{ip}\n断线守护：{}    间隔：3 秒\n本窗口已结束 {} 个进程    最近处理：{}    未完成：{}\n\n代理断线、TUN 离线或出口 IP 不匹配时，强制结束 Claude。",
        g.link.label(),
        if g.delegated {
            "后台或其他实例"
        } else {
            "本窗口"
        },
        g.ended,
        date(g.last_event),
        g.failed
    )
}
pub(super) fn monitor(hwnd: HWND) {
    let changed = SCREEN.with_borrow_mut(|s| {
        let Some(worker) = s.worker.as_ref() else {
            return false;
        };
        let mut changed = false;
        loop {
            match worker.reports.try_recv() {
                Ok(stats) => {
                    if stats.ended > s.guard.ended {
                        s.notice = format!(
                            "{}，已结束 {} 个 Claude 进程",
                            stats.link.label(),
                            stats.ended - s.guard.ended
                        );
                        if s.view().is_some_and(|v| v.recovery) {
                            s.problem = ensure_closed().err().map(|e| e.to_string());
                        }
                    }
                    s.guard = stats;
                    changed = true;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    s.guard.link = Link::Stopped;
                    s.worker = None;
                    changed = true;
                    break;
                }
            }
        }
        if changed && s.tool == WATCH {
            s.output = details(&s.guard);
        }
        changed
    });
    if changed {
        redraw(hwnd);
    }
}
pub(super) fn poll(hwnd: HWND) {
    let task = SCREEN.with_borrow(|s| s.repair.as_ref().map(|rx| rx.try_recv()));
    if let Some(result) = task {
        if matches!(result, Err(TryRecvError::Empty)) {
            return;
        }
        unsafe {
            KillTimer(hwnd, TIMER);
        }
        let committing = SCREEN.with_borrow_mut(|s| {
            s.repair = None;
            std::mem::take(&mut s.committing)
        });
        let result = result.unwrap_or_else(|_| Err(Error::other("后台操作异常退出，请重新检查")));
        match result {
            Ok(Task::Switched(msg)) => after_switch(hwnd, msg),
            Ok(Task::Info(msg)) => output(msg),
            Ok(Task::Suggest(result)) => match result {
                Ok(ip) => {
                    set_ip_input(hwnd, Some(ip));
                    SCREEN.with_borrow_mut(|s| {
                        s.ip_hint = "Clash Verge 全局 TUN · 末端节点候选，尚未确认".into()
                    });
                }
                Err(e) => SCREEN.with_borrow_mut(|s| s.ip_hint = e.to_string()),
            },
            Ok(Task::Region(r)) => {
                if message(
                    hwnd,
                    &r.preview(),
                    MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION,
                ) == IDYES
                {
                    match Config::load().and_then(|c| r.save(&c)) {
                        Ok(msg) => SCREEN.with_borrow_mut(|s| {
                            s.refresh();
                            s.reset_report();
                            s.output = msg;
                        }),
                        Err(e) => output(e.to_string()),
                    }
                } else {
                    output("已取消，检测目标未修改。".into())
                }
            }
            Ok(Task::Preview(p)) => {
                if message(
                    hwnd,
                    &p.preview(),
                    MB_ICONWARNING | MB_YESNO | MB_DEFBUTTON2,
                ) == IDYES
                    && let Err(e) = repair(hwnd, Some(p))
                {
                    message(hwnd, &e.to_string(), MB_ICONWARNING);
                }
            }
            Ok(Task::Done(row, msg)) => {
                SCREEN.with_borrow_mut(|s| {
                    s.report.rows[6] = row;
                    s.notice = msg.lines().next().unwrap_or_default().to_owned();
                    s.refresh();
                });
                redraw(hwnd);
                message(hwnd, &msg, MB_OK | MB_ICONINFORMATION);
                if let Err(e) = refresh_checks(hwnd) {
                    message(hwnd, &e.to_string(), MB_ICONWARNING);
                }
            }
            Err(e) => {
                if committing {
                    after_switch(hwnd, e.to_string());
                } else if SCREEN.with_borrow(|s| s.page == Page::Tools) {
                    output(format!("操作未完成：{e}"))
                } else {
                    message(hwnd, &format!("未确认修复成功：{e}"), MB_ICONWARNING);
                }
            }
        }
        redraw(hwnd);
        return;
    }
    let mut changed = false;
    let mut done = false;
    let mut target = None;
    SCREEN.with_borrow_mut(|s| {
        let Some(rx) = s.receiver.as_ref() else {
            return;
        };
        loop {
            match rx.try_recv() {
                Ok(report) => {
                    s.report = report;
                    changed = true;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    if s.report.finished.is_none() {
                        s.report.interrupted();
                    }
                    s.receiver = None;
                    target = s.target.take();
                    done = true;
                    changed = true;
                    break;
                }
            }
        }
    });
    if done {
        unsafe {
            KillTimer(hwnd, TIMER);
        }
        SCREEN.with_borrow_mut(Screen::refresh);
    }
    if let Some((store, view, to)) = target {
        // The pending request is consumed once. A later plain refresh must never launch.
        if !SCREEN.with_borrow(Screen::accounts_ready) {
            SCREEN.with_borrow_mut(|s| s.notice = "复查未通过，未打开 Claude".into());
        } else if let Err(e) = background(hwnd, move || {
            crate::switching::run(store, view, to).map(Task::Switched)
        }) {
            SCREEN.with_borrow_mut(|s| s.notice = format!("无法启动切换任务：{e}"));
        } else {
            SCREEN.with_borrow_mut(|s| s.committing = true);
        }
    }
    if changed {
        redraw(hwnd);
    }
}

fn after_switch(hwnd: HWND, msg: String) {
    SCREEN.with_borrow_mut(Screen::refresh);
    if let Err(e) = refresh_checks(hwnd) {
        message(hwnd, &format!("{msg}\n自动复查未启动：{e}"), MB_ICONWARNING);
    }
    SCREEN.with_borrow_mut(|s| s.notice = msg);
}

fn client_menu(hwnd: HWND) -> io::Result<()> {
    let cfg = Config::load()?;
    let modes = [
        "auto",
        "clash-verge",
        "flclash",
        "sing-box",
        "clashx",
        "surge",
        "wireguard",
        "other",
    ];
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return Err(Error::last_os_error());
        }
        for (i, name) in modes.iter().enumerate() {
            let flags = if *name == cfg.mode {
                MF_CHECKED
            } else {
                MF_STRING
            };
            AppendMenuW(menu, flags, i + 1, wide(name).as_ptr());
        }
        let mut rect = RECT::default();
        GetWindowRect(GetDlgItem(hwnd, CLIENT as i32), &mut rect);
        let selected = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY,
            rect.left,
            rect.bottom,
            0,
            hwnd,
            null(),
        );
        DestroyMenu(menu);
        if let Some(name) = modes.get((selected - 1) as usize) {
            cfg.set_client(name)?;
            SCREEN.with_borrow_mut(|s| {
                s.reset_report();
                s.refresh();
                s.tool = CLIENT;
                s.output = format!("检测客户端：{}\n仅更新 Rust 版的检测目标。", s.proxy);
            });
        }
    }
    Ok(())
}
fn set_ip_input(hwnd: HWND, ip: Option<IpAddr>) {
    let value = ip.map_or_else(String::new, |v| v.to_string());
    unsafe {
        SetDlgItemTextW(hwnd, IP_EDIT as i32, wide(&value).as_ptr());
    }
    SCREEN.with_borrow_mut(|s| s.ip_seed = value);
}

fn ip_input(hwnd: HWND) -> String {
    let mut text = [0u16; 66];
    let n = unsafe { GetDlgItemTextW(hwnd, IP_EDIT as i32, text.as_mut_ptr(), text.len() as i32) };
    String::from_utf16_lossy(&text[..n as usize])
        .trim()
        .to_owned()
}

fn read_proxy(hwnd: HWND) -> io::Result<()> {
    background(hwnd, || Ok(Task::Suggest(audit::egress::suggest())))?;
    SCREEN.with_borrow_mut(|s| s.ip_hint = "正在读取 Clash Verge…".into());
    Ok(())
}

fn confirm_pin(hwnd: HWND, clear: bool) -> io::Result<bool> {
    let cfg = Config::load()?;
    let old = SCREEN.with_borrow(|s| s.binding);
    if old != cfg.bound {
        return Err(Error::other("绑定已被其他窗口修改，请重新进入检查设置"));
    }
    let next = if clear {
        None
    } else {
        Some(
            audit::egress::public_ip(&ip_input(hwnd))
                .ok_or_else(|| Error::other("请输入公网 IP，不含端口、域名或代理账号"))?,
        )
    };
    if next == old {
        SCREEN.with_borrow_mut(|s| s.ip_hint = "当前地址已绑定".into());
        return Ok(true);
    }
    let prompt = match next {
        Some(ip) => format!(
            "确认将 {ip} 设为唯一允许的出口 IP？\n\n节点地址可能与实际公网出口不同。助手会每 3 秒向 Cloudflare 核对出口，服务可见公网 IP。检测到不一致将立即强制结束 Claude，未保存的内容可能丢失。\n\n本次确认立即生效，不会更改代理。"
        ),
        None => "解除出口 IP 绑定并停止定时公网核对？\n代理及 TUN 断线守护仍会运行。".into(),
    };
    if message(hwnd, &prompt, MB_ICONWARNING | MB_YESNO | MB_DEFBUTTON2) != IDYES {
        return Ok(false);
    }
    let fresh = Config::load()?;
    if fresh.bound != old {
        return Err(Error::other("绑定已变化，请重新进入检查设置"));
    }
    fresh.save_bound(next)?;
    set_ip_input(hwnd, next);
    SCREEN.with_borrow_mut(|s| {
        s.binding = next;
        s.ip_hint = if clear {
            "已解除绑定"
        } else {
            "已保存 · 每 3 秒检查"
        }
        .into();
        s.reset_report();
        s.notice = s.ip_hint.clone();
    });
    Ok(true)
}

pub(super) fn action(hwnd: HWND, id: usize) -> io::Result<()> {
    let result_row = (RESULT..RESULT + NAMES.len()).contains(&id);
    let browsing = result_row || matches!(id, PREVIOUS | NEXT | BACK) || id >= FIRST;
    if SCREEN.with_borrow(|s| s.busy() && (!browsing || s.switching())) {
        return Ok(());
    }
    let page = SCREEN.with_borrow(|s| s.page);
    match id {
        BACK if page == Page::Home => SCREEN.with_borrow_mut(|s| s.selected = None),
        PREVIOUS | NEXT if page == Page::Home => SCREEN.with_borrow_mut(|s| {
            let range = SIZE.get().results(s.result_anchor);
            if id == NEXT && range.end < NAMES.len() {
                s.result_anchor = range.end;
            } else if id == PREVIOUS {
                s.result_anchor = range.start.saturating_sub(1);
            }
        }),
        _ if result_row && page == Page::Home => {
            SCREEN.with_borrow_mut(|s| s.select_result(id - RESULT));
        }
        HOME | CANCEL => SCREEN.with_borrow_mut(|s| s.page = Page::Home),
        TOOLS => SCREEN.with_borrow_mut(|s| s.page = Page::Tools),
        SETTINGS if page != Page::Settings => {
            let cfg = Config::load()?;
            SCREEN.with_borrow_mut(|s| {
                s.selection = cfg.selection();
                s.binding = cfg.bound;
                s.ip_hint.clear();
                s.page = Page::Settings;
            });
            set_ip_input(hwnd, cfg.bound);
            if cfg.bound.is_none() {
                read_proxy(hwnd)?;
            }
        }
        IP_READ if page == Page::Settings => read_proxy(hwnd)?,
        IP_BIND | IP_CLEAR if page == Page::Settings => {
            confirm_pin(hwnd, id == IP_CLEAR)?;
        }
        CLIENT if page == Page::Tools => client_menu(hwnd)?,
        WATCH if page == Page::Tools => SCREEN.with_borrow_mut(|s| {
            s.tool = WATCH;
            s.output = details(&s.guard);
        }),
        BACKUP | RESTORE if page == Page::Tools => {
            let prompt = if id == BACKUP {
                "加密保存当前检测设置？将覆盖上次设置快照，不包含账号资料。"
            } else {
                "从当前 Windows 用户的加密快照还原？将替换检测开关、降级和日志设置。"
            };
            if message(hwnd, prompt, MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2) == IDYES {
                let mut cfg = Config::load()?;
                let msg = if id == BACKUP {
                    maintenance::backup(&cfg)?
                } else {
                    maintenance::restore(&mut cfg)?
                };
                SCREEN.with_borrow_mut(|s| {
                    s.tool = id;
                    s.output = msg;
                    if id == RESTORE {
                        s.reset_report();
                    }
                });
            }
        }
        UPDATE | REGION | PROXY if page == Page::Tools => {
            let prompt = match id {
                UPDATE => "是否联网查询 GitHub 上游原版的最新版本？不下载或执行安装程序。",
                REGION => {
                    "是否访问 ipinfo、ipapi、ifconfig 或 Cloudflare 识别出口地区？这些服务会看到出口 IP。保存前仍会询问。"
                }
                _ => "是否读取本机代理配置并查询回环控制器的当前模式和规则？",
            };
            if message(hwnd, prompt, MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2) == IDYES {
                background(hwnd, move || match id {
                    UPDATE => maintenance::update().map(Task::Info),
                    REGION => maintenance::locate().map(Task::Region),
                    _ => maintenance::proxy().map(Task::Info),
                })?;
                SCREEN.with_borrow_mut(|s| {
                    s.tool = id;
                    s.output = "正在查询…".into();
                });
            }
        }
        EXPORT | CLI | DEVICE if page == Page::Tools => {
            let output = match id {
                CLI => audit::tools::cli(),
                DEVICE => audit::tools::device(),
                _ => {
                    let cfg = Config::load()?;
                    SCREEN.with_borrow(|s| audit::tools::export(&cfg, &s.report))?
                }
            };
            SCREEN.with_borrow_mut(|s| {
                s.tool = id;
                s.output = output;
            });
        }
        CHECK | HISTORY => {
            let output = if id == HISTORY {
                legacy_status()?
            } else {
                crate::diagnostics::report()
            };
            SCREEN.with_borrow_mut(|s| {
                s.page = Page::Tools;
                s.tool = id;
                s.output = output;
            });
        }
        REFRESH if page == Page::Home => refresh_checks(hwnd)?,
        REFRESH => {
            SCREEN.with_borrow_mut(|s| {
                s.refresh();
                s.notice = "本机资料状态已刷新".into();
            });
            let tool = SCREEN.with_borrow(|s| s.tool);
            if page == Page::Tools && matches!(tool, CHECK | HISTORY | CLI | DEVICE) {
                return action(hwnd, tool);
            }
        }
        START if page == Page::Home => {
            let notice = Config::load()?.notice();
            if message(hwnd, &notice, MB_ICONQUESTION | MB_YESNO | MB_DEFBUTTON2) == IDYES {
                refresh_checks(hwnd)?;
            }
        }
        FIX if page == Page::Home => repair(hwnd, None)?,
        SAVE if page == Page::Settings => {
            let edited = ip_input(hwnd);
            if SCREEN.with_borrow(|s| s.ip_seed != edited) && !confirm_pin(hwnd, false)? {
                return Ok(());
            }
            let cfg = Config::load()?;
            SCREEN.with_borrow(|s| cfg.save_selection(&s.selection))?;
            SCREEN.with_borrow_mut(|s| {
                s.page = Page::Home;
                s.reset_report();
                s.notice = "检查设置已保存".into();
            });
        }
        DEFAULTS if page == Page::Settings => SCREEN.with_borrow_mut(|s| {
            s.selection = Selection {
                logging: Some(false),
                ..Default::default()
            }
        }),
        LOGGING if page == Page::Settings => {
            SCREEN.with_borrow_mut(|s| s.selection.logging = Some(!s.enabled(id)))
        }
        DOWNGRADE if page == Page::Settings => SCREEN.with_borrow_mut(|s| {
            s.selection.allow_optional_failures = !s.selection.allow_optional_failures
        }),
        n if (FIRST..FIRST + NAMES.len()).contains(&n) => {
            let i = n - FIRST;
            if page == Page::Settings && OPTIONAL.contains(&i) {
                SCREEN.with_borrow_mut(|s| {
                    if s.enabled(id) {
                        s.selection.disabled.push(NAMES[i].into());
                    } else {
                        s.selection.disabled.retain(|name| name != NAMES[i]);
                    }
                });
            } else if page == Page::Home {
                SCREEN.with_borrow_mut(|s| s.select_result(i));
            }
        }
        n if n == RECOVER || (SLOT..SLOT + 4).contains(&n) => {
            let Some((store, view)) = SCREEN.with_borrow(|s| s.state.clone()) else {
                return Ok(());
            };
            if let Some(slot) = Slot::all()
                .into_iter()
                .find(|slot| SLOT + *slot as usize == id)
                && page == Page::Home
                && SCREEN.with_borrow(Screen::accounts_ready)
            {
                begin_audit(hwnd, Some((store, view, slot)))?;
            } else if n == RECOVER && view.recovery {
                let result = confirm_recover(hwnd, store, view);
                SCREEN.with_borrow_mut(|s| {
                    s.refresh();
                    s.reset_report();
                });
                result?;
            }
        }
        _ => {}
    }
    Ok(())
}
