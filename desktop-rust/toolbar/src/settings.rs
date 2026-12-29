//! The window for choosing the keys of `hotkeys`. It belongs to their thread.

use crate::{
    actions,
    app::{wide, App},
    hotkeys::{self, Hotkey, Hotkeys, COUNT, TOOL, TOOLS},
    programs::NAMES,
    toolbar,
};
use std::{
    cell::{Cell, RefCell},
    mem::size_of,
    ptr::{null, null_mut},
    rc::Rc,
    sync::Once,
};
use windows_sys::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::*,
            HiDpi::*,
            Input::{Ime::ImmAssociateContext, KeyboardAndMouse::*},
            WindowsAndMessaging::*,
        },
    },
};

const WINDOW: PCWSTR = w!("DesktopToolsRust.Hotkeys");
const BOX: PCWSTR = w!("DesktopToolsRust.Hotkey");
const STYLE: u32 = WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;

const ABOUT: &str = "Claude 和 Codex：按一次打开或启动，再按一次收起。\n截屏、取色、量尺寸、提取文字：按一下就开始，按 Esc 退出。\n点一下方框，再按想用的键，例如 Print Screen 或 Alt + 1。";
const EFFECT: &str = "设好以后，这个键在别的程序里不再起作用。";
const TOGETHER: &str = "两个程序用同一个键，会一起打开、一起收起。";

/// Left, top, width and height on a screen at 100 %.
type Place = [i32; 4];
const SIZE: Place = [0, 0, 440, row(COUNT) + 82];
const ABOUT_AT: Place = [18, 14, 404, 60];
const NOTE_AT: Place = [18, row(COUNT), 404, 36];

/// How far down each key is.
const fn row(index: usize) -> i32 {
    84 + 42 * index as i32
}

/// Where it says what the key is for.
const fn name_at(index: usize) -> Place {
    [18, row(index), 62, 32]
}

/// The boxes for the keys, the buttons beside them, and those below, in the order Tab goes through them.
const KEY: i32 = 10;
const CLEAR: i32 = 20;
const CHILDREN: [(i32, &str, Place); 2 * COUNT + 2] = {
    let below = row(COUNT) + 36;
    let mut children = [(IDOK, "保存", [228, below, 100, 32]); 2 * COUNT + 2];
    let mut index = 0;
    while index < COUNT {
        let (id, top) = (index as i32, row(index));
        children[2 * index] = (KEY + id, "", [84, top, 244, 32]);
        children[2 * index + 1] = (CLEAR + id, "清除", [338, top, 84, 32]);
        index += 1;
    }
    children[2 * COUNT + 1] = (IDCANCEL, "取消", [338, below, 84, 32]);
    children
};

/// What stands before a box.
fn name(index: usize) -> &'static str {
    match index.checked_sub(TOOL) {
        Some(tool) => TOOLS[tool].1,
        None => NAMES[index],
    }
}

const fn rgb(red: u32, green: u32, blue: u32) -> COLORREF {
    red | green << 8 | blue << 16
}

// As in the dev tools.
const PAGE: COLORREF = rgb(244, 246, 250);
const CARD: COLORREF = rgb(255, 255, 255);
const BORDER: COLORREF = rgb(222, 227, 235);
const ACCENT: COLORREF = rgb(37, 99, 235);
const ACCENT_DARK: COLORREF = rgb(29, 78, 216);
const ACCENT_PRESS: COLORREF = rgb(219, 234, 254);
const TEXT: COLORREF = rgb(31, 41, 55);
const MUTED: COLORREF = rgb(107, 114, 128);
const ERROR: COLORREF = rgb(220, 38, 38);
const LINE: DRAW_TEXT_FORMAT = DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS;

struct Settings {
    app: App,
    window: HWND,
    font: Cell<HFONT>,
    /// What the boxes show. It is used once it is saved.
    chosen: Cell<Hotkeys>,
    /// Ctrl, Alt, Shift and Win while they are down and wait for the key that goes with them.
    held: Cell<u32>,
    /// The line below the boxes, and whether it is about a problem.
    note: RefCell<(String, bool)>,
    /// Where the focus was when another window became the active one.
    focus: Cell<HWND>,
}

thread_local! {
    static OPEN: RefCell<Option<Rc<Settings>>> = const { RefCell::new(None) };
}

fn current() -> Option<Rc<Settings>> {
    OPEN.with_borrow(Clone::clone)
}

/// The font of the dev tools, in their size.
unsafe fn font(dpi: i32) -> HFONT {
    let create = |name: &str| {
        CreateFontW(
            -(9 * dpi + 36) / 72,
            0,
            0,
            0,
            FW_NORMAL as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET.into(),
            0,
            0,
            DEFAULT_QUALITY.into(),
            0,
            wide(name).as_ptr(),
        )
    };
    let wanted = "Noto Sans SC";
    let font = create(wanted);
    let dc = GetDC(null_mut());
    let before = SelectObject(dc, font);
    let mut face = [0u16; LF_FACESIZE as usize];
    GetTextFaceW(dc, face.len() as i32, face.as_mut_ptr());
    SelectObject(dc, before);
    ReleaseDC(null_mut(), dc);
    if String::from_utf16_lossy(&face).trim_end_matches('\0') == wanted {
        return font;
    }
    DeleteObject(font);
    create("Microsoft YaHei UI")
}

/// A filled area with a thin border.
unsafe fn fill(dc: HDC, mut place: RECT, inside: COLORREF, border: COLORREF) {
    let brush = GetStockObject(DC_BRUSH);
    SetDCBrushColor(dc, border);
    FillRect(dc, &place, brush);
    InflateRect(&mut place, -1, -1);
    SetDCBrushColor(dc, inside);
    FillRect(dc, &place, brush);
}

unsafe fn write(dc: HDC, text: &str, mut place: RECT, color: COLORREF, format: DRAW_TEXT_FORMAT) {
    SetBkMode(dc, TRANSPARENT as i32);
    SetTextColor(dc, color);
    let text = wide(text);
    DrawTextW(
        dc,
        text.as_ptr(),
        -1,
        &mut place,
        format | DT_NOPREFIX | DT_EXPANDTABS,
    );
}

impl Settings {
    fn scaled(&self, [left, top, width, height]: Place) -> RECT {
        let dpi = unsafe { GetDpiForWindow(self.window) } as i32;
        let scale = |value: i32| (value * dpi + 48) / 96;
        RECT {
            left: scale(left),
            top: scale(top),
            right: scale(left + width),
            bottom: scale(top + height),
        }
    }

    fn child(&self, id: i32) -> HWND {
        unsafe { GetDlgItem(self.window, id) }
    }

    /// Font and places for the scale of the screen the window is on.
    fn arrange(&self) {
        unsafe {
            let font = font(GetDpiForWindow(self.window) as i32);
            DeleteObject(self.font.replace(font));
            for (id, _, place) in CHILDREN {
                let RECT {
                    left,
                    top,
                    right,
                    bottom,
                } = self.scaled(place);
                MoveWindow(self.child(id), left, top, right - left, bottom - top, 1);
            }
            InvalidateRect(self.window, null(), 1);
        }
    }

    fn painted(&self, window: HWND, draw: impl Fn(HDC)) {
        let mut info = PAINTSTRUCT::default();
        unsafe {
            let dc = BeginPaint(window, &mut info);
            let before = SelectObject(dc, self.font.get());
            draw(dc);
            SelectObject(dc, before);
            EndPaint(window, &info);
        }
    }

    fn paint(&self) {
        let (note, problem) = self.note.borrow().clone();
        let color = if problem { ERROR } else { MUTED };
        self.painted(self.window, |dc| unsafe {
            write(dc, ABOUT, self.scaled(ABOUT_AT), MUTED, DT_WORDBREAK);
            for index in 0..COUNT {
                write(dc, name(index), self.scaled(name_at(index)), TEXT, LINE);
            }
            write(dc, &note, self.scaled(NOTE_AT), color, DT_WORDBREAK);
        });
    }

    fn paint_box(&self, window: HWND, index: usize) {
        let focus = unsafe { GetFocus() } == window;
        let (text, color) = match (self.held.get(), self.chosen.get()[index]) {
            (held, _) if focus && held != 0 => (hotkeys::prefix(held) + "…", ACCENT),
            (_, Some(hotkey)) => (hotkey.text(), TEXT),
            _ if focus => ("请按键…".into(), MUTED),
            _ => ("没有设置".into(), MUTED),
        };
        self.painted(window, |dc| unsafe {
            let mut place = RECT::default();
            GetClientRect(window, &mut place);
            fill(dc, place, CARD, if focus { ACCENT } else { BORDER });
            place.left += self.scaled([0, 0, 10, 0]).right;
            write(dc, &text, place, color, LINE);
        });
    }

    fn paint_button(&self, item: &DRAWITEMSTRUCT) {
        let id = item.CtlID as i32;
        let pressed = item.itemState & ODS_SELECTED != 0;
        let active = pressed || item.itemState & ODS_FOCUS != 0;
        let (inside, border, color) = match (id, active) {
            (IDOK, false) => (ACCENT, ACCENT, CARD),
            (IDOK, true) => (ACCENT_DARK, ACCENT_DARK, CARD),
            (_, false) => (CARD, BORDER, ACCENT),
            (_, true) => (if pressed { ACCENT_PRESS } else { CARD }, ACCENT, ACCENT),
        };
        let text = CHILDREN.iter().find(|(child, ..)| *child == id);
        unsafe {
            let before = SelectObject(item.hDC, self.font.get());
            fill(item.hDC, item.rcItem, inside, border);
            write(
                item.hDC,
                text.map_or("", |(_, text, _)| text),
                item.rcItem,
                color,
                LINE | DT_CENTER,
            );
            SelectObject(item.hDC, before);
        }
    }

    fn say(&self, text: &str, problem: bool) {
        self.note.replace((text.to_owned(), problem));
        unsafe { InvalidateRect(self.window, &self.scaled(NOTE_AT), 1) };
    }

    fn choose(&self, index: usize, hotkey: Option<Hotkey>) {
        let mut chosen = self.chosen.get();
        chosen[index] = hotkey;
        self.chosen.set(chosen);
        let together = hotkey.is_some() && index < TOOL && chosen[0] == chosen[1];
        self.say(if together { TOGETHER } else { EFFECT }, false);
        unsafe { InvalidateRect(self.child(KEY + index as i32), null(), 0) };
    }

    fn press(&self, index: usize, key: VIRTUAL_KEY) {
        let modifiers = hotkeys::held();
        if hotkeys::is_modifier(key) {
            self.held.set(modifiers);
            return;
        }
        self.held.set(0);
        if modifiers == 0 && matches!(key, VK_BACK | VK_DELETE) {
            return self.choose(index, None);
        }
        let hotkey = Hotkey { modifiers, key };
        // Only the two programs may share a key.
        let same = |&other: &usize| {
            other != index && index.max(other) >= TOOL && self.chosen.get()[other] == Some(hotkey)
        };
        if let Some(other) = (0..COUNT).find(same) {
            let problem = format!("{} 已经给“{}”用了，请换一个。", hotkey.text(), name(other));
            return self.say(&problem, true);
        }
        match hotkey.problem() {
            Some(problem) => self.say(&problem, true),
            None => self.choose(index, Some(hotkey)),
        }
    }

    fn command(&self, id: i32) {
        match id {
            IDOK => match hotkeys::save(&self.app, self.chosen.get()) {
                Ok(()) => unsafe {
                    DestroyWindow(self.window);
                },
                Err(problem) => self.say(&problem, true),
            },
            IDCANCEL => unsafe {
                DestroyWindow(self.window);
            },
            _ if (CLEAR..CLEAR + COUNT as i32).contains(&id) => {
                self.choose((id - CLEAR) as usize, None);
                unsafe { SetFocus(self.child(id - CLEAR + KEY)) };
            }
            _ => {}
        }
    }
}

unsafe extern "system" fn procedure(window: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let Some(settings) = current() else {
        return DefWindowProcW(window, msg, w, l);
    };
    match msg {
        WM_PAINT => settings.paint(),
        WM_DRAWITEM => settings.paint_button(&*(l as *const DRAWITEMSTRUCT)),
        WM_COMMAND => settings.command((w & 0xffff) as i32),
        WM_ACTIVATE if w & 0xffff == WA_INACTIVE as usize => settings.focus.set(GetFocus()),
        WM_SETFOCUS => {
            SetFocus(settings.focus.get());
        }
        // Enter presses the button that has the focus, and saves everywhere else.
        DM_GETDEFID => {
            let id = GetDlgCtrlID(GetFocus());
            let id = if id >= CLEAR || id == IDCANCEL {
                id
            } else {
                IDOK
            };
            return (DC_HASDEFID << 16 | id as u32) as LRESULT;
        }
        WM_SETCURSOR if w as HWND != window => {
            SetCursor(LoadCursorW(null_mut(), IDC_HAND));
            return 1;
        }
        WM_DPICHANGED => {
            let place = &*(l as *const RECT);
            SetWindowPos(
                window,
                null_mut(),
                place.left,
                place.top,
                place.right - place.left,
                place.bottom - place.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            settings.arrange();
        }
        WM_DESTROY => {
            OPEN.set(None);
            DeleteObject(settings.font.get());
            hotkeys::resume();
        }
        _ => return DefWindowProcW(window, msg, w, l),
    }
    0
}

unsafe extern "system" fn box_procedure(window: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let Some(settings) = current() else {
        return DefWindowProcW(window, msg, w, l);
    };
    let index = (GetDlgCtrlID(window) - KEY) as usize;
    match msg {
        WM_PAINT => {
            settings.paint_box(window, index);
            return 0;
        }
        WM_LBUTTONDOWN => {
            SetFocus(window);
        }
        // The keys in use can be pressed here as well.
        WM_SETFOCUS => hotkeys::pause(),
        WM_KILLFOCUS => {
            settings.held.set(0);
            hotkeys::resume();
        }
        WM_GETDLGCODE => {
            // Alone, these do here what they do in every window.
            let key = (l as *const MSG).as_ref().map_or(0, |msg| msg.wParam) as u16;
            let usual = matches!(key, VK_TAB | VK_RETURN | VK_ESCAPE);
            let usual = usual && hotkeys::held() & !MOD_SHIFT == 0;
            return if usual { 0 } else { DLGC_WANTALLKEYS as _ };
        }
        // Not while a key that is held down repeats itself.
        WM_KEYDOWN | WM_SYSKEYDOWN if l & 1 << 30 == 0 => settings.press(index, w as u16),
        // Windows does not tell that this one is pressed, only that it is let go.
        WM_KEYUP | WM_SYSKEYUP if w as u16 == VK_SNAPSHOT => settings.press(index, VK_SNAPSHOT),
        WM_KEYUP | WM_SYSKEYUP if settings.held.get() != 0 => settings.held.set(hotkeys::held()),
        WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP | WM_CHAR | WM_SYSCHAR => return 0,
        _ => return DefWindowProcW(window, msg, w, l),
    }
    InvalidateRect(window, null(), 0);
    0
}

unsafe fn register(app: &App) {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let path = wide(&app.assets.join("icons/desktop-tools.ico").to_string_lossy());
        let icon = |size: SYSTEM_METRICS_INDEX| {
            let size = GetSystemMetrics(size);
            LoadImageW(
                null_mut(),
                path.as_ptr(),
                IMAGE_ICON,
                size,
                size,
                LR_LOADFROMFILE,
            )
        };
        let window = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(procedure),
            hInstance: GetModuleHandleW(null()),
            hIcon: icon(SM_CXICON),
            hIconSm: icon(SM_CXSMICON),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: CreateSolidBrush(PAGE),
            lpszClassName: WINDOW,
            ..Default::default()
        };
        RegisterClassExW(&window);
        RegisterClassExW(&WNDCLASSEXW {
            lpfnWndProc: Some(box_procedure),
            hIcon: null_mut(),
            hIconSm: null_mut(),
            hbrBackground: null_mut(),
            lpszClassName: BOX,
            ..window
        });
    });
}

/// Makes the window, on the screen the bar is on. It is not shown yet.
unsafe fn create(app: &App) -> Option<Rc<Settings>> {
    register(app);
    let module = GetModuleHandleW(null());
    let mut bar = RECT::default();
    GetWindowRect(toolbar::window(), &mut bar);
    let window = CreateWindowExW(
        0,
        WINDOW,
        w!("快捷键"),
        STYLE,
        bar.left,
        bar.top,
        0,
        0,
        null_mut(),
        null_mut(),
        module,
        null(),
    );
    if window.is_null() {
        return None;
    }
    for (id, text, _) in CHILDREN {
        let key = (KEY..CLEAR).contains(&id);
        let style = if key { 0 } else { BS_OWNERDRAW as u32 };
        let child = CreateWindowExW(
            0,
            if key { BOX } else { w!("BUTTON") },
            wide(text).as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | style,
            0,
            0,
            0,
            0,
            window,
            id as usize as HMENU,
            module,
            null(),
        );
        if key {
            // Otherwise a Chinese input method would take the letters.
            ImmAssociateContext(child, null_mut());
        }
    }
    let settings = Rc::new(Settings {
        app: app.clone(),
        window,
        font: Cell::new(null_mut()),
        chosen: Cell::new(hotkeys::saved()),
        held: Cell::new(0),
        note: RefCell::new((EFFECT.into(), false)),
        focus: Cell::new(GetDlgItem(window, KEY)),
    });
    OPEN.set(Some(settings.clone()));
    settings.arrange();

    let mut size = settings.scaled(SIZE);
    AdjustWindowRectExForDpi(&mut size, STYLE, 0, 0, GetDpiForWindow(window));
    let (width, height) = (size.right - size.left, size.bottom - size.top);
    let area = actions::work_area(POINT {
        x: bar.left,
        y: bar.top,
    });
    let x = (bar.left + bar.right - width) / 2;
    let y = if bar.top - height >= area.top {
        bar.top - height
    } else {
        bar.bottom
    };
    SetWindowPos(
        window,
        null_mut(),
        x.min(area.right - width).max(area.left),
        y.min(area.bottom - height).max(area.top),
        width,
        height,
        SWP_NOZORDER | SWP_NOACTIVATE,
    );
    Some(settings)
}

pub fn open(app: &App) {
    unsafe {
        let Some(settings) = current().or_else(|| create(app)) else {
            return;
        };
        ShowWindow(settings.window, SW_SHOWNORMAL);
        actions::front(settings.window);
    }
}

/// Whether a message was one for moving through the window with the keyboard.
pub fn took(message: &MSG) -> bool {
    current().is_some_and(|settings| unsafe { IsDialogMessageW(settings.window, message) } != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    unsafe fn keyboard(down: &[VIRTUAL_KEY]) {
        let mut keys = [0u8; 256];
        for &key in down {
            keys[key as usize] = 0x80;
        }
        SetKeyboardState(keys.as_ptr());
    }

    // Presses a key while others are down, the way Windows tells the box about it.
    unsafe fn press(settings: &Settings, index: i32, down: &[VIRTUAL_KEY], key: VIRTUAL_KEY) {
        keyboard(down);
        let window = settings.child(KEY + index);
        SendMessageW(window, WM_KEYDOWN, key.into(), 1);
        // Held down, it comes again and again.
        SendMessageW(window, WM_KEYDOWN, key.into(), 1 | 1 << 30);
        SendMessageW(window, WM_KEYUP, key.into(), 1 | 3 << 30);
        keyboard(&[]);
    }

    #[test]
    fn keys_are_chosen_cleared_and_saved() {
        let app = crate::app::test("settings");
        unsafe {
            // Never shown.
            let settings = create(&app).unwrap();
            let problem = || settings.note.borrow().1;
            let all = || settings.chosen.get().map(|key| key.map(Hotkey::text));
            // The programs and the first tool.
            let shown = || <[_; 3]>::try_from(all()[..3].to_vec()).unwrap();
            let shift = [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN];
            assert_eq!(shown(), [None, None, None]);

            press(&settings, 0, &[], VK_F22);
            assert_eq!(shown(), [Some("F22".into()), None, None]);
            assert!(!problem());
            // A letter alone is refused, and what was there stays.
            press(&settings, 0, &[], VK_A);
            assert_eq!(shown(), [Some("F22".into()), None, None]);
            assert!(problem());
            press(&settings, 0, &[], VK_F21);
            assert!(!problem());

            press(&settings, 1, &shift, VK_F21);
            let long = "Ctrl + Alt + Shift + Win + F21";
            assert_eq!(shown(), [Some("F21".into()), Some(long.into()), None]);
            press(&settings, 0, &shift, VK_F21);
            assert_eq!(settings.note.borrow().0, TOGETHER);

            // A tool needs a key of its own, whichever is chosen first.
            press(&settings, 2, &shift, VK_F21);
            assert!(problem() && settings.note.borrow().0.contains("已经给“Claude”用了"));
            assert_eq!(shown()[2], None);
            press(&settings, 2, &shift, VK_F20);
            assert!(!problem());
            press(&settings, 1, &shift, VK_F20);
            assert!(problem() && settings.note.borrow().0.contains("已经给“截屏”用了"));
            assert_eq!(shown()[1].as_deref(), Some(long));
            // The other tools neither.
            let last = COUNT as i32 - 1;
            press(&settings, last, &shift, VK_F20);
            assert!(problem() && settings.note.borrow().0.contains("已经给“截屏”用了"));
            press(&settings, last, &shift, VK_F19);
            assert!(!problem());
            press(&settings, 2, &shift, VK_F19);
            assert!(problem() && settings.note.borrow().0.contains("已经给“提取文字”用了"));
            // The same key once more is no conflict with itself.
            press(&settings, last, &shift, VK_F19);
            assert!(!problem() && all()[last as usize].is_some());
            SendMessageW(settings.window, WM_COMMAND, (CLEAR + last) as usize, 0);
            assert_eq!(all()[3..], [None, None, None]);
            // Windows tells of this key only when it is let go.
            let window = settings.child(KEY + 2);
            SendMessageW(window, WM_KEYUP, VK_SNAPSHOT.into(), 1 | 3 << 30);
            assert!(problem() || shown()[2].as_deref() == Some("Print Screen"));

            // Ctrl alone waits for the key that goes with it.
            keyboard(&[VK_CONTROL]);
            let window = settings.child(KEY);
            SendMessageW(window, WM_KEYDOWN, VK_CONTROL.into(), 1);
            assert_eq!(settings.held.get(), MOD_CONTROL);
            keyboard(&[]);
            SendMessageW(window, WM_KEYUP, VK_CONTROL.into(), 1);
            assert_eq!(settings.held.get(), 0);
            assert_eq!(shown()[0].as_deref(), Some(long));

            SendMessageW(settings.window, WM_COMMAND, CLEAR as usize, 0);
            SendMessageW(settings.window, WM_COMMAND, CLEAR as usize + 2, 0);
            assert_eq!(shown(), [None, Some(long.into()), None]);
            press(&settings, 1, &[], VK_DELETE);
            assert_eq!(shown(), [None, None, None]);

            // Tab, Enter and Esc belong to the window, but not together with Ctrl.
            let code = |key: VIRTUAL_KEY| {
                let message = MSG {
                    wParam: key.into(),
                    ..Default::default()
                };
                let l = &raw const message as LPARAM;
                SendMessageW(settings.child(KEY), WM_GETDLGCODE, key.into(), l)
            };
            assert_eq!([VK_TAB, VK_RETURN, VK_ESCAPE].map(code), [0; 3]);
            assert_eq!(code(VK_LEFT), DLGC_WANTALLKEYS as LRESULT);
            keyboard(&[VK_CONTROL]);
            assert_eq!(code(VK_TAB), DLGC_WANTALLKEYS as LRESULT);

            press(&settings, 1, &shift, VK_F21);
            SendMessageW(settings.window, WM_COMMAND, IDOK as usize, 0);
            assert!(current().is_none());
            assert_eq!(hotkeys::saved()[1].map(Hotkey::text), Some(long.into()));

            // Opened again it shows them, and closing it without saving changes nothing.
            let settings = create(&app).unwrap();
            assert_eq!(settings.chosen.get(), hotkeys::saved());
            press(&settings, 1, &[], VK_BACK);
            SendMessageW(settings.window, WM_COMMAND, IDCANCEL as usize, 0);
            assert!(current().is_none());
            assert!(hotkeys::saved()[1].is_some());
            hotkeys::pause();
        }
        std::fs::remove_dir_all(&app.data).unwrap();
    }

    #[test]
    fn everything_has_its_place() {
        let places: Vec<_> = CHILDREN
            .iter()
            .map(|(.., place)| *place)
            .chain((0..COUNT).map(name_at))
            .chain([ABOUT_AT, NOTE_AT])
            .collect();
        for (index, one) in places.iter().enumerate() {
            assert!(one[0] + one[2] <= SIZE[2] - 14 && one[1] + one[3] <= SIZE[3] - 14);
            for other in &places[index + 1..] {
                let apart =
                    |a: usize| one[a] + one[a + 2] <= other[a] || other[a] + other[a + 2] <= one[a];
                assert!(apart(0) || apart(1), "{one:?} {other:?}");
            }
        }
    }
}
