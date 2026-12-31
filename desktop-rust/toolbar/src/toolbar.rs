use crate::{
    actions::{self, work_area},
    app::{own_name, wide, App},
    art::{self, Sprite},
    guard, hotkeys, programs,
    recent::{self, Recent, Round},
    studio,
    update::{self, Home, Step},
    upgrade,
};
use std::{
    cell::RefCell,
    collections::VecDeque,
    fs,
    mem::size_of,
    os::windows::io::AsRawHandle,
    path::Path,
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

const REVEAL: u32 = WM_APP + 1;
const TRAY: u32 = WM_APP + 2;
/// A tool was used: its place in `recent::TOOLS`, and its window if it has one.
pub const USED: u32 = WM_APP + 3;
/// From the small round button: use the tool once more, and how the button looks now.
pub const AGAIN: u32 = WM_APP + 4;
pub const LOOK: u32 = WM_APP + 5;
const RECOVER: usize = 1;
const PROGRESS: usize = 2;
const WATCH: usize = 3;
const WIDTH: i32 = 248;
const HEIGHT: i32 = 68;
const STYLE: u32 = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE;

/// How the dev tools find the bar.
pub fn name() -> String {
    own_name("DesktopToolsRust.Bar")
}

fn class() -> Vec<u16> {
    wide(&name())
}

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

/// The bar on the screen, or null.
pub fn window() -> HWND {
    unsafe { FindWindowW(class().as_ptr(), null()) }
}

/// Puts a tool on the small round button.
pub fn used(tool: &str) {
    if let Some(tool) = recent::index(tool) {
        unsafe { PostMessageW(window(), USED, tool, 0) };
    }
}

pub fn reveal() -> bool {
    let win = window();
    !win.is_null() && unsafe { PostMessageW(win, REVEAL, 0, 0) } != 0
}

/// The bars that exist, with the process each of them belongs to.
fn bars() -> Vec<(HWND, u32)> {
    let class = class();
    let mut found = Vec::new();
    let mut win = null_mut();
    loop {
        unsafe {
            win = FindWindowExW(null_mut(), win, class.as_ptr(), null());
            if win.is_null() {
                return found;
            }
            let mut owner = 0;
            GetWindowThreadProcessId(win, &mut owner);
            found.push((win, owner));
        }
    }
}

/// Asks the bar of another process to close; false when that process has none.
pub fn close(pid: u32) -> bool {
    bars()
        .into_iter()
        .any(|(win, owner)| owner == pid && unsafe { PostMessageW(win, WM_CLOSE, 0, 0) } != 0)
}

/// Whether the bar on the screen is that of this program file.
pub fn shown_by(program: &Path) -> bool {
    bars().into_iter().any(|(win, owner)| {
        let visible = unsafe { IsWindowVisible(win) } != 0;
        visible
            && studio::open(owner, 0).is_ok_and(|process| {
                studio::image_path(process.as_raw_handle())
                    .eq_ignore_ascii_case(&program.to_string_lossy())
            })
    })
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
        | USED
        | AGAIN
        | LOOK
        | 0xc000..=0xffff => {
            let time = GetMessageTime() as u32;
            QUEUE.with_borrow_mut(|q| q.push_back(Event { msg, w, l, time }));
            0
        }
        WM_COPYDATA => recent::heard(win, l) as LRESULT,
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

/// Shows a note beside the icon in the tray.
pub fn tell(text: &str) {
    let mut note = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: window(),
        uID: 1,
        uFlags: NIF_INFO,
        dwInfoFlags: NIIF_INFO | NIIF_RESPECT_QUIET_TIME,
        ..Default::default()
    };
    let copy = |target: &mut [u16], text: &str| {
        let room = target.len() - 1;
        for (to, from) in target[..room].iter_mut().zip(text.encode_utf16()) {
            *to = from;
        }
    };
    copy(&mut note.szInfoTitle, "桌面小工具");
    copy(&mut note.szInfo, text);
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &note) };
}

/// The choices of the menu that have a key begin here; their uses are added.
const USES: usize = 100;

unsafe fn popup(bar: &Bar) -> i32 {
    let (win, app) = (bar.win, &bar.app);
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return 0;
    }
    for (uses, label) in hotkeys::menu(app) {
        AppendMenuW(menu, MF_STRING, USES + uses, wide(&label).as_ptr());
    }
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    for (id, label) in [(1, "退出 T 笔记"), (2, "退出开发工具")] {
        let flags = if actions::window(app, id == 1).is_null() {
            MF_GRAYED
        } else {
            MF_STRING
        };
        AppendMenuW(menu, flags, id, wide(label).as_ptr());
    }
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    let flags = if bar.idle_exit { MF_CHECKED } else { MF_STRING };
    AppendMenuW(menu, flags, 4, w!("收起 30 分钟后自动退出"));
    let flags = if bar.recent.on { MF_CHECKED } else { MF_STRING };
    AppendMenuW(menu, flags, 7, w!("显示最近使用的小工具"));
    if let Some(updates) = &bar.updates {
        let flags = if bar.auto_update {
            MF_CHECKED
        } else {
            MF_STRING
        };
        let label = match updates.next {
            Some(Step::Switch(_)) if bar.auto_update => "自动更新（新版已装好，空闲时换上）",
            _ => "自动更新",
        };
        AppendMenuW(menu, flags, 5, wide(label).as_ptr());
    }
    AppendMenuW(menu, MF_STRING, 6, w!("快捷键…"));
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
    /// The picture of the card.
    card: usize,
    work: thread::JoinHandle<Result<String, String>>,
    start: Instant,
}
/// What an installed copy knows of newer versions.
struct Updates {
    home: Home,
    looked: Option<Instant>,
    next: Option<Step>,
    /// Installing a version or removing old ones.
    work: Option<thread::JoinHandle<()>>,
    /// When to remove old versions: once this one has shown that it runs, and then every day.
    tidy: Instant,
}
struct Bar {
    app: App,
    win: HWND,
    tray: Option<Tray>,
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
    auto_update: bool,
    updates: Option<Updates>,
    recent: Recent,
    assistant: Option<Round>,
}

const IDLE: Duration = Duration::from_secs(30 * 60);
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

// How often to look for a new version, and how long the computer has to rest before changing to it.
fn pause() -> Duration {
    match update::test_root() {
        Some(_) => Duration::ZERO,
        None => Duration::from_secs(60),
    }
}

// How long neither the mouse nor the keyboard was used.
fn untouched() -> Duration {
    let mut last = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    unsafe {
        if GetLastInputInfo(&mut last) == 0 {
            return Duration::ZERO;
        }
        Duration::from_millis(GetTickCount().wrapping_sub(last.dwTime).into())
    }
}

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
            "X": self.pos.x, "Y": self.pos.y, "IdleExit": self.idle_exit,
            "AutoUpdate": self.auto_update,
            "ShowRecent": self.recent.on, "Recent": self.recent.saved()
        });
        let _ = fs::create_dir_all(&self.app.data);
        // Always the same length: file protection on some computers can leave what was there before, cut to the new
        // length, when another program reads the file meanwhile.
        let _ = fs::write(
            self.app.data.join("toolbar.json"),
            format!("{:<300}", settings.to_string()),
        );
    }

    // T Notes and the dev tools are closed or put away, with nothing left in them.
    fn unused(&self, notes: HWND) -> bool {
        if self.job.is_some() || self.drag.is_some() || untouched() < pause() {
            return false;
        }
        if !notes.is_null() && (unsafe { IsIconic(notes) } == 0 || actions::unsaved(notes)) {
            return false;
        }
        let tools = upgrade::own_tools(&self.app);
        if tools.is_null() {
            return true;
        }
        // They know themselves whether they are at work, and close when they are not.
        if unsafe { IsIconic(tools) } != 0 {
            actions::retire(tools, false);
        }
        false
    }

    fn update(&mut self, notes: HWND) {
        let Some(updates) = self.updates.as_mut() else {
            return;
        };
        if let Some(work) = updates.work.take_if(|work| work.is_finished()) {
            let _ = work.join();
            updates.looked = None;
        }
        if updates.work.is_some() {
            return;
        }
        if updates.looked.is_none_or(|at| at.elapsed() >= pause()) {
            updates.looked = Some(Instant::now());
            updates.next = updates.home.next();
            if let Some(text) = updates.home.notice() {
                tell(&text);
            }
        }
        let (home, app) = (updates.home.clone(), self.app.clone());
        if updates.next.is_none() && Instant::now() >= updates.tidy {
            updates.tidy += DAY;
            updates.work = Some(thread::spawn(move || home.tidy(&app)));
            return;
        }
        if !self.auto_update {
            return;
        }
        match updates.next.clone() {
            Some(Step::Install) => {
                updates.next = None;
                updates.work = Some(thread::spawn(move || home.install(&app)));
            }
            Some(Step::Switch(id)) if self.unused(notes) => {
                if let Some(updates) = self.updates.as_mut() {
                    updates.next = None;
                    updates.home.leave(&id);
                }
            }
            _ => {}
        }
    }

    fn paint(&self) -> bool {
        let i = match &self.drag {
            Some(d) if !d.moved => 5 + d.button,
            _ => self.hover.map_or(0, |n| n + 1),
        };
        self.images[i].paint(self.win, self.pos, None)
    }

    fn paint_rounds(&mut self) -> bool {
        let area = work_area(anchor(self.pos, 3));
        let ok = self.recent.paint(&self.images, self.pos, area);
        self.assistant
            .as_mut()
            .is_none_or(|button| button.paint(&self.images, self.pos, area, 0, art::ASSISTANT))
            && ok
    }

    fn watch_rounds(&mut self) -> bool {
        let assistant = self
            .assistant
            .as_mut()
            .is_some_and(|button| button.watch(!programs::assistant_window().is_null()));
        self.recent.watch() || assistant
    }

    /// The assistant stays available even when the most recent tool is hidden.
    fn show_recent(&mut self) {
        self.watch_rounds();
        self.paint_rounds();
        unsafe {
            if self.recent.has_window() || self.assistant.is_some() {
                SetTimer(self.win, WATCH, 1000, None);
            } else {
                KillTimer(self.win, WATCH);
            }
        }
    }

    /// Where a button of the bar is, with the small round one beside it.
    fn place(&self, index: usize) -> RECT {
        let button = anchor(self.pos, index);
        let rect = RECT {
            left: button.x,
            top: button.y,
            right: button.x + 52,
            bottom: button.y + 52,
        };
        if self.recent.shown() {
            self.recent.button.beside(rect)
        } else if let Some(button) = &self.assistant {
            button.beside(rect)
        } else {
            rect
        }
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
        self.show_recent();
        self.recent.button.raise();
        if let Some(button) = &self.assistant {
            button.raise();
        }
    }

    /// The card beside a button, or the red one when there is no frame.
    fn card_frame(&self, index: usize, card: usize, frame: Option<usize>) -> bool {
        let image = self.images[if frame.is_some() { card } else { 13 }];
        let button = anchor(self.pos, index);
        let place = self.place(index);
        let area = work_area(button);
        let x = (button.x + 26 - image.width / 2)
            .min(area.right - image.width)
            .max(area.left);
        let y = if place.top - 56 >= area.top {
            place.top - 56
        } else {
            place.bottom - 4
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
        let place = self.place(index);
        self.start(index, index + 9, move || actions::run(&app, index, place));
    }

    /// Uses the tool on the small round button once more.
    fn again(&mut self) {
        let Some(tool) = self.recent.again(&self.app) else {
            return;
        };
        let app = self.app.clone();
        let place = self.place(3);
        self.start(3, art::OPENING, move || recent::open(&app, tool, place));
    }

    fn start(
        &mut self,
        button: usize,
        card: usize,
        work: impl FnOnce() -> Result<String, String> + Send + 'static,
    ) {
        self.error = None;
        self.job = Some(Job {
            button,
            card,
            start: Instant::now(),
            work: thread::spawn(work),
        });
        self.card_frame(button, card, Some(0));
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
                job.card,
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
        if failed && text == recent::NO_WINDOW {
            self.card_frame(index, job.card, None);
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
                        wide(if job.card == art::OPENING && index == 0 {
                            "Claude 助手"
                        } else {
                            actions::TITLES[index]
                        })
                        .as_ptr(),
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
                    self.update(notes);
                }
                WM_TIMER if w == PROGRESS => self.tick(),
                WM_TIMER if w == WATCH => {
                    if self.watch_rounds() {
                        self.paint_rounds();
                    }
                }
                USED => {
                    let before = self.recent.saved();
                    self.recent.used(w, l as HWND);
                    self.show_recent();
                    if self.recent.saved() != before {
                        self.save();
                    }
                }
                AGAIN if accept_press(busy, self.ended, time) => {
                    if self.assistant.as_ref().is_some_and(|b| b.win == l as HWND) {
                        if !programs::minimize_assistant() {
                            self.start(0, art::OPENING, programs::open_assistant);
                        }
                    } else if self.recent.button.win == l as HWND {
                        self.again();
                    }
                }
                LOOK => {
                    if let Some(button) = self.assistant.as_mut().filter(|b| b.win == l as HWND) {
                        button.look = w;
                    } else if self.recent.button.win == l as HWND {
                        self.recent.button.look = w;
                    }
                    self.paint_rounds();
                }
                WM_DISPLAYCHANGE | REVEAL => self.restore(),
                TRAY if l as u32 == WM_LBUTTONUP => self.restore(),
                TRAY | WM_RBUTTONUP
                    if !busy && (msg == WM_RBUTTONUP || l as u32 == WM_RBUTTONUP) =>
                {
                    match popup(self) {
                        3 => return false,
                        4 => {
                            self.idle_exit = !self.idle_exit;
                            self.minimized = [None; 2];
                            self.save();
                        }
                        5 => {
                            self.auto_update = !self.auto_update;
                            if let Some(updates) = self.updates.as_mut() {
                                updates.looked = None;
                            }
                            self.save();
                        }
                        6 => hotkeys::choose(),
                        7 => {
                            self.recent.on = !self.recent.on;
                            self.show_recent();
                            self.save();
                        }
                        action => {
                            if let Some(uses) = (action as usize).checked_sub(USES) {
                                hotkeys::chosen(uses);
                            }
                        }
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
                            self.paint_rounds();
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
        let name = if test {
            wide("DesktopToolsRust.Test")
        } else {
            class()
        };
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: module,
            hCursor: LoadCursorW(null_mut(), IDC_HAND),
            lpszClassName: name.as_ptr(),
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
        let home = if test { None } else { Home::of(&app) };
        let recent = Recent::new(win, STYLE, &settings)?;
        let assistant = (test || programs::assistant_exe().is_file())
            .then(|| {
                Round::new(
                    win,
                    STYLE,
                    "DesktopToolsRust.Assistant",
                    "打开或最小化 Claude 助手",
                )
            })
            .transpose()?;
        let mut bar = Bar {
            app,
            win,
            tray: None,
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
            auto_update: settings["AutoUpdate"] != false,
            updates: home.map(|home| Updates {
                home,
                looked: None,
                next: None,
                work: None,
                tidy: Instant::now() + 10 * pause(),
            }),
            recent,
            assistant,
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
                if !bar.paint()
                    || !bar.card_frame(index, index + 9, Some(17))
                    || !bar.card_frame(index, index + 9, None)
                {
                    return Err("绘制失败".into());
                }
            }
            for tool in 0..recent::TOOLS.len() {
                bar.recent.used(tool, null_mut());
                bar.recent.button.look = tool % 3;
                if !bar.paint_rounds() || !bar.card_frame(3, art::OPENING, Some(17)) {
                    return Err("小图标绘制失败".into());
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
            bar.tray = Some(Tray::new(win, &bar.app));
            hotkeys::start(bar.app.clone());
        }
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
                    if let Some(ref tray) = bar.tray {
                        Shell_NotifyIconW(NIM_ADD, &tray.0);
                    }
                    bar.restore();
                } else if !bar.event(ev) {
                    break 'outer;
                }
            }
        }
        bar.tray = None;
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
