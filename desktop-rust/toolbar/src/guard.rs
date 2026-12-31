// Keep the original T Notes close-button gesture. The UI thread verifies the
// browser profile. The hook does no file access, enumeration or IPC.
use std::{
    cell::Cell,
    mem::size_of,
    ptr::null_mut,
    sync::atomic::{AtomicPtr, AtomicU32, Ordering::SeqCst},
    thread,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Dwm::*,
    System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentThreadId},
    UI::{Accessibility::*, HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

static NOTES: AtomicPtr<std::ffi::c_void> = AtomicPtr::new(null_mut());
static HOOK: AtomicPtr<std::ffi::c_void> = AtomicPtr::new(null_mut());
static THREAD: AtomicU32 = AtomicU32::new(0);
const UPDATE: u32 = WM_APP + 1;
thread_local!(static SWALLOW:Cell<bool>=const{Cell::new(false)});

/// The T Notes window, or null while it is closed.
pub fn target(window: HWND) {
    if NOTES.swap(window, SeqCst) != window {
        update();
    }
}

fn update() {
    let thread = THREAD.load(SeqCst);
    if thread != 0 {
        unsafe { PostThreadMessageW(thread, UPDATE, 0, 0) };
    }
}

unsafe fn close_at(window: HWND, point: POINT) -> bool {
    if window.is_null() || GetAncestor(WindowFromPoint(point), GA_ROOT) != window {
        return false;
    }
    let mut title = [0u16; 64];
    let n = GetWindowTextW(window, title.as_mut_ptr(), 64);
    // Something not saved is noted behind the name.
    if !String::from_utf16_lossy(&title[..n as usize]).starts_with("T Notes v4") {
        return false;
    }
    let mut rect = RECT::default();
    if DwmGetWindowAttribute(
        window,
        DWMWA_EXTENDED_FRAME_BOUNDS as u32,
        (&mut rect as *mut RECT).cast(),
        size_of::<RECT>() as u32,
    ) != 0
        && GetWindowRect(window, &mut rect) == 0
    {
        return false;
    }
    let dpi = GetDpiForWindow(window) as i32;
    let dpi = if dpi == 0 { 96 } else { dpi };
    point.x >= rect.right - (46 * dpi + 48) / 96
        && point.x < rect.right
        && point.y >= rect.top
        && point.y < rect.top + (32 * dpi + 48) / 96
}

unsafe extern "system" fn mouse(code: i32, msg: WPARAM, data: LPARAM) -> LRESULT {
    if code >= 0 {
        if msg == WM_LBUTTONDOWN as usize {
            let window = NOTES.load(SeqCst);
            if !window.is_null()
                && GetAsyncKeyState(VK_SHIFT as i32) >= 0
                && close_at(window, (*(data as *const MSLLHOOKSTRUCT)).pt)
            {
                SWALLOW.set(true);
                ShowWindowAsync(window, SW_MINIMIZE);
                return 1;
            }
        } else if msg == WM_LBUTTONUP as usize && SWALLOW.replace(false) {
            update();
            return 1;
        }
    }
    CallNextHookEx(null_mut(), code, msg, data)
}

// Every mouse movement in Windows waits for a global hook, so it is installed only while the
// T Notes window can be clicked. The button that was swallowed is still released through it.
unsafe fn arm() {
    let window = NOTES.load(SeqCst);
    let wanted = !window.is_null() && (IsIconic(window) == 0 || SWALLOW.get());
    let hook = HOOK.load(SeqCst);
    if wanted && hook.is_null() {
        let module = GetModuleHandleW(null_mut());
        let hook = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), module, 0);
        HOOK.store(hook, SeqCst);
    } else if !wanted && !hook.is_null() {
        UnhookWindowsHookEx(hook);
        HOOK.store(null_mut(), SeqCst);
    }
}

unsafe extern "system" fn minimized(
    _: HWINEVENTHOOK,
    _: u32,
    window: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    if window == NOTES.load(SeqCst) {
        arm();
    }
}

pub fn start() {
    thread::spawn(|| unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let mut message = MSG::default();
        // Creates the message queue before other threads may post to it.
        PeekMessageW(&mut message, null_mut(), 0, 0, PM_NOREMOVE);
        THREAD.store(GetCurrentThreadId(), SeqCst);
        let mut events: HWINEVENTHOOK = null_mut();
        let mut watched = 0;
        loop {
            let window = NOTES.load(SeqCst);
            let mut process = 0;
            if !window.is_null() {
                GetWindowThreadProcessId(window, &mut process);
            }
            if process != watched {
                if !events.is_null() {
                    UnhookWinEvent(events);
                    events = null_mut();
                }
                if process != 0 {
                    events = SetWinEventHook(
                        EVENT_SYSTEM_MINIMIZESTART,
                        EVENT_SYSTEM_MINIMIZEEND,
                        null_mut(),
                        Some(minimized),
                        process,
                        0,
                        WINEVENT_OUTOFCONTEXT,
                    );
                }
                watched = process;
            }
            arm();
            // Hook and event callbacks run inside GetMessage.
            if GetMessageW(&mut message, null_mut(), 0, 0) <= 0 {
                break;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};
    use windows_sys::core::w;

    // Handles the window's own messages until the hook is there, or gone.
    unsafe fn hooked(expected: bool) -> bool {
        let start = Instant::now();
        while HOOK.load(SeqCst).is_null() == expected {
            if start.elapsed() > Duration::from_secs(5) {
                return false;
            }
            let mut message = MSG::default();
            while PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&message);
            }
            thread::sleep(Duration::from_millis(10));
        }
        true
    }

    #[test]
    fn hook_exists_only_while_the_window_can_be_clicked() {
        unsafe {
            // Off screen and never activated.
            let window = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("STATIC"),
                w!("guard test"),
                WS_POPUP | WS_MINIMIZEBOX | WS_SYSMENU,
                -9000,
                -9000,
                50,
                50,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null_mut()),
                null_mut(),
            );
            assert!(!window.is_null());
            ShowWindow(window, SW_SHOWNOACTIVATE);
            start();
            thread::sleep(Duration::from_millis(100));
            assert!(HOOK.load(SeqCst).is_null());
            target(window);
            assert!(hooked(true), "not installed for a visible window");
            ShowWindow(window, SW_SHOWMINNOACTIVE);
            assert!(hooked(false), "kept for a minimized window");
            ShowWindow(window, SW_SHOWNOACTIVATE);
            assert!(hooked(true), "not installed again after restoring");
            target(null_mut());
            assert!(hooked(false), "kept without a window");
            DestroyWindow(window);
        }
    }
}
