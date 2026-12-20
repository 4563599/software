// Keep the original T Notes close-button gesture. The UI thread verifies the
// browser profile. The hook does no file access, enumeration or IPC.
use std::{
    cell::Cell,
    mem::size_of,
    ptr::null_mut,
    sync::atomic::{AtomicPtr, Ordering},
    thread,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Dwm::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

static NOTES: AtomicPtr<std::ffi::c_void> = AtomicPtr::new(null_mut());
thread_local!(static SWALLOW:Cell<bool>=const{Cell::new(false)});

pub fn target(window: HWND) {
    NOTES.store(window, Ordering::Relaxed);
}

unsafe fn close_at(window: HWND, point: POINT) -> bool {
    if window.is_null() || GetAncestor(WindowFromPoint(point), GA_ROOT) != window {
        return false;
    }
    let mut title = [0u16; 64];
    let n = GetWindowTextW(window, title.as_mut_ptr(), 64);
    if !title[..n as usize]
        .iter()
        .copied()
        .eq("T Notes v4".encode_utf16())
    {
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
            let window = NOTES.load(Ordering::Relaxed);
            if !window.is_null()
                && GetAsyncKeyState(VK_SHIFT as i32) >= 0
                && close_at(window, (*(data as *const MSLLHOOKSTRUCT)).pt)
            {
                SWALLOW.set(true);
                ShowWindowAsync(window, SW_MINIMIZE);
                return 1;
            }
        } else if msg == WM_LBUTTONUP as usize && SWALLOW.replace(false) {
            return 1;
        }
    }
    CallNextHookEx(null_mut(), code, msg, data)
}

pub fn start() {
    thread::spawn(|| unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let hook = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), GetModuleHandleW(null_mut()), 0);
        if !hook.is_null() {
            let mut message = MSG::default();
            while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {}
            UnhookWindowsHookEx(hook);
        }
    });
}
