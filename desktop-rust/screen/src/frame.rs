//! The coloured border around a window that is kept in front, so that it can be told from the others. One program in
//! the background draws all of them; it ends with the last one.

use std::{
    cell::Cell,
    mem::size_of,
    os::windows::process::CommandExt,
    process::Command,
    ptr::{null, null_mut},
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::{LibraryLoader::GetModuleHandleW, Threading::CREATE_NO_WINDOW},
        UI::{Accessibility::*, WindowsAndMessaging::*},
    },
};

use crate::{
    canvas::{grown, height, scaled, shared, width, ACCENT},
    pin::{cloaked, pinned},
    shot::{nearest, screens},
    system,
};

const HOST: *const u16 = w!("DesktopTools.Frames");
const FRAME: *const u16 = w!("DesktopTools.Frame");
const ADD: u32 = WM_APP + 2;
/// Often enough for what Windows does not tell, such as the moves of a window that runs as administrator.
const CALM: u32 = 200;
const MOVING: u32 = 15;

/// Has a frame drawn around a window.
pub fn add(window: HWND) {
    unsafe {
        let host = FindWindowW(HOST, null());
        if !host.is_null() && PostMessageW(host, ADD, window as WPARAM, 0) != 0 {
            return;
        }
    }
    if let Ok(program) = std::env::current_exe() {
        let _ = Command::new(program)
            .args(["frames", &(window as usize).to_string()])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
}

struct Frame {
    target: HWND,
    window: HWND,
    hooks: Vec<HWINEVENTHOOK>,
    /// Where it was drawn last.
    place: Option<RECT>,
}

thread_local! {
    static CHANGED: Cell<bool> = const { Cell::new(false) };
    static ADDED: Cell<HWND> = const { Cell::new(null_mut()) };
}

unsafe extern "system" fn changed(
    _: HWINEVENTHOOK,
    _: u32,
    window: HWND,
    object: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    if !window.is_null() && object == OBJID_WINDOW {
        CHANGED.set(true);
    }
}

unsafe extern "system" fn procedure(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        ADD => ADDED.set(w as HWND),
        WM_TIMER | WM_DISPLAYCHANGE => CHANGED.set(true),
        _ => return DefWindowProcW(window, message, w, l),
    }
    0
}

/// Where the window can be seen, without the invisible edge Windows gives it for the mouse.
pub fn edges(window: HWND) -> RECT {
    let mut place = RECT::default();
    let (to, size) = ((&mut place as *mut RECT).cast(), size_of::<RECT>() as u32);
    unsafe {
        if DwmGetWindowAttribute(window, DWMWA_EXTENDED_FRAME_BOUNDS as u32, to, size) < 0 {
            GetWindowRect(window, &mut place);
        }
    }
    place
}

/// None when there is nothing to put a frame around.
fn bounds(window: HWND) -> Option<RECT> {
    unsafe {
        if IsWindowVisible(window) == 0
            || IsIconic(window) != 0
            || IsZoomed(window) != 0
            || cloaked(window)
        {
            return None;
        }
    }
    let place = edges(window);
    (width(place) > 0 && height(place) > 0).then_some(place)
}

impl Frame {
    unsafe fn new(target: HWND) -> Option<Self> {
        let window = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
            FRAME,
            w!(""),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        if window.is_null() {
            return None;
        }
        SetLayeredWindowAttributes(window, 0, 255, LWA_ALPHA);
        let mut process = 0;
        let thread = GetWindowThreadProcessId(target, &mut process);
        let hooks = [
            (EVENT_OBJECT_DESTROY, EVENT_OBJECT_LOCATIONCHANGE),
            (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
        ]
        .map(|(from, to)| {
            SetWinEventHook(
                from,
                to,
                null_mut(),
                Some(changed),
                process,
                thread,
                WINEVENT_OUTOFCONTEXT,
            )
        });
        Some(Self {
            target,
            window,
            hooks: hooks.into(),
            place: None,
        })
    }

    /// Moves it to where its window is now. True when that has changed.
    unsafe fn follow(&mut self) -> bool {
        let screens = screens();
        let place = bounds(self.target).filter(|&place| {
            // One that fills a screen has no room for a frame.
            !screens.iter().any(|screen| {
                let both = shared(screen.area, place);
                width(both) == width(screen.area) && height(both) == height(screen.area)
            })
        });
        let Some(place) = place else {
            ShowWindow(self.window, SW_HIDE);
            return self.place.take().is_some();
        };
        let middle = POINT {
            x: (place.left + place.right) / 2,
            y: (place.top + place.bottom) / 2,
        };
        let thick = scaled(3, nearest(&screens, middle).scale);
        let around = grown(place, thick);
        let (wide, high) = (width(around), height(around));
        let before = self.place.replace(place);
        if before
            .is_none_or(|before| width(before) != width(place) || height(before) != height(place))
        {
            let ring = CreateRectRgn(0, 0, wide, high);
            let inside = CreateRectRgn(thick, thick, wide - thick, high - thick);
            CombineRgn(ring, ring, inside, RGN_DIFF);
            DeleteObject(inside);
            SetWindowRgn(self.window, ring, 1);
        }
        // Just behind the window, or its menus would be under the frame.
        SetWindowPos(
            self.window,
            self.target,
            around.left,
            around.top,
            wide,
            high,
            SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER,
        );
        before.is_none_or(|before| !same(before, place))
    }
}

fn same(one: RECT, other: RECT) -> bool {
    (one.left, one.top, one.right, one.bottom) == (other.left, other.top, other.right, other.bottom)
}

impl Drop for Frame {
    fn drop(&mut self) {
        unsafe {
            for &hook in &self.hooks {
                UnhookWinEvent(hook);
            }
            DestroyWindow(self.window);
        }
    }
}

/// Draws frames until no window that has one is kept in front.
pub fn run(first: HWND) {
    unsafe {
        let program = GetModuleHandleW(null());
        // Blue, Green, Red
        let color = ACCENT >> 16 | ACCENT & 0xFF00 | (ACCENT & 0xFF) << 16;
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(DefWindowProcW),
            hInstance: program,
            hbrBackground: CreateSolidBrush(color),
            lpszClassName: FRAME,
            ..Default::default()
        });
        system::class(HOST, Some(procedure), IDC_ARROW);
        let host = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            HOST,
            w!(""),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            program,
            null(),
        );
        let mut frames: Vec<Frame> = Vec::new();
        ADDED.set(first);
        let mut speed = 0;
        loop {
            let added = ADDED.replace(null_mut());
            if !added.is_null() && !frames.iter().any(|frame| frame.target == added) {
                frames.extend(Frame::new(added));
                CHANGED.set(true);
            }
            if CHANGED.replace(false) {
                frames.retain(|frame| IsWindow(frame.target) != 0 && pinned(frame.target));
                if frames.is_empty() {
                    DestroyWindow(host);
                    return;
                }
                let mut moved = false;
                for frame in &mut frames {
                    moved |= frame.follow();
                }
                let wanted = if moved { MOVING } else { CALM };
                if wanted != speed {
                    speed = wanted;
                    SetTimer(host, 1, wanted, None);
                }
            }
            let mut message = MSG::default();
            if GetMessageW(&mut message, null_mut(), 0, 0) <= 0 {
                return;
            }
            DispatchMessageW(&message);
        }
    }
}
