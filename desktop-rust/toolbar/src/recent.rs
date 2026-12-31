//! The small round button beside the tools button. It shows the tool used last and uses it once more: what ends by itself
//! starts again, a window opens, comes to the front or is put away.

use crate::{
    actions,
    app::{own_name, wide, App},
    art::{self, Sprite},
    hotkeys,
    toolbar::{AGAIN, LOOK, USED},
};
use serde_json::{json, Value};
use std::{
    mem::{offset_of, size_of},
    ptr::{null, null_mut},
    slice,
    sync::{LazyLock, Mutex},
    thread,
    time::{Duration, Instant},
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        System::{DataExchange::COPYDATASTRUCT, LibraryLoader::GetModuleHandleW},
        UI::{Controls::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

const SIZE: i32 = 44;
/// How far the button reaches beyond the buttons of the bar: windows and cards keep that much more distance.
pub const ROOM: i32 = 46;
/// What the bar tells when a window did not come, on its red card.
pub const NO_WINDOW: &str = "未能打开窗口，请重试。";

enum Kind {
    /// Ends by itself. Its place in `hotkeys::TOOLS`.
    Screen(usize),
    /// A window of the dev tools.
    Tools,
    Hosts,
    /// A page of the phone window.
    Phone(String),
}

pub struct Tool {
    /// What the bar and the dev tools call it.
    key: String,
    title: String,
    kind: Kind,
}

/// In the order of their pictures, which `render.ps1` draws from the same file.
pub static TOOLS: LazyLock<Vec<Tool>> = LazyLock::new(|| {
    let text: Value =
        serde_json::from_str(include_str!("../../../desktop/dev-tools/text.json")).unwrap();
    let list = |name: &str| text[name].as_array().cloned().unwrap_or_default();
    let word = |entry: &Value, name: &str| entry[name].as_str().unwrap_or_default().to_owned();
    let mut tools = Vec::new();
    for entry in list("RecentTools") {
        let (key, title) = (word(&entry, "Key"), word(&entry, "Title"));
        if key == "Phone" {
            tools.extend(list("PhoneTools").iter().map(|page| Tool {
                key: format!("Phone:{}", word(page, "Page")),
                title: format!("{title}：{}", word(page, "Title")),
                kind: Kind::Phone(word(page, "Page")),
            }));
            continue;
        }
        let screen = hotkeys::TOOLS.iter().position(|(name, _)| *name == key);
        let kind = match screen {
            Some(place) => Kind::Screen(place),
            None if key == "Hosts" => Kind::Hosts,
            None => Kind::Tools,
        };
        tools.push(Tool { key, title, kind });
    }
    tools
});

pub fn index(key: &str) -> Option<usize> {
    TOOLS
        .iter()
        .position(|tool| tool.key.eq_ignore_ascii_case(key))
}

/// How often the dev tools have said something, and the window they named last.
static TOLD: Mutex<(u32, usize)> = Mutex::new((0, 0));

fn told() -> (u32, usize) {
    *TOLD.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The dev tools say which tool was used and which window it has. No name: a tool they were asked for did not open.
pub unsafe fn heard(bar: HWND, data: LPARAM) -> bool {
    let Some(data) = (data as *const COPYDATASTRUCT).as_ref() else {
        return false;
    };
    if data.lpData.is_null() || data.cbData > 200 {
        return false;
    }
    let letters = slice::from_raw_parts(data.lpData.cast::<u8>(), data.cbData as usize);
    let letters: Vec<u16> = letters
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    let text = String::from_utf16_lossy(&letters);
    let Some(key) = text.strip_prefix("used:") else {
        return false;
    };
    let tool = index(key);
    if tool.is_none() && !key.is_empty() {
        return false;
    }
    {
        let mut told = TOLD.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        *told = (told.0.wrapping_add(1), data.dwData);
    }
    if let Some(tool) = tool {
        PostMessageW(bar, USED, tool, data.dwData as LPARAM);
    }
    true
}

/// Asks the dev tools for one of their windows. 1: it opens, 2: they are busy, 0: they do not know the question.
fn ask(tools: HWND, key: &str) -> usize {
    let text: Vec<u16> = format!("open:{key}").encode_utf16().collect();
    let data = COPYDATASTRUCT {
        dwData: 0,
        cbData: 2 * text.len() as u32,
        lpData: text.as_ptr() as *mut _,
    };
    let mut answer = 0;
    unsafe {
        // Only the program that got the click may let another one have the keyboard.
        AllowSetForegroundWindow(ASFW_ANY);
        let data = &data as *const COPYDATASTRUCT as LPARAM;
        let sent = SendMessageTimeoutW(
            tools,
            WM_COPYDATA,
            0,
            data,
            SMTO_ABORTIFHUNG,
            3000,
            &mut answer,
        );
        if sent == 0 {
            2
        } else {
            answer
        }
    }
}

/// Opens the window of a tool and waits for it. `place` is where the buttons of the bar are.
pub fn open(app: &App, tool: usize, place: RECT) -> Result<String, String> {
    let tool = &TOOLS[tool];
    let before = told().0;
    let mut child = match &tool.kind {
        Kind::Screen(_) => return Ok(String::new()),
        Kind::Tools => {
            let tools = actions::window(app, false);
            if tools.is_null() {
                Some(actions::start_tools(app, place, Some(&tool.key))?)
            } else {
                match ask(tools, &tool.key) {
                    1 => None,
                    2 => return Err("开发工具正在忙，等它做完再点一次。".into()),
                    _ => return Err("开发工具还是更新前打开的。请在悬浮栏上点右键，选“退出开发工具”，再点一次。".into()),
                }
            }
        }
        kind => {
            let (program, arguments) = match kind {
                Kind::Phone(page) => ("desktop-phone.exe", vec!["--page", page]),
                _ => ("desktop-screen.exe", vec!["hosts"]),
            };
            unsafe { AllowSetForegroundWindow(ASFW_ANY) };
            let mut command = app.command(app.bin.join(program));
            let child = command.args(arguments).spawn();
            Some(child.map_err(|error| format!("{}没有打开：{error}", tool.title))?)
        }
    };
    let begin = Instant::now();
    let mut ended: Option<Instant> = None;
    while begin.elapsed() < Duration::from_secs(30) {
        thread::sleep(Duration::from_millis(50));
        let window = match tool.kind {
            Kind::Tools => {
                let (count, window) = told();
                if count != before && window == 0 {
                    // They show by themselves what went wrong.
                    return Ok(String::new());
                }
                if count != before {
                    window as HWND
                } else {
                    null_mut()
                }
            }
            _ => tool.window(),
        };
        if !window.is_null() {
            actions::front(window);
            return Ok(String::new());
        }
        // A program that is gone will not open anything. One that only told another to do so needs a moment.
        if let Some(child) = &mut child {
            if !matches!(child.try_wait(), Ok(None))
                && ended.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(2)
            {
                break;
            }
        }
    }
    Err(NO_WINDOW.into())
}

impl Tool {
    /// The window of a program of its own, or null.
    fn window(&self) -> HWND {
        unsafe {
            let window = match self.kind {
                Kind::Hosts => FindWindowW(w!("DesktopTools.Hosts"), null()),
                Kind::Phone(_) => FindWindowW(w!("Chrome_WidgetWin_1"), w!("手机助手")),
                _ => null_mut(),
            };
            if IsWindowVisible(window) != 0 {
                window
            } else {
                null_mut()
            }
        }
    }
}

fn process(window: HWND) -> u32 {
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(window, &mut process) };
    process
}

/// Where the button goes for a bar at `pos`, and whether that is under the bar: at the top of the screen it has to be.
fn place(pos: POINT, area: RECT, column: i32) -> (POINT, bool) {
    let below = pos.y - 38 < area.top;
    let y = if below { pos.y + 62 } else { pos.y - 38 };
    let x = pos.x + 12 + column * 60;
    (POINT { x, y }, below)
}

const HOVER: usize = 1;
const PRESSED: usize = 2;

unsafe extern "system" fn procedure(win: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let bar = GetWindow(win, GW_OWNER);
    let look = |look: usize| {
        if SetWindowLongPtrW(win, GWLP_USERDATA, look as isize) != look as isize {
            PostMessageW(bar, LOOK, look, win as LPARAM);
        }
    };
    let (x, y) = (l as i16 as i32, (l >> 16) as i16 as i32);
    let inside = (0..SIZE).contains(&x) && (0..SIZE).contains(&y);
    let held = GetCapture() == win;
    match msg {
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as isize,
        WM_LBUTTONDOWN => {
            SetCapture(win);
            look(PRESSED);
        }
        WM_MOUSEMOVE if held => look(if inside { PRESSED } else { 0 }),
        WM_MOUSEMOVE => {
            let mut leaving = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: win,
                dwHoverTime: 0,
            };
            TrackMouseEvent(&mut leaving);
            look(HOVER);
        }
        WM_LBUTTONUP if held => {
            ReleaseCapture();
            look(if inside { HOVER } else { 0 });
            if inside {
                PostMessageW(bar, AGAIN, 0, win as LPARAM);
            }
        }
        WM_MOUSELEAVE | WM_CAPTURECHANGED => look(0),
        // The menu of the bar.
        WM_RBUTTONUP => {
            PostMessageW(bar, WM_RBUTTONUP, 0, 0);
        }
        _ => return DefWindowProcW(win, msg, w, l),
    }
    0
}

pub struct Round {
    pub win: HWND,
    tips: HWND,
    label: Vec<u16>,
    pub look: usize,
    open: bool,
    below: bool,
}

impl Round {
    pub unsafe fn new(bar: HWND, style: u32, class: &str, title: &str) -> Result<Self, String> {
        let name = wide(&own_name(class));
        let module = GetModuleHandleW(null());
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: module,
            hCursor: LoadCursorW(null_mut(), IDC_HAND),
            lpszClassName: name.as_ptr(),
            ..Default::default()
        };
        RegisterClassW(&class);
        let window = |style, class, more, owner| {
            CreateWindowExW(
                style,
                class,
                null(),
                WS_POPUP | more,
                0,
                0,
                0,
                0,
                owner,
                null_mut(),
                module,
                null(),
            )
        };
        let win = window(style, name.as_ptr(), 0, bar);
        let more = TTS_ALWAYSTIP | TTS_NOPREFIX;
        let tips = window(WS_EX_TOPMOST, TOOLTIPS_CLASSW, more, win);
        if win.is_null() || tips.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let mut button = Self {
            win,
            tips,
            label: wide(title),
            look: 0,
            open: false,
            below: false,
        };
        button.tip(TTM_ADDTOOLW);
        Ok(button)
    }

    fn tip(&mut self, message: u32) {
        let tool = TTTOOLINFOW {
            cbSize: offset_of!(TTTOOLINFOW, lpReserved) as u32,
            uFlags: TTF_SUBCLASS,
            hwnd: self.win,
            uId: 1,
            rect: RECT {
                left: 0,
                top: 0,
                right: SIZE,
                bottom: SIZE,
            },
            lpszText: self.label.as_mut_ptr(),
            ..Default::default()
        };
        unsafe {
            SendMessageW(
                self.tips,
                message,
                0,
                (&tool as *const TTTOOLINFOW) as LPARAM,
            )
        };
    }

    pub fn watch(&mut self, open: bool) -> bool {
        std::mem::replace(&mut self.open, open) != open
    }

    pub fn beside(&self, mut button: RECT) -> RECT {
        if self.below {
            button.bottom += ROOM;
        } else {
            button.top -= ROOM;
        }
        button
    }

    pub fn paint(
        &mut self,
        images: &[Sprite],
        pos: POINT,
        area: RECT,
        column: i32,
        sprite: usize,
    ) -> bool {
        let (point, below) = place(pos, area, column);
        self.below = below;
        let mut picture = images[sprite].picture();
        match self.look {
            HOVER => picture.veil(255, 38),
            PRESSED => picture.veil(0, 46),
            _ => {}
        }
        if self.open {
            picture.add(images[art::OPEN], 29, 0);
        }
        let drawn = picture.show(self.win, point);
        unsafe {
            let bar = GetWindow(self.win, GW_OWNER);
            if IsWindowVisible(self.win) == 0 && IsWindowVisible(bar) != 0 {
                ShowWindow(self.win, SW_SHOWNOACTIVATE);
            }
        }
        drawn
    }

    pub fn raise(&self) {
        let same = SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOMOVE;
        unsafe { SetWindowPos(self.win, HWND_TOPMOST, 0, 0, 0, 0, same) };
    }
}

pub struct Recent {
    pub button: Round,
    tool: Option<usize>,
    /// The window the dev tools named last, and the process it belongs to.
    named: (HWND, u32),
    pub on: bool,
}

impl Recent {
    pub unsafe fn new(bar: HWND, style: u32, settings: &Value) -> Result<Self, String> {
        let saved = &settings["Recent"];
        let mut recent = Self {
            button: Round::new(bar, style, "DesktopToolsRust.Recent", "")?,
            tool: None,
            named: (null_mut(), 0),
            on: settings["ShowRecent"] != false,
        };
        if let Some(tool) = saved["Tool"].as_str().and_then(index) {
            // The window may have been closed since, and its number given to another one.
            let window = saved["Window"].as_u64().unwrap_or_default() as usize as HWND;
            let same =
                IsWindow(window) != 0 && Some(process(window).into()) == saved["Process"].as_u64();
            recent.used(tool, if same { window } else { null_mut() });
        }
        Ok(recent)
    }

    /// For the settings of the bar.
    pub fn saved(&self) -> Value {
        match self.tool {
            Some(tool) => json!({
                "Tool": TOOLS[tool].key, "Window": self.named.0 as usize, "Process": self.named.1
            }),
            None => Value::Null,
        }
    }

    pub fn used(&mut self, tool: usize, window: HWND) {
        let Some(entry) = TOOLS.get(tool) else {
            return;
        };
        self.tool = Some(tool);
        self.named = (window, process(window));
        self.button.label = wide(&entry.title);
        self.button.tip(TTM_UPDATETIPTEXTW);
        self.watch();
    }

    fn window(&self) -> HWND {
        match self.tool.map(|tool| &TOOLS[tool]) {
            Some(tool) if matches!(tool.kind, Kind::Tools) => {
                let (window, owner) = self.named;
                let same = owner != 0 && process(window) == owner;
                if same && unsafe { IsWindowVisible(window) } != 0 {
                    window
                } else {
                    null_mut()
                }
            }
            Some(tool) => tool.window(),
            None => null_mut(),
        }
    }

    /// Looks whether the window is still open; true when that has changed.
    pub fn watch(&mut self) -> bool {
        self.button.watch(!self.window().is_null())
    }

    /// Whether there is a window to watch.
    pub fn has_window(&self) -> bool {
        self.shown()
            && !matches!(
                self.tool.map(|tool| &TOOLS[tool].kind),
                None | Some(Kind::Screen(_))
            )
    }

    pub fn shown(&self) -> bool {
        self.on && self.tool.is_some()
    }

    pub fn paint(&mut self, images: &[Sprite], pos: POINT, area: RECT) -> bool {
        let Some(tool) = self.tool.filter(|_| self.on) else {
            unsafe { ShowWindow(self.button.win, SW_HIDE) };
            return true;
        };
        self.button.paint(images, pos, area, 3, art::TOOLS + tool)
    }

    /// Uses the tool once more. The answer is the tool whose window still has to be opened.
    pub fn again(&self, app: &App) -> Option<usize> {
        let tool = self.tool?;
        if let Kind::Screen(screen) = TOOLS[tool].kind {
            actions::screen(app, screen, false);
            return None;
        }
        let window = self.window();
        if window.is_null() {
            return Some(tool);
        }
        actions::toggle(window);
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tool_is_known_by_its_name() {
        for (place, (name, title)) in hotkeys::TOOLS.iter().enumerate() {
            let tool = &TOOLS[index(name).unwrap()];
            assert_eq!(tool.title, *title);
            assert!(matches!(tool.kind, Kind::Screen(at) if at == place));
        }
        // As the tiles of the dev tools call them.
        assert_eq!(index("color"), index("Color"));
        assert!(matches!(TOOLS[index("hosts").unwrap()].kind, Kind::Hosts));
        for name in [
            "NetLog",
            "AnalyzeBle",
            "CombinedLog",
            "AiRecords",
            "FileSync",
            "Number",
        ] {
            assert!(matches!(TOOLS[index(name).unwrap()].kind, Kind::Tools));
        }
        let files = &TOOLS[index("Phone:files").unwrap()];
        assert_eq!(files.title, "手机助手：文件");
        assert!(matches!(&files.kind, Kind::Phone(page) if page == "files"));
        for name in ["", "Phone", "StopGradle", "Account"] {
            assert_eq!(index(name), None, "{name}");
        }
        assert_eq!(art::sprites().len(), art::TOOLS + TOOLS.len());
    }

    #[test]
    fn stands_above_the_bar_or_under_it_at_the_top() {
        let area = RECT {
            left: -1920,
            top: -200,
            right: 0,
            bottom: 880,
        };
        let at = |y| {
            let (point, below) = place(POINT { x: -248, y }, area, 3);
            let (first, flipped) = place(POINT { x: -248, y }, area, 0);
            assert_eq!((first.x, first.y, flipped), (-236, point.y, below));
            assert_eq!(point.x, -56);
            (point.y, below)
        };
        assert_eq!(at(812), (774, false));
        assert_eq!(at(-162), (-200, false));
        assert_eq!(at(-163), (-101, true));
        assert_eq!(at(-200), (-138, true));
    }
}
