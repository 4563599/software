//! Window-only fixture for toolbar/tests/recent.py. No network, profiles or guard.
#![windows_subsystem = "windows"]

use std::ptr::{null, null_mut};
use windows_sys::{
    core::w,
    Win32::{System::LibraryLoader::GetModuleHandleW, UI::WindowsAndMessaging::*},
};

fn main() {
    if std::env::var_os("DESKTOP_RUST_TEST_ROOT").is_none() {
        return;
    }
    unsafe {
        let class = WNDCLASSW {
            hInstance: GetModuleHandleW(null()),
            lpfnWndProc: Some(DefWindowProcW),
            lpszClassName: w!("ClaudeHelp.ProfileWindow.Test"),
            ..Default::default()
        };
        assert_ne!(RegisterClassW(&class), 0);
        let window = CreateWindowExW(
            0,
            class.lpszClassName,
            w!("Assistant fixture"),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            50,
            50,
            360,
            240,
            null_mut(),
            null_mut(),
            class.hInstance,
            null(),
        );
        assert!(!window.is_null());
        let mut msg = MSG::default();
        while IsWindow(window) != 0 && GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            DispatchMessageW(&msg);
        }
    }
}
