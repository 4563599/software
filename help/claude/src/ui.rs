mod layout;
mod paint;
mod panel;
#[cfg(test)]
mod tests;

use crate::{
    audit::{NAMES, OPTIONAL, Status},
    desktop::{discover, ensure_closed, legacy_status, wide},
    profiles::{Slot, Store, View},
};
use layout::{Area, Layout};
use panel::{Page, SCREEN, Screen};
use std::{
    cell::{Cell, RefCell},
    io::{self, Error},
    ptr::{null, null_mut},
    sync::OnceLock,
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::{DRAWITEMSTRUCT, ODS_DISABLED, ODS_FOCUS, ODS_SELECTED, WM_MOUSELEAVE},
            HiDpi::*,
            Input::KeyboardAndMouse::{EnableWindow, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent},
            Shell::{DefSubclassProc, SetWindowSubclass},
            WindowsAndMessaging::*,
        },
    },
    core::w,
};

const SLOT: usize = 101;
const HISTORY: usize = 110;
const REFRESH: usize = 111;
const RECOVER: usize = 112;
const CHECK: usize = 113;
const HOME: usize = 114;
const TOOLS: usize = 115;
const SETTINGS: usize = 116;
const START: usize = 117;
const SAVE: usize = 118;
const CANCEL: usize = 119;
const DOWNGRADE: usize = 120;
const DEFAULTS: usize = 121;
const FIX: usize = 122;
const CLIENT: usize = 123;
const EXPORT: usize = 124;
const DEVICE: usize = 125;
const CLI: usize = 126;
const LOGGING: usize = 127;
const UPDATE: usize = 128;
const BACKUP: usize = 129;
const RESTORE: usize = 130;
const PROXY: usize = 131;
const REGION: usize = 132;
const WATCH: usize = 133;
const PREVIOUS: usize = 134;
const NEXT: usize = 135;
const BACK: usize = 136;
const DETAIL_TEXT: usize = 137;
const IP_EDIT: usize = 138;
const IP_READ: usize = 139;
const IP_BIND: usize = 140;
const IP_CLEAR: usize = 141;
const RESULT: usize = 150;
const FIRST: usize = 200;
const MIN: (i32, i32) = (736, 556);
const IDEAL: (i32, i32) = (1100, 836);
const STYLE: u32 = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;
const APP_NAME: windows_sys::core::PCWSTR = w!("claude 助手");

fn app_icon() -> HICON {
    const PNG: &[u8] = include_bytes!("../assets/claude-assistant.png");
    #[repr(align(4))]
    struct Aligned([u8; PNG.len()]);
    static IMAGE: Aligned = Aligned(*include_bytes!("../assets/claude-assistant.png"));
    static ICON: OnceLock<usize> = OnceLock::new();
    *ICON.get_or_init(|| unsafe {
        CreateIconFromResourceEx(IMAGE.0.as_ptr(), PNG.len() as u32, 1, 0x00030000, 64, 64, 0)
            as usize
    }) as HICON
}

thread_local! {
    static DPI:Cell<i32>=const{Cell::new(96)};
    static SIZE:Cell<Layout>=Cell::new(Layout::new(IDEAL.0,IDEAL.1));
    static HOVER:Cell<usize>=const{Cell::new(0)};
}
fn px(n: i32) -> i32 {
    (n * DPI.get() + 48) / 96
}
fn logical(px: i32) -> i32 {
    (px * 96 + DPI.get() / 2) / DPI.get()
}
fn message(hwnd: HWND, text: &str, style: MESSAGEBOX_STYLE) -> i32 {
    unsafe { MessageBoxW(hwnd, wide(text).as_ptr(), APP_NAME, style) }
}
fn confirm_recover(hwnd: HWND, store: Store, view: View) -> io::Result<()> {
    let question =
        "检查中断记录并恢复？\n\n若资料尚未就位，将放回原目录；若已就位，只清除完成记录。";
    if !view.recovery
        || message(hwnd, question, MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION) != IDYES
    {
        return Ok(());
    }
    if discover()? != store {
        return Err(Error::other("客户端路径已改变，请刷新"));
    }
    store.recover(&view, ensure_closed)
}

fn ids() -> impl Iterator<Item = usize> {
    [
        HOME,
        TOOLS,
        SETTINGS,
        REFRESH,
        FIX,
        UPDATE,
        BACKUP,
        RESTORE,
        PROXY,
        REGION,
        WATCH,
        RECOVER,
        START,
        CANCEL,
        SAVE,
        SLOT,
        SLOT + 1,
        SLOT + 2,
        SLOT + 3,
        PREVIOUS,
        NEXT,
        BACK,
        DETAIL_TEXT,
        IP_EDIT,
        IP_READ,
        IP_BIND,
        IP_CLEAR,
    ]
    .into_iter()
    .chain(FIRST..FIRST + NAMES.len())
    .chain(RESULT..RESULT + NAMES.len())
    .chain([
        CHECK, HISTORY, DOWNGRADE, DEFAULTS, CLIENT, EXPORT, DEVICE, CLI, LOGGING,
    ])
}

fn redraw(hwnd: HWND) {
    let layout = SIZE.get();
    let controls = SCREEN.with_borrow(|s| layout.controls(s));
    // Do not hold a screen borrow while native controls dispatch synchronous events.
    unsafe {
        for id in ids() {
            let child = GetDlgItem(hwnd, id as i32);
            if child.is_null() {
                continue;
            }
            let Some(c) = controls.iter().find(|c| c.id == id) else {
                ShowWindow(child, SW_HIDE);
                continue;
            };
            let rc = c.area.rect();
            SetWindowPos(
                child,
                null_mut(),
                rc.left,
                rc.top,
                rc.right - rc.left,
                rc.bottom - rc.top,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            EnableWindow(child, c.enabled as i32);
            if id == IP_EDIT {
                continue;
            }
            // Periodic guard updates must not interrupt text selection or scrolling.
            let title = wide(&c.caption);
            if id == DETAIL_TEXT {
                let mut current = vec![0; GetWindowTextLengthW(child) as usize + 1];
                GetWindowTextW(child, current.as_mut_ptr(), current.len() as i32);
                if current == title {
                    continue;
                }
            }
            SetWindowTextW(child, title.as_ptr());
            InvalidateRect(child, null(), 0);
        }
        InvalidateRect(hwnd, null(), 0);
    }
}

unsafe extern "system" fn button_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    id: usize,
    _data: usize,
) -> LRESULT {
    unsafe {
        match msg {
            WM_SETCURSOR => {
                SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                return 1;
            }
            WM_MOUSEMOVE if HOVER.get() != id => {
                HOVER.set(id);
                let mut track = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut track);
                InvalidateRect(hwnd, null(), 0);
            }
            WM_MOUSELEAVE | WM_SHOWWINDOW => {
                if HOVER.get() == id {
                    HOVER.set(0);
                }
                InvalidateRect(hwnd, null(), 0);
            }
            _ => {}
        }
        DefSubclassProc(hwnd, msg, wp, lp)
    }
}

fn frame(w: i32, h: i32) -> (i32, i32) {
    let mut rect = Area(0, 0, w, h).rect();
    unsafe {
        AdjustWindowRect(&mut rect, STYLE, 0);
    }
    (rect.right - rect.left, rect.bottom - rect.top)
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_COMMAND if lp != 0 && wp >> 16 == 0 => {
                let id = wp & 0xffff;
                if let Err(e) = panel::action(hwnd, id) {
                    message(hwnd, &e.to_string(), MB_ICONWARNING);
                }
                redraw(hwnd);
            }
            WM_GETMINMAXINFO if lp != 0 => {
                let (w, h) = frame(MIN.0, MIN.1);
                (*(lp as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: w, y: h };
            }
            WM_SIZE if wp != SIZE_MINIMIZED as usize => {
                let mut rc = RECT::default();
                GetClientRect(hwnd, &mut rc);
                SIZE.set(Layout::new(logical(rc.right), logical(rc.bottom)));
                redraw(hwnd);
            }
            WM_TIMER if wp == panel::TIMER => panel::poll(hwnd),
            WM_TIMER if wp == panel::MONITOR => panel::monitor(hwnd),
            WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC
                if matches!(GetDlgCtrlID(lp as HWND) as usize, DETAIL_TEXT | IP_EDIT) =>
            {
                return paint::detail_colors(wp as HDC) as LRESULT;
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut ps);
                let mut rc = RECT::default();
                GetClientRect(hwnd, &mut rc);
                paint::buffer(dc, rc, |dc| {
                    SCREEN.with_borrow(|s| paint::background(dc, SIZE.get(), s))
                });
                EndPaint(hwnd, &ps);
            }
            WM_DRAWITEM if lp != 0 => {
                let item = &*(lp as *const DRAWITEMSTRUCT);
                let id = item.CtlID as usize;
                paint::buffer(item.hDC, item.rcItem, |dc| {
                    SCREEN.with_borrow(|s| {
                        paint::button(
                            dc,
                            SIZE.get(),
                            s,
                            id,
                            item.rcItem,
                            item.itemState,
                            HOVER.get() == id,
                        );
                    })
                });
                return 1;
            }
            WM_CLOSE if SCREEN.with_borrow(Screen::busy) => {
                message(hwnd, "操作尚未结束，请完成后再退出。", MB_ICONINFORMATION);
            }
            WM_DESTROY => {
                for id in [DETAIL_TEXT, IP_EDIT] {
                    let child = GetDlgItem(hwnd, id as i32);
                    if !child.is_null() {
                        let font = SendMessageW(child, WM_GETFONT, 0, 0);
                        SendMessageW(child, WM_SETFONT, 0, 0);
                        if font != 0 {
                            DeleteObject(font as HGDIOBJ);
                        }
                    }
                }
                panel::stop_guard(hwnd);
                PostQuitMessage(0);
            }
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
        0
    }
}

fn window() -> io::Result<HWND> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_SYSTEM_AWARE);
        let mut work = RECT::default();
        if SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut work as *mut RECT).cast(), 0) == 0 {
            return Err(Error::last_os_error());
        }
        let ww = work.right - work.left;
        let wh = work.bottom - work.top;
        DPI.set(
            (GetDpiForSystem() as i32)
                .min((ww - 24) * 96 / MIN.0)
                .min((wh - 66) * 96 / MIN.1)
                .max(72),
        );
        let instance = GetModuleHandleW(null());
        let class = WNDCLASSW {
            hInstance: instance,
            lpszClassName: w!("ClaudeHelp.ProfileWindow"),
            lpfnWndProc: Some(procedure),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hIcon: app_icon(),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(Error::last_os_error());
        }
        let min = frame(MIN.0, MIN.1);
        let ideal = frame(IDEAL.0, IDEAL.1);
        let (w, h) = (
            ideal.0.min(ww - 20).max(min.0),
            ideal.1.min(wh - 16).max(min.1),
        );
        let hwnd = CreateWindowExW(
            0,
            class.lpszClassName,
            APP_NAME,
            STYLE,
            work.left + (ww - w) / 2,
            work.top + (wh - h) / 2,
            w,
            h,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            return Err(Error::last_os_error());
        }
        let dark = 1u32;
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            (&dark as *const u32).cast(),
            4,
        );
        for id in ids() {
            let (class_name, style) = if id == IP_EDIT {
                (w!("EDIT"), ES_AUTOHSCROLL as u32)
            } else if id == DETAIL_TEXT {
                (
                    w!("EDIT"),
                    WS_VSCROLL | (ES_READONLY | ES_MULTILINE | ES_AUTOVSCROLL) as u32,
                )
            } else {
                (w!("BUTTON"), BS_OWNERDRAW as u32)
            };
            let button = CreateWindowExW(
                0,
                class_name,
                w!(""),
                WS_CHILD | WS_TABSTOP | style,
                0,
                0,
                0,
                0,
                hwnd,
                id as HMENU,
                instance,
                null(),
            );
            if button.is_null() {
                return Err(Error::last_os_error());
            }
            if matches!(id, DETAIL_TEXT | IP_EDIT) {
                let font = paint::detail_font();
                SendMessageW(button, WM_SETFONT, font as WPARAM, 0);
                if id == IP_EDIT {
                    SendMessageW(
                        button,
                        windows_sys::Win32::UI::Controls::EM_SETLIMITTEXT,
                        64,
                        0,
                    );
                }
            } else {
                SetWindowSubclass(button, Some(button_proc), id, 0);
            }
        }
        let mut rc = RECT::default();
        GetClientRect(hwnd, &mut rc);
        SIZE.set(Layout::new(logical(rc.right), logical(rc.bottom)));
        redraw(hwnd);
        Ok(hwnd)
    }
}

pub fn run() {
    SCREEN.with_borrow_mut(Screen::refresh);
    let hwnd = match window() {
        Ok(h) => h,
        Err(e) => {
            message(null_mut(), &e.to_string(), MB_ICONERROR);
            return;
        }
    };
    unsafe {
        if let Err(e) = panel::start_guard(hwnd) {
            message(
                hwnd,
                &format!("无法启动网络守护，切换器将退出：{e}"),
                MB_ICONERROR,
            );
            DestroyWindow(hwnd);
            return;
        }
        ShowWindow(hwnd, SW_SHOW);
        // Only the interactive window starts checks. The logon guard never launches apps.
        if let Err(e) = panel::refresh_checks(hwnd) {
            message(hwnd, &format!("无法开始环境检测：{e}"), MB_ICONWARNING);
        }
        redraw(hwnd);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if IsDialogMessageW(hwnd, &msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}
