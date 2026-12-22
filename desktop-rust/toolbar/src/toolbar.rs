use crate::{
    actions::{self, work_area},
    app::{wide, App},
    art::{self, Sprite},
    guard,
};
use std::{
    cell::RefCell,
    collections::VecDeque,
    fs,
    mem::size_of,
    ptr::{null, null_mut},
    thread,
    time::{Duration, Instant},
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        System::{LibraryLoader::GetModuleHandleW, SystemInformation::GetTickCount},
        UI::{Controls::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
};

const CLASS: *const u16 = w!("DesktopToolsRust.Bar");
const REVEAL: u32 = WM_APP + 1;
const TRAY: u32 = WM_APP + 2;
const RECOVER: usize = 1;
const PROGRESS: usize = 2;
const WIDTH: i32 = 248;
const HEIGHT: i32 = 68;
const STYLE: u32 = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE;

fn hit(p: POINT) -> Option<usize> {
    ((0..WIDTH).contains(&p.x) && (0..HEIGHT).contains(&p.y))
        .then(|| ((p.x - 4) / 60).clamp(0, 3) as usize)
}

fn accept_press(busy: bool, ended: Option<u32>, time: u32) -> bool {
    !busy && ended.is_none_or(|end| time.wrapping_sub(end) as i32 >= 0)
}

fn clamp(p: POINT, r: RECT) -> POINT {
    POINT {
        x: p.x.min(r.right - WIDTH).max(r.left),
        y: p.y.min(r.bottom - HEIGHT).max(r.top),
    }
}

fn settings(app: &App) -> serde_json::Value {
    let text = fs::read(app.data.join("toolbar.json")).unwrap_or_default();
    serde_json::from_slice(&text).unwrap_or_default()
}

fn initial(settings: &serde_json::Value) -> POINT {
    let number = |key: &str| i32::try_from(settings[key].as_i64()?).ok();
    if let (Some(x), Some(y)) = (number("X"), number("Y")) {
        let saved = POINT { x, y };
        let p = clamp(saved, work_area(saved));
        if saved.x.abs_diff(p.x) < WIDTH as u32 && saved.y.abs_diff(p.y) < HEIGHT as u32 {
            return p;
        }
    }
    let r = work_area(POINT::default());
    clamp(
        POINT {
            x: r.right - WIDTH - 12,
            y: r.bottom - HEIGHT - 12,
        },
        r,
    )
}

fn anchor(pos: POINT, index: usize) -> POINT {
    POINT {
        x: pos.x + 8 + 60 * index as i32,
        y: pos.y + 8,
    }
}

fn cursor() -> POINT {
    let mut p = POINT::default();
    unsafe {
        GetCursorPos(&mut p);
    }
    p
}

fn local(param: LPARAM) -> POINT {
    POINT {
        x: param as i16 as i32,
        y: (param >> 16) as i16 as i32,
    }
}

pub fn reveal() -> bool {
    unsafe {
        let win = FindWindowW(CLASS, null());
        !win.is_null() && PostMessageW(win, REVEAL, 0, 0) != 0
    }
}

/// Asks the bar of another process to close; false when that process has none.
pub fn close(pid: u32) -> bool {
    let mut win = null_mut();
    loop {
        unsafe {
            win = FindWindowExW(null_mut(), win, CLASS, null());
            if win.is_null() {
                return false;
            }
            let mut owner = 0;
            GetWindowThreadProcessId(win, &mut owner);
            if owner == pid {
                return PostMessageW(win, WM_CLOSE, 0, 0) != 0;
            }
        }
    }
}

struct Event {
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    time: u32,
}
thread_local! {
    static QUEUE:RefCell<VecDeque<Event>>=const{RefCell::new(VecDeque::new())};
}

// Dispatch outside WndProc: menu tracking, capture changes and dialogs all
// dispatch nested messages. No mutable window state is lent to those callbacks.
unsafe extern "system" fn procedure(win: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => MA_NOACTIVATE as isize,
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        WM_CLOSE
        | WM_TIMER
        | WM_LBUTTONDOWN
        | WM_LBUTTONUP
        | WM_CAPTURECHANGED
        | WM_RBUTTONUP
        | WM_MOUSEMOVE
        | WM_MOUSELEAVE
        | WM_DISPLAYCHANGE
        | TRAY
        | REVEAL
        | 0xc000..=0xffff => {
            let time = GetMessageTime() as u32;
            QUEUE.with_borrow_mut(|q| q.push_back(Event { msg, w, l, time }));
            0
        }
        _ => DefWindowProcW(win, msg, w, l),
    }
}

unsafe fn tooltip(win: HWND, labels: &mut [Vec<u16>]) -> HWND {
    InitCommonControls();
    let tips = CreateWindowExW(
        WS_EX_TOPMOST,
        TOOLTIPS_CLASSW,
        null(),
        WS_POPUP | TTS_ALWAYSTIP | TTS_NOPREFIX,
        0,
        0,
        0,
        0,
        win,
        null_mut(),
        GetModuleHandleW(null()),
        null(),
    );
    let borders = [0, 64, 124, 184, WIDTH];
    for (i, label) in labels.iter_mut().enumerate() {
        let tool = TTTOOLINFOW {
            // TOOLINFO_V2_SIZE is accepted by both comctl32 v5 and v6.
            // The v6-only lpReserved field makes v5 reject every tooltip.
            cbSize: std::mem::offset_of!(TTTOOLINFOW, lpReserved) as u32,
            uFlags: TTF_SUBCLASS,
            hwnd: win,
            uId: i + 1,
            rect: RECT {
                left: borders[i],
                top: 0,
                right: borders[i + 1],
                bottom: HEIGHT,
            },
            lpszText: label.as_mut_ptr(),
            ..Default::default()
        };
        SendMessageW(
            tips,
            TTM_ADDTOOLW,
            0,
            (&tool as *const TTTOOLINFOW) as LPARAM,
        );
    }
    tips
}

struct Tray(NOTIFYICONDATAW);
impl Tray {
    unsafe fn new(win: HWND, app: &App) -> Self {
        let path = wide(&app.assets.join("icons/desktop-tools.ico").to_string_lossy());
        let mut icon = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: win,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: TRAY,
            hIcon: LoadImageW(
                null_mut(),
                path.as_ptr(),
                IMAGE_ICON,
                16,
                16,
                LR_LOADFROMFILE,
            ),
            ..Default::default()
        };
        let title = wide("桌面小工具");
        icon.szTip[..title.len()].copy_from_slice(&title);
        Shell_NotifyIconW(NIM_ADD, &icon);
        Tray(icon)
    }
}
impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &self.0);
            DestroyIcon(self.0.hIcon);
        }
    }
}

unsafe fn popup(win: HWND, app: &App, idle_exit: bool) -> i32 {
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return 0;
    }
    for (id, label) in [(1, "退出 T 笔记"), (2, "退出开发工具")] {
        let flags = if actions::window(app, id == 1).is_null() {
            MF_GRAYED
        } else {
            MF_STRING
        };
        AppendMenuW(menu, flags, id, wide(label).as_ptr());
    }
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    let flags = if idle_exit { MF_CHECKED } else { MF_STRING };
    AppendMenuW(menu, flags, 4, w!("收起 30 分钟后自动退出"));
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    AppendMenuW(menu, MF_STRING, 3, w!("退出悬浮按钮"));
    let p = cursor();
    SetForegroundWindow(win);
    let action = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_RIGHTBUTTON,
        p.x,
        p.y,
        0,
        win,
        null(),
    );
    DestroyMenu(menu);
    PostMessageW(win, WM_NULL, 0, 0);
    if action == 1 || action == 2 {
        actions::quit(app, action == 1);
    }
    action
}

struct Drag {
    button: usize,
    start: POINT,
    offset: POINT,
    moved: bool,
}
struct Job {
    button: usize,
    work: thread::JoinHandle<Result<String, String>>,
    start: Instant,
}
struct Bar {
    app: App,
    win: HWND,
    card: HWND,
    images: Vec<Sprite>,
    pos: POINT,
    hover: Option<usize>,
    drag: Option<Drag>,
    job: Option<Job>,
    ended: Option<u32>,
    error: Option<(usize, Instant)>,
    // Close T Notes and the dev tools once they have been minimized for a while: they are far
    // larger than this bar. Off until it is chosen in the menu.
    idle_exit: bool,
    minimized: [Option<Instant>; 2],
}

const IDLE: Duration = Duration::from_secs(30 * 60);

// Whether a window has been minimized long enough. The wait starts over after each answer of yes.
fn idle(since: &mut Option<Instant>, minimized: bool, now: Instant) -> bool {
    if !minimized {
        *since = None;
        return false;
    }
    let start = *since.get_or_insert(now);
    let due = now.duration_since(start) >= IDLE;
    if due {
        *since = Some(now);
    }
    due
}

impl Bar {
    fn save(&self) {
        let settings = serde_json::json!({
            "X": self.pos.x, "Y": self.pos.y, "IdleExit": self.idle_exit
        });
        let _ = fs::create_dir_all(&self.app.data);
        let _ = fs::write(self.app.data.join("toolbar.json"), settings.to_string());
    }

    fn paint(&self) -> bool {
        let i = match &self.drag {
            Some(d) if !d.moved => 5 + d.button,
            _ => self.hover.map_or(0, |n| n + 1),
        };
        self.images[i].paint(self.win, self.pos, None)
    }

    fn restore(&mut self) {
        self.pos = clamp(self.pos, work_area(self.pos));
        self.paint();
        unsafe {
            SetWindowPos(
                self.win,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOMOVE | SWP_SHOWWINDOW,
            );
        }
    }

    fn card_frame(&self, index: usize, frame: Option<usize>) -> bool {
        let image = self.images[if frame.is_some() { index + 9 } else { 13 }];
        let button = anchor(self.pos, index);
        let area = work_area(button);
        let x = (button.x + 26 - image.width / 2)
            .min(area.right - image.width)
            .max(area.left);
        let y = if button.y - 56 >= area.top {
            button.y - 56
        } else {
            button.y + 48
        };
        image.paint(
            self.card,
            POINT { x, y },
            frame.map(|n| self.images[14 + n % 45]),
        )
    }

    fn click(&mut self, index: usize) {
        if !actions::confirm(self.win, index) {
            self.ended = Some(unsafe { GetTickCount() });
            return;
        }
        let app = self.app.clone();
        let point = anchor(self.pos, index);
        self.error = None;
        self.job = Some(Job {
            button: index,
            start: Instant::now(),
            work: thread::spawn(move || actions::run(&app, index, point)),
        });
        self.card_frame(index, Some(0));
        unsafe {
            ShowWindow(self.card, SW_SHOWNOACTIVATE);
            SetTimer(self.win, PROGRESS, 40, None);
        }
    }

    fn tick(&mut self) {
        if let Some((_, at)) = self.error {
            if at.elapsed().as_millis() >= 2200 {
                self.error = None;
                unsafe {
                    KillTimer(self.win, PROGRESS);
                    ShowWindow(self.card, SW_HIDE);
                }
            }
            return;
        }
        let Some(job) = self.job.as_ref() else {
            return;
        };
        if !job.work.is_finished() {
            self.card_frame(
                job.button,
                Some((job.start.elapsed().as_millis() / 40) as usize),
            );
            return;
        }
        let Some(job) = self.job.take() else {
            return;
        };
        let result = job
            .work
            .join()
            .unwrap_or_else(|_| Err("未能完成操作。".into()));
        let index = job.button;
        if index == 2 {
            guard::target(actions::window(&self.app, true));
        }
        let failed = result.is_err();
        let text = result.unwrap_or_else(|e| e);
        if failed && text == "未能打开窗口，请重试。" {
            self.card_frame(index, None);
            self.error = Some((index, Instant::now()));
        } else {
            unsafe {
                KillTimer(self.win, PROGRESS);
                ShowWindow(self.card, SW_HIDE);
                if !text.is_empty() {
                    let style = if failed {
                        MB_ICONWARNING
                    } else {
                        MB_ICONINFORMATION
                    };
                    MessageBoxW(
                        self.win,
                        wide(&text).as_ptr(),
                        wide(actions::TITLES[index]).as_ptr(),
                        style,
                    );
                }
            }
        }
        self.ended = Some(unsafe { GetTickCount() });
    }

    fn event(&mut self, event: Event) -> bool {
        let Event { msg, w, l, time } = event;
        let p = local(l);
        let busy = self.job.is_some();
        unsafe {
            match msg {
                WM_CLOSE => return false,
                WM_TIMER if w == RECOVER => {
                    if IsWindowVisible(self.win) == 0
                        || GetWindowLongW(self.win, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST == 0
                    {
                        self.restore();
                    }
                    let notes = actions::window(&self.app, true);
                    guard::target(notes);
                    if self.idle_exit {
                        let tools = actions::window(&self.app, false);
                        for (i, window) in [notes, tools].into_iter().enumerate() {
                            let minimized = !window.is_null() && IsIconic(window) != 0;
                            if idle(&mut self.minimized[i], minimized, Instant::now()) {
                                actions::retire(window, i == 0);
                            }
                        }
                    }
                }
                WM_TIMER if w == PROGRESS => self.tick(),
                WM_DISPLAYCHANGE | REVEAL => self.restore(),
                TRAY if l as u32 == WM_LBUTTONUP => self.restore(),
                TRAY | WM_RBUTTONUP
                    if !busy && (msg == WM_RBUTTONUP || l as u32 == WM_RBUTTONUP) =>
                {
                    match popup(self.win, &self.app, self.idle_exit) {
                        3 => return false,
                        4 => {
                            self.idle_exit = !self.idle_exit;
                            self.minimized = [None; 2];
                            self.save();
                        }
                        _ => {}
                    }
                }
                WM_LBUTTONDOWN if accept_press(busy, self.ended, time) => {
                    if let Some(button) = hit(p) {
                        SetCapture(self.win);
                        self.drag = Some(Drag {
                            button,
                            start: cursor(),
                            offset: p,
                            moved: false,
                        });
                        self.paint();
                    }
                }
                WM_MOUSEMOVE => {
                    if let Some(d) = self.drag.as_mut() {
                        let c = cursor();
                        let t = GetSystemMetrics(SM_CXDRAG).max(6) as u32;
                        d.moved |= c.x.abs_diff(d.start.x) >= t || c.y.abs_diff(d.start.y) >= t;
                        if d.moved {
                            self.hover = None;
                            self.pos = clamp(
                                POINT {
                                    x: c.x - d.offset.x,
                                    y: c.y - d.offset.y,
                                },
                                work_area(c),
                            );
                            self.paint();
                        }
                    } else if self.hover != hit(p) {
                        self.hover = hit(p);
                        let mut ev = TRACKMOUSEEVENT {
                            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: self.win,
                            dwHoverTime: 0,
                        };
                        TrackMouseEvent(&mut ev);
                        self.paint();
                    }
                }
                WM_MOUSELEAVE => {
                    self.hover = None;
                    self.paint();
                }
                WM_CAPTURECHANGED => {
                    if self.drag.take().is_some() {
                        self.paint();
                    }
                }
                WM_LBUTTONUP => {
                    if let Some(d) = self.drag.take() {
                        ReleaseCapture();
                        self.hover = hit(p);
                        self.paint();
                        if d.moved {
                            self.save();
                        } else if !busy && hit(p) == Some(d.button) {
                            self.click(d.button);
                        }
                    }
                }
                _ => {}
            }
        }
        true
    }
}

pub fn run(app: App, test: bool) -> Result<(), String> {
    unsafe {
        let module = GetModuleHandleW(null());
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: module,
            hCursor: LoadCursorW(null_mut(), IDC_HAND),
            lpszClassName: if test {
                w!("DesktopToolsRust.Test")
            } else {
                CLASS
            },
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let win = CreateWindowExW(
            STYLE,
            class.lpszClassName,
            w!("CodexFloatingButton"),
            WS_POPUP,
            0,
            0,
            WIDTH,
            HEIGHT,
            null_mut(),
            null_mut(),
            module,
            null(),
        );
        let card = CreateWindowExW(
            STYLE | WS_EX_TRANSPARENT,
            w!("STATIC"),
            null(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            win,
            null_mut(),
            module,
            null(),
        );
        if win.is_null() || card.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let settings = if test {
            serde_json::Value::Null
        } else {
            settings(&app)
        };
        let pos = if test {
            POINT::default()
        } else {
            initial(&settings)
        };
        let mut bar = Bar {
            app,
            win,
            card,
            pos,
            images: art::sprites(),
            hover: None,
            drag: None,
            job: None,
            ended: None,
            error: None,
            idle_exit: settings["IdleExit"] == true,
            minimized: [None; 2],
        };
        if !bar.paint() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let text: serde_json::Value =
            serde_json::from_str(include_str!("../../../desktop/dev-tools/text.json"))
                .map_err(|e| e.to_string())?;
        let mut labels = [
            wide(actions::TITLES[0]),
            wide("强制关闭 Android Studio"),
            wide("打开 / 收起 T 笔记"),
            wide(text["ToolbarTip"].as_str().unwrap_or("开发工具")),
        ];
        let tips = tooltip(win, &mut labels);
        if tips.is_null() {
            return Err("无法创建提示窗口。".into());
        }
        if test {
            // Render the actual native windows off screen. No startup settings,
            // global hooks, tray changes, actions or user profile writes.
            if SendMessageW(tips, TTM_GETTOOLCOUNT, 0, 0) != 4 {
                return Err("悬浮按钮提示缺失。".into());
            }
            for index in 0..4 {
                bar.hover = Some(index);
                if !bar.paint() || !bar.card_frame(index, Some(17)) || !bar.card_frame(index, None)
                {
                    return Err("绘制失败".into());
                }
            }
            let mut r = RECT::default();
            if GetWindowRect(win, &mut r) == 0
                || (r.right - r.left, r.bottom - r.top) != (WIDTH, HEIGHT)
            {
                return Err("尺寸不符".into());
            }
        } else {
            bar.restore();
            guard::start();
        }
        let tray = (!test).then(|| Tray::new(win, &bar.app));
        let taskbar = RegisterWindowMessageW(w!("TaskbarCreated"));
        if SetTimer(win, RECOVER, if test { 15 } else { 3000 }, None) == 0 {
            return Err("计时器启动失败".into());
        }
        let mut msg = MSG::default();
        'outer: loop {
            match GetMessageW(&mut msg, null_mut(), 0, 0) {
                -1 => return Err(std::io::Error::last_os_error().to_string()),
                0 => break,
                _ => {}
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
            while let Some(ev) = QUEUE.with_borrow_mut(|q| q.pop_front()) {
                if test {
                    if ev.msg == WM_TIMER && ev.w == RECOVER {
                        break 'outer;
                    }
                    continue;
                }
                if ev.msg == taskbar {
                    if let Some(ref tray) = tray {
                        Shell_NotifyIconW(NIM_ADD, &tray.0);
                    }
                    bar.restore();
                } else if !bar.event(ev) {
                    break 'outer;
                }
            }
        }
        drop(tray);
        DestroyWindow(win);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ignore_busy_or_queued_presses_across_tick_wrap() {
        assert!(!accept_press(true, None, 6));
        assert!(!accept_press(false, Some(100), 99));
        assert!(accept_press(false, Some(100), 101));
        assert!(accept_press(false, Some(u32::MAX), 4));
        assert!(!accept_press(false, Some(4), u32::MAX));
    }
    #[test]
    fn idle_windows_are_retired_after_the_wait() {
        let start = Instant::now();
        let mut since = None;
        assert!(!idle(&mut since, true, start));
        assert!(!idle(&mut since, true, start + IDLE / 2));
        assert!(!idle(&mut since, false, start + IDLE / 2));
        assert!(!idle(&mut since, true, start + IDLE));
        assert!(idle(&mut since, true, start + IDLE * 2));
        // A window that refused to close is asked again only after another full wait.
        assert!(!idle(&mut since, true, start + IDLE * 2 + IDLE / 2));
        assert!(idle(&mut since, true, start + IDLE * 3));
    }
    #[test]
    fn exact_gaps_and_edges() {
        for (x, i) in [
            (0, 0),
            (63, 0),
            (64, 1),
            (123, 1),
            (124, 2),
            (183, 2),
            (184, 3),
            (247, 3),
        ] {
            assert_eq!(hit(POINT { x, y: 67 }), Some(i));
        }
        for (x, y) in [(-1, 0), (248, 10), (1, 68), (10, -1)] {
            assert!(hit(POINT { x, y }).is_none());
        }
    }
    #[test]
    fn keep_on_negative_monitor() {
        let p = clamp(
            POINT { x: -5, y: -42 },
            RECT {
                left: -1920,
                top: 0,
                right: 0,
                bottom: 1080,
            },
        );
        assert_eq!((p.x, p.y), (-248, 0));
        let a = anchor(p, 2);
        assert_eq!((a.x, a.y), (-120, 8));
    }
}
