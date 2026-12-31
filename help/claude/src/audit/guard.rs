use super::{Config, egress, guard_task, local};
use crate::{desktop, diagnostics};
use std::{
    io::{self, Error},
    net::IpAddr,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    time::{Duration, Instant, SystemTime},
};
use windows_sys::Win32::{
    Foundation::*, Security::*, System::Threading::*, UI::WindowsAndMessaging::*,
};

const PERIOD: Duration = Duration::from_secs(3);
pub const BACKGROUND_ARG: &str = "--network-guard";

struct GuardLock(OwnedHandle);
struct Lease<'a>(&'a OwnedHandle);
impl GuardLock {
    fn for_ip() -> io::Result<Self> {
        Self::named(&format!(
            r"Local\ClaudeHelp.Egress.{}",
            guard_task::current_sid()?
        ))
    }
    fn for_user() -> io::Result<Self> {
        Self::named(&format!(
            r"Local\ClaudeHelp.NetworkGuard.{}",
            guard_task::current_sid()?
        ))
    }
    fn named(name: &str) -> io::Result<Self> {
        let name = desktop::wide(name);
        let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
        if handle.is_null() {
            Err(Error::last_os_error())
        } else {
            Ok(Self(unsafe { OwnedHandle::from_raw_handle(handle) }))
        }
    }

    fn acquire(&self, wait_ms: u32) -> io::Result<Option<Lease<'_>>> {
        match unsafe { WaitForSingleObject(self.0.as_raw_handle(), wait_ms) } {
            WAIT_OBJECT_0 | WAIT_ABANDONED => Ok(Some(Lease(&self.0))),
            WAIT_TIMEOUT => Ok(None),
            _ => Err(Error::last_os_error()),
        }
    }
}
impl Drop for Lease<'_> {
    fn drop(&mut self) {
        unsafe {
            ReleaseMutex(self.0.as_raw_handle());
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Link {
    #[default]
    Starting,
    Online,
    IpMismatch,
    Unverified,
    NoCore,
    NoTun,
    Unknown,
    Stopped,
}
impl Link {
    pub fn label(self) -> &'static str {
        match self {
            Self::Starting => "正在检查",
            Self::Online => "网络正常",
            Self::IpMismatch => "出口 IP 不匹配",
            Self::Unverified => "出口 IP 未确认",
            Self::NoCore => "代理内核离线",
            Self::NoTun => "TUN 离线",
            Self::Unknown => "状态读取失败",
            Self::Stopped => "守护异常停止",
        }
    }
    fn disconnected(self) -> bool {
        matches!(self, Self::NoCore | Self::NoTun | Self::IpMismatch)
    }
}
fn classify(mode: &str, tun: Option<bool>, core: Option<bool>) -> Link {
    match (tun, core) {
        (Some(false), _) => Link::NoTun,
        (Some(true), _) if matches!(mode, "auto" | "other") => Link::Online,
        (_, Some(false)) if !matches!(mode, "auto" | "other") => Link::NoCore,
        (Some(true), Some(true)) => Link::Online,
        _ => Link::Unknown,
    }
}
fn check(cfg: &Config) -> Link {
    let tun = diagnostics::interfaces().map(|v| v.tun);
    let core = if matches!(cfg.mode.as_str(), "auto" | "other") {
        None
    } else {
        local::core_state(&cfg.mode).ok()
    };
    classify(&cfg.mode, tun, core)
}

fn dedicated(name: &str) -> bool {
    matches!(
        name,
        "claude.exe"
            | "claude desktop.exe"
            | "claude-desktop.exe"
            | "claude-code.exe"
            | "claude code.exe"
    )
}
fn helper(name: &str) -> bool {
    matches!(
        name,
        "claude-helper.exe"
            | "claude_helper.exe"
            | "claude helper.exe"
            | "claude-code-helper.exe"
            | "claude-native-host.exe"
            | "claude-cowork.exe"
            | "cowork.exe"
            | "chrome_crashpad_handler.exe"
            | "crashpad_handler.exe"
            | "node.exe"
            | "bun.exe"
    )
}
fn matches_app(name: &str, path: &str) -> bool {
    let Some((dir, file)) = path.rsplit_once('\\') else {
        return false;
    };
    if file != name {
        return false;
    }
    if dedicated(name) {
        return true;
    }
    helper(name)
        && (dir
            .split('\\')
            .any(|s| s.starts_with("claude_") && s.ends_with("_pzs8sxrjxfjjc"))
            || [
                r"\appdata\local\programs\claude\",
                r"\appdata\local\anthropicclaude\",
                r"\appdata\local\claude\",
                r"\program files\claude\",
                r"\appdata\roaming\claude\claude-code\",
            ]
            .iter()
            .any(|prefix| format!("{dir}\\").contains(prefix)))
}

fn login(handle: HANDLE) -> io::Result<(i32, u32)> {
    unsafe {
        let mut token = std::ptr::null_mut();
        if OpenProcessToken(handle, TOKEN_QUERY, &mut token) == 0 {
            return Err(Error::last_os_error());
        }
        let token = OwnedHandle::from_raw_handle(token);
        let mut info = TOKEN_STATISTICS::default();
        let mut bytes = 0;
        if GetTokenInformation(
            token.as_raw_handle(),
            TokenStatistics,
            (&mut info as *mut TOKEN_STATISTICS).cast(),
            size_of::<TOKEN_STATISTICS>() as u32,
            &mut bytes,
        ) == 0
        {
            return Err(Error::last_os_error());
        }
        Ok((
            info.AuthenticationId.HighPart,
            info.AuthenticationId.LowPart,
        ))
    }
}

// Keep the same handle through image, logon and termination checks to avoid PID reuse.
fn candidate(
    pid: u32,
    own: (i32, u32),
    filter: impl FnOnce(&str) -> bool,
) -> io::Result<Option<OwnedHandle>> {
    unsafe {
        let handle = OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE | PROCESS_SYNCHRONIZE,
            0,
            pid,
        );
        if handle.is_null() {
            let e = Error::last_os_error();
            if e.raw_os_error() == Some(ERROR_INVALID_PARAMETER as i32) {
                return Ok(None);
            }
            return Err(e);
        }
        let process = OwnedHandle::from_raw_handle(handle);
        let mut buf = vec![0u16; 32768];
        let mut len = buf.len() as u32;
        if QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len) == 0 {
            return Err(Error::last_os_error());
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]).to_ascii_lowercase();
        if filter(&path) && login(handle)? == own {
            return Ok(Some(process));
        }
        Ok(None)
    }
}

#[derive(Default, Debug, Clone)]
pub struct Stats {
    pub link: Link,
    pub bound: Option<IpAddr>,
    pub observed: Option<IpAddr>,
    pub ip_delegated: bool,
    pub checked: Option<SystemTime>,
    pub ended: usize,
    pub failed: usize,
    pub last_event: Option<SystemTime>,
    pub delegated: bool,
}
pub(crate) fn matching_processes(
    name_matches: impl Fn(&str) -> bool,
    image_matches: impl Fn(&str, &str) -> bool,
    required: impl Fn(&str) -> bool,
) -> io::Result<(Vec<OwnedHandle>, usize)> {
    let own = login(unsafe { GetCurrentProcess() })?;
    let mut targets = Vec::new();
    let mut failed = 0;
    desktop::scan_processes(|pid, name| {
        if pid != std::process::id() && name_matches(name) {
            match candidate(pid, own, |image| image_matches(name, image)) {
                Ok(Some(p)) => targets.push(p),
                Err(_) if required(name) => failed += 1,
                _ => {}
            }
        }
        false
    })?;
    Ok((targets, failed))
}
fn enforce() -> io::Result<(usize, usize)> {
    let (targets, mut failed) =
        matching_processes(|n| dedicated(n) || helper(n), matches_app, dedicated)?;
    let mut ended = 0;
    for p in targets {
        let h = p.as_raw_handle();
        unsafe {
            if WaitForSingleObject(h, 0) != WAIT_TIMEOUT {
                continue;
            }
            if TerminateProcess(h, 1) != 0 {
                if WaitForSingleObject(h, 250) == WAIT_OBJECT_0 {
                    ended += 1
                } else {
                    failed += 1
                }
            } else if WaitForSingleObject(h, 0) != WAIT_OBJECT_0 {
                failed += 1
            }
        }
    }
    Ok((ended, failed))
}

fn alive(process: &OwnedHandle) -> bool {
    unsafe { WaitForSingleObject(process.as_raw_handle(), 0) == WAIT_TIMEOUT }
}

pub(crate) fn quit_processes(targets: &[OwnedHandle], graceful: Duration) -> io::Result<()> {
    unsafe extern "system" fn close_window(hwnd: HWND, arg: LPARAM) -> windows_sys::core::BOOL {
        let targets = unsafe { &*(arg as *const Vec<u32>) };
        let mut pid = 0;
        unsafe {
            GetWindowThreadProcessId(hwnd, &mut pid);
            if targets.contains(&pid) {
                PostMessageW(hwnd, WM_CLOSE, 0, 0);
            }
        }
        1
    }
    let pids: Vec<_> = targets
        .iter()
        .filter(|p| alive(p))
        .map(|p| unsafe { GetProcessId(p.as_raw_handle()) })
        .filter(|&id| id != 0)
        .collect();
    unsafe {
        EnumWindows(Some(close_window), (&pids as *const Vec<u32>) as LPARAM);
    }
    let wait = |timeout| {
        let end = std::time::Instant::now() + timeout;
        while targets.iter().any(alive) && std::time::Instant::now() < end {
            std::thread::sleep(Duration::from_millis(150));
        }
    };
    wait(graceful);
    for target in targets.iter().filter(|p| alive(p)) {
        if unsafe { TerminateProcess(target.as_raw_handle(), 1) } == 0 && alive(target) {
            return Err(Error::last_os_error());
        }
    }
    wait(Duration::from_secs(15));
    if targets.iter().any(alive) {
        return Err(Error::other("程序未能退出，已停止后续操作"));
    }
    Ok(())
}

pub(crate) fn close_for_switch() -> io::Result<()> {
    let (targets, _) = matching_processes(|n| dedicated(n) || helper(n), matches_app, dedicated)?;
    quit_processes(&targets, Duration::from_secs(10))?;
    desktop::ensure_closed()
}

pub(crate) fn path_ready() -> bool {
    Stats::default().sample(true) == Link::Online
}

fn compare_ip(expected: IpAddr, actual: Option<IpAddr>, still_bound: Option<IpAddr>) -> Link {
    if still_bound != Some(expected) {
        return Link::Unverified;
    }
    match actual {
        None => Link::Unverified,
        Some(ip) if ip.to_canonical() == expected.to_canonical() => Link::Online,
        Some(_) => Link::IpMismatch,
    }
}
impl Stats {
    fn sample(&mut self, probe: bool) -> Link {
        self.bound = None;
        self.observed = None;
        let Ok(cfg) = Config::load() else {
            return Link::Unknown;
        };
        self.bound = cfg.bound;
        let state = check(&cfg);
        let Some(expected) = cfg.bound else {
            return state;
        };
        if state != Link::Online || !probe {
            return state;
        }
        self.observed = egress::probe();
        // A user may have changed the binding while the HTTPS request was in flight.
        compare_ip(
            expected,
            self.observed,
            Config::load().ok().and_then(|c| c.bound),
        )
    }

    fn tick(&mut self, link: Link, act: impl FnOnce() -> io::Result<(usize, usize)>) {
        self.link = link;
        self.checked = Some(SystemTime::now());
        self.failed = 0;
        if link.disconnected() {
            match act() {
                Ok((ended, failed)) => {
                    self.ended += ended;
                    self.failed = failed;
                    if ended > 0 {
                        self.last_event = self.checked;
                    }
                }
                Err(_) => self.failed = 1,
            }
        }
    }
}
pub struct Worker {
    _stop: Sender<()>,
    pub reports: Receiver<Stats>,
}
impl Worker {
    pub fn start() -> io::Result<Self> {
        let gate = GuardLock::for_user()?;
        let ip_gate = GuardLock::for_ip()?;
        let (stop, rx) = mpsc::channel();
        let (tx, reports) = mpsc::channel();
        std::thread::Builder::new()
            .name("claude-network-guard".into())
            .spawn(move || {
                let mut stats = Stats::default();
                // Keep the foreground lease to display live measurements without double polling.
                let mut ip_lease = None;
                loop {
                    let started = Instant::now();
                    if ip_lease.is_none() {
                        match ip_gate.acquire(0) {
                            Ok(lease) => ip_lease = lease,
                            Err(_) => break,
                        }
                    }
                    stats.ip_delegated = ip_lease.is_none();
                    let state = stats.sample(ip_lease.is_some());
                    if !matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)) {
                        break;
                    }
                    match gate.acquire(0) {
                        Ok(Some(_lease)) => {
                            stats.delegated = false;
                            stats.tick(state, enforce);
                        }
                        Ok(None) => {
                            stats.delegated = true;
                            if state == Link::IpMismatch {
                                stats.tick(state, enforce);
                            } else {
                                stats.tick(state, || Ok((0, 0)));
                            }
                        }
                        Err(_) => {
                            stats.delegated = false;
                            stats.tick(Link::Stopped, || Ok((0, 0)));
                        }
                    }
                    if tx.send(stats.clone()).is_err()
                        || rx.recv_timeout(PERIOD.saturating_sub(started.elapsed()))
                            != Err(RecvTimeoutError::Timeout)
                    {
                        break;
                    }
                }
            })?;
        Ok(Self {
            _stop: stop,
            reports,
        })
    }
}

pub fn run_background() -> io::Result<()> {
    let gate = GuardLock::for_user()?;
    let ip_gate = GuardLock::for_ip()?;
    let Some(_lease) = gate.acquire(15_000)? else {
        return Ok(());
    };
    let mut stats = Stats::default();
    loop {
        let started = Instant::now();
        {
            let lease = ip_gate.acquire(0)?;
            let sample = lease.is_some() && desktop::process_exists(dedicated).unwrap_or(true);
            let state = stats.sample(sample);
            stats.tick(state, enforce);
        }
        std::thread::sleep(PERIOD.saturating_sub(started.elapsed()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_confirmed_drift_triggers_an_ip_shutdown() {
        let pin: IpAddr = "8.8.8.8".parse().unwrap();
        let other: IpAddr = "1.1.1.1".parse().unwrap();
        let mut stats = Stats::default();
        for (actual, active, expected) in [
            (Some(pin), Some(pin), Link::Online),
            (None, Some(pin), Link::Unverified),
            (Some(other), Some(other), Link::Unverified),
            (Some(other), None, Link::Unverified),
        ] {
            let state = compare_ip(pin, actual, active);
            assert_eq!(state, expected);
            stats.tick(state, || panic!("not a verified mismatch"));
        }
        for _ in 0..2 {
            stats.tick(compare_ip(pin, Some(other), Some(pin)), || Ok((2, 0)));
        }
        assert_eq!(stats.link, Link::IpMismatch);
        assert_eq!(stats.ended, 4);
        assert_eq!(PERIOD, Duration::from_secs(3));
    }
    #[test]
    fn original_auto_uses_tun_only() {
        for mode in ["auto", "other"] {
            assert_eq!(classify(mode, Some(true), None), Link::Online);
            assert_eq!(classify(mode, Some(false), None), Link::NoTun);
        }
        assert_eq!(classify("flclash", Some(true), Some(false)), Link::NoCore);
        assert_eq!(classify("flclash", Some(true), None), Link::Unknown);
        assert_eq!(classify("clash-verge", None, Some(true)), Link::Unknown);
    }
    #[test]
    fn offline_from_start_and_later_restarts() {
        let mut stats = Stats::default();
        stats.tick(Link::NoTun, || Ok((3, 0)));
        stats.tick(Link::NoTun, || Ok((1, 1)));
        assert_eq!((stats.ended, stats.failed), (4, 1));
        stats.tick(Link::Online, || panic!("must not terminate"));
        stats.tick(Link::Unknown, || panic!("must not terminate"));
        stats.tick(Link::NoCore, || Ok((2, 0)));
        assert_eq!(stats.ended, 6);
    }
    #[test]
    fn excludes_unrelated_processes() {
        for file in [
            "claude-help.exe",
            "claude-switcher.exe",
            "claudebodyguard.exe",
            "powershell.exe",
            "chrome.exe",
            "node.exe",
            "code.exe",
            "claude-notes.exe",
        ] {
            assert!(!matches_app(file, &format!(r"c:\tools\{file}")));
        }
        assert!(matches_app(
            "claude.exe",
            r"c:\program files\windowsapps\claude_1.0_x64__pzs8sxrjxfjjc\app\claude.exe"
        ));
        assert!(matches_app("claude-code.exe", r"c:\tools\claude-code.exe"));
        assert!(matches_app(
            "node.exe",
            r"c:\users\me\appdata\local\programs\claude\resources\node.exe"
        ));
        assert!(!matches_app("claude.exe", r"c:\tools\claude-help.exe"));
    }

    #[test]
    fn another_thread_cannot_enforce_until_the_owner_releases() {
        let name = format!(r"Local\ClaudeHelp.NetworkGuard.Test.{}", std::process::id());
        let gate = GuardLock::named(&name).unwrap();
        let lease = gate.acquire(1000).unwrap().unwrap();
        std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    assert!(
                        GuardLock::named(&name)
                            .unwrap()
                            .acquire(0)
                            .unwrap()
                            .is_none()
                    );
                })
                .join()
                .unwrap();
            drop(lease);
            scope
                .spawn(|| {
                    assert!(
                        GuardLock::named(&name)
                            .unwrap()
                            .acquire(1000)
                            .unwrap()
                            .is_some()
                    );
                })
                .join()
                .unwrap();
        });
    }
}
