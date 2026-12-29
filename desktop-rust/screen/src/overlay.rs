//! The window over all screens in which a tool works. It shows the picture taken before, so nothing moves under the
//! cursor, and what the tool draws on it.

use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    ptr::{null, null_mut},
};
use windows_sys::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

use crate::{
    canvas::{height, reference, same, shared, width, Canvas, Color},
    shot::{everything, Shot},
    system,
};

/// Sent by a tool to its own window when work in the background is done.
pub const WAKE: u32 = WM_APP + 1;

#[derive(Clone, Copy)]
pub enum Input {
    Move,
    Press,
    Release,
    /// The wheel, away from the user or towards.
    Wheel(bool),
    /// The place is meant, by the keyboard.
    Enter,
    Key(u16),
    Wake,
}

#[derive(Debug, PartialEq)]
pub enum Next {
    Stay,
    Done,
    /// The user has had enough.
    Leave,
}

pub trait Tool {
    /// Right before the picture is taken.
    fn before(&mut self) {}
    /// Before anything else, with the picture it works on.
    fn begin(&mut self, _shot: &Shot) {}
    fn input(&mut self, at: POINT, input: Input, shot: &Shot, window: HWND) -> Next;
    /// What it draws on at the moment. These areas are drawn again when something has changed.
    fn areas(&self, shot: &Shot) -> Vec<RECT>;
    /// Draws the picture and what belongs on it, as far as the canvas is not clipped.
    fn draw(&self, canvas: &mut Canvas, shot: &Shot);
    /// Whether the cursor is on something to click.
    fn button(&self) -> bool {
        false
    }
    fn shape(&self) -> PCWSTR {
        if self.button() {
            IDC_HAND
        } else {
            IDC_CROSS
        }
    }
    /// Esc, or else the right button.
    fn back(&mut self, _escape: bool, _shot: &Shot, _window: HWND) -> Next {
        Next::Leave
    }
}

thread_local! {
    /// The colour of what is typed in a field on the overlay.
    pub static INK: Cell<Color> = const { Cell::new(0) };
}

thread_local!(static EVENTS: RefCell<VecDeque<(u32, WPARAM, LPARAM)>> = RefCell::default());

unsafe extern "system" fn procedure(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_PAINT => {
            ValidateRect(window, null());
        }
        WM_ERASEBKGND | WM_SETCURSOR => return 1,
        WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONUP | WM_MOUSEWHEEL
        | WM_KEYDOWN | WM_HOTKEY | WM_CLOSE | WM_DISPLAYCHANGE | WAKE => {}
        WM_COMMAND if (w >> 16) as u32 == EN_CHANGE => {
            EVENTS.with_borrow_mut(|events| events.push_back((WAKE, 0, 0)));
            return 0;
        }
        WM_CTLCOLOREDIT => {
            SetTextColor(w as HDC, reference(INK.get()));
            return GetStockObject(WHITE_BRUSH) as LRESULT;
        }
        _ => return DefWindowProcW(window, message, w, l),
    }
    EVENTS.with_borrow_mut(|events| events.push_back((message, w, l)));
    0
}

/// Lets Esc reach the overlay whatever has the keyboard, or gives the key back.
pub fn escape(window: HWND, on: bool) {
    unsafe {
        if on {
            RegisterHotKey(window, 1, 0, VK_ESCAPE as u32);
        } else {
            UnregisterHotKey(window, 1);
        }
    }
}

pub struct Overlay {
    window: HWND,
    /// Only one at a time, or the second would show a picture of the first.
    only: HANDLE,
}

impl Overlay {
    /// Takes the keyboard at once but cannot be seen yet: when the windows of the dev tools go away, Windows then does
    /// not bring another program to the front, which would change what the screen shows.
    pub fn open() -> Option<Self> {
        let all = everything();
        unsafe {
            let only = CreateMutexW(null(), 1, w!("Local\\DesktopTools.Overlay"));
            if GetLastError() == ERROR_ALREADY_EXISTS {
                CloseHandle(only);
                return None;
            }
            system::class(w!("DesktopTools.Overlay"), Some(procedure), IDC_CROSS);
            let window = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                w!("DesktopTools.Overlay"),
                w!("桌面小工具"),
                WS_POPUP | WS_CLIPCHILDREN,
                all.left,
                all.top,
                width(all),
                height(all),
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            if window.is_null() {
                CloseHandle(only);
                return None;
            }
            SetLayeredWindowAttributes(window, 0, 0, LWA_ALPHA);
            ShowWindow(window, SW_SHOW);
            SetForegroundWindow(window);
            // Esc works even when a program that runs as administrator keeps the keyboard.
            escape(window, true);
            Some(Self { window, only })
        }
    }

    /// Until the tool is done, or false when the user has left it.
    pub fn run(&self, shot: &Shot, tool: &mut dyn Tool) -> bool {
        let window = self.window;
        let Some(mut canvas) = Canvas::new(shot.image.width, shot.image.height) else {
            return false;
        };
        let whole = canvas.whole();
        let mut at = POINT::default();
        unsafe { GetCursorPos(&mut at) };
        at = shot.clamp(POINT {
            x: at.x - shot.origin.x,
            y: at.y - shot.origin.y,
        });
        tool.begin(shot);
        tool.input(at, Input::Move, shot, window);
        draw(window, &mut canvas, shot, tool, &[whole]);
        unsafe {
            SetLayeredWindowAttributes(window, 0, 255, LWA_ALPHA);
            SetForegroundWindow(window);
        }
        cursor(tool);
        loop {
            let mut message = MSG::default();
            unsafe {
                if GetMessageW(&mut message, null_mut(), 0, 0) <= 0 {
                    return false;
                }
                if message.hwnd != window && message.message == WM_KEYDOWN {
                    // For a field on the overlay, which itself has no use for Esc.
                    if message.wParam == VK_ESCAPE as usize {
                        message.hwnd = window;
                    }
                    TranslateMessage(&message);
                }
                DispatchMessageW(&message);
            }
            while let Some((message, w, l)) = EVENTS.with_borrow_mut(|events| events.pop_front()) {
                if matches!(message, WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP) {
                    at = shot.clamp(POINT {
                        x: l as i16 as i32,
                        y: (l >> 16) as i16 as i32,
                    });
                }
                let mut areas = tool.areas(shot);
                let back = match message {
                    WM_RBUTTONUP => Some(false),
                    WM_HOTKEY => Some(true),
                    WM_KEYDOWN if w == VK_ESCAPE as usize => Some(true),
                    _ => None,
                };
                let input = match message {
                    _ if back.is_some() => Input::Move,
                    WM_PAINT => {
                        draw(window, &mut canvas, shot, tool, &[whole]);
                        continue;
                    }
                    WM_MOUSEMOVE => Input::Move,
                    WM_LBUTTONDOWN => {
                        unsafe { SetCapture(window) };
                        Input::Press
                    }
                    WM_LBUTTONUP => {
                        unsafe { ReleaseCapture() };
                        Input::Release
                    }
                    WM_MOUSEWHEEL => Input::Wheel((w >> 16) as i16 > 0),
                    WAKE => Input::Wake,
                    WM_KEYDOWN => match w as u16 {
                        VK_LEFT => {
                            nudge(-1, 0);
                            continue;
                        }
                        VK_RIGHT => {
                            nudge(1, 0);
                            continue;
                        }
                        VK_UP => {
                            nudge(0, -1);
                            continue;
                        }
                        VK_DOWN => {
                            nudge(0, 1);
                            continue;
                        }
                        VK_RETURN | VK_SPACE => Input::Enter,
                        key => Input::Key(key),
                    },
                    // Closed, or the screens are no longer the same.
                    _ => return false,
                };
                let next = match back {
                    Some(escape) => tool.back(escape, shot, window),
                    None => tool.input(at, input, shot, window),
                };
                areas.extend(tool.areas(shot));
                draw(window, &mut canvas, shot, tool, &areas);
                cursor(tool);
                if next != Next::Stay {
                    return next == Next::Done;
                }
            }
        }
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.window);
            CloseHandle(self.only);
        }
        EVENTS.take();
    }
}

fn draw(window: HWND, canvas: &mut Canvas, shot: &Shot, tool: &dyn Tool, areas: &[RECT]) {
    let whole = canvas.whole();
    unsafe {
        let screen = GetDC(window);
        for (index, &area) in areas.iter().enumerate() {
            let part = shared(area, whole);
            // What has not moved is there twice.
            let done = areas[..index].iter().any(|&other| same(other, area));
            if !done && width(part) > 0 && height(part) > 0 {
                canvas.clip(part);
                tool.draw(canvas, shot);
                canvas.show(screen, part);
            }
        }
        ReleaseDC(window, screen);
    }
}

fn cursor(tool: &dyn Tool) {
    unsafe { SetCursor(LoadCursorW(null_mut(), tool.shape())) };
}

/// The arrow keys move the cursor by one point, ten with Shift.
fn nudge(x: i32, y: i32) {
    unsafe {
        let step = if GetKeyState(VK_SHIFT as i32) < 0 {
            10
        } else {
            1
        };
        let mut at = POINT::default();
        if GetCursorPos(&mut at) != 0 {
            SetCursorPos(at.x + x * step, at.y + y * step);
        }
    }
}
