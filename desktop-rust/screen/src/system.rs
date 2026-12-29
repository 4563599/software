//! What several of the tools need from Windows: its kind of text, the clipboard, the windows of the dev tools, and
//! administrator rights.

use std::{
    cell::RefCell,
    mem::{size_of, take},
    path::PathBuf,
    ptr::{null, null_mut},
    thread,
    time::{Duration, Instant},
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::Dwm::*,
        System::{DataExchange::*, LibraryLoader::GetModuleHandleW, Memory::*, Threading::*},
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};

/// Text on the clipboard.
const TEXT: u32 = 13;

thread_local!(pub static COPIED: RefCell<String> = const { RefCell::new(String::new()) });

/// Named by the test that runs this program out of sight: the picture to take for the screen comes from there, and what
/// is copied goes there.
pub fn test_folder() -> Option<PathBuf> {
    std::env::var_os("DESKTOP_SCREEN_TEST").map(PathBuf::from)
}

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// The text in a buffer that Windows has filled, up to its zero.
pub fn text(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|&unit| unit == 0);
    String::from_utf16_lossy(&buffer[..end.unwrap_or(buffer.len())])
}

pub fn title(window: HWND) -> String {
    let mut buffer = [0u16; 256];
    unsafe { GetWindowTextW(window, buffer.as_mut_ptr(), buffer.len() as i32) };
    text(&buffer)
}

/// A window class; registering it again does no harm.
pub fn class(name: *const u16, procedure: WNDPROC, cursor: *const u16) {
    unsafe {
        RegisterClassW(&WNDCLASSW {
            style: 0,
            lpfnWndProc: procedure,
            hInstance: GetModuleHandleW(null()),
            hCursor: LoadCursorW(null_mut(), cursor),
            lpszClassName: name,
            ..Default::default()
        });
    }
}

pub fn problem(text: &str) {
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(text).as_ptr(),
            w!("桌面小工具"),
            MB_ICONWARNING | MB_SETFOREGROUND | MB_TOPMOST,
        );
    }
}

/// Puts text on the clipboard, which another program may be holding for a moment.
pub fn copy(owner: HWND, text: &str) -> bool {
    // Tests must leave the clipboard of whoever runs them alone.
    if cfg!(test) {
        COPIED.set(text.to_owned());
        return true;
    }
    if let Some(folder) = test_folder() {
        return std::fs::write(folder.join("copied.txt"), text).is_ok();
    }
    let text = wide(&text.replace("\r\n", "\n").replace('\n', "\r\n"));
    let bytes = text.into_iter().flat_map(u16::to_le_bytes).collect();
    put(owner, &[(TEXT, bytes)])
}

/// Puts something on the clipboard, in every form another program may ask for. The first one has to be there.
pub fn put(owner: HWND, formats: &[(u32, Vec<u8>)]) -> bool {
    unsafe {
        let mut tries = 0;
        while OpenClipboard(owner) == 0 {
            tries += 1;
            if tries == 25 {
                return false;
            }
            thread::sleep(Duration::from_millis(20));
        }
        EmptyClipboard();
        let mut done = Vec::new();
        for (format, bytes) in formats {
            let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
            let place = GlobalLock(memory).cast::<u8>();
            let mut taken = false;
            if !place.is_null() {
                place.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
                GlobalUnlock(memory);
                taken = !SetClipboardData(*format, memory).is_null();
            }
            if !taken && !memory.is_null() {
                GlobalFree(memory);
            }
            done.push(taken);
        }
        CloseClipboard();
        done.first() == Some(&true)
    }
}

/// Waits until the screen no longer shows a window that has just gone.
pub fn settle() {
    unsafe {
        DwmFlush();
        DwmFlush();
    }
}

/// The windows of the dev tools: put away while a tool looks at the screen, so that they do not cover it.
pub struct Away {
    /// The first is the main window, which stays on the taskbar.
    windows: Vec<HWND>,
    gone: Vec<HWND>,
}

impl Away {
    pub fn new(windows: Vec<HWND>) -> Self {
        Self {
            windows,
            gone: Vec::new(),
        }
    }

    /// Whether there are none.
    pub fn none(&self) -> bool {
        self.windows.is_empty()
    }

    pub fn put(&mut self) {
        let mut any = false;
        for (index, &window) in self.windows.iter().enumerate() {
            unsafe {
                if IsWindowVisible(window) == 0 || IsIconic(window) != 0 {
                    continue;
                }
                // Gone at once: a window that shrinks or fades would still be in the picture of the screen.
                animate(window, false);
                // Without a word to the window behind, or that would take the keyboard from the overlay.
                let how = if index == 0 {
                    SW_SHOWMINNOACTIVE
                } else {
                    SW_HIDE
                };
                ShowWindow(window, how);
                animate(window, true);
            }
            any = true;
            if !self.gone.contains(&window) {
                self.gone.push(window);
            }
        }
        if any {
            settle();
        }
    }

    /// As they were before: the last one in front, the others right behind it.
    pub fn back(&mut self) {
        let windows = take(&mut self.gone);
        let Some((&last, behind)) = windows.split_last() else {
            return;
        };
        unsafe {
            for &window in &windows {
                // Not active yet: the main window looks for phones when it is restored, and would come in front of the
                // others only when it is done with that.
                let how = if IsIconic(window) != 0 {
                    SW_SHOWNOACTIVATE
                } else {
                    SW_SHOWNA
                };
                ShowWindowAsync(window, how);
            }
            // The screen is covered until then, so not for long.
            let begin = Instant::now();
            while begin.elapsed() < Duration::from_secs(1)
                && (IsWindowVisible(last) == 0 || IsIconic(last) != 0)
            {
                thread::sleep(Duration::from_millis(10));
            }
            SetForegroundWindow(last);
            let how = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
            for &window in behind {
                SetWindowPos(window, last, 0, 0, 0, 0, how);
            }
        }
    }
}

/// A window that is never seen, for what Windows wants an owner for.
pub struct Host(pub HWND);

impl Host {
    pub fn new(at: POINT) -> Self {
        unsafe {
            class(w!("DesktopTools.Host"), Some(DefWindowProcW), IDC_ARROW);
            let window = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                w!("DesktopTools.Host"),
                w!("桌面小工具"),
                WS_POPUP,
                at.x,
                at.y,
                0,
                0,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            ShowWindow(window, SW_SHOW);
            SetForegroundWindow(window);
            Self(window)
        }
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        unsafe { DestroyWindow(self.0) };
    }
}

fn animate(window: HWND, on: bool) {
    let off = i32::from(!on);
    unsafe {
        DwmSetWindowAttribute(
            window,
            DWMWA_TRANSITIONS_FORCEDISABLED as u32,
            (&off as *const i32).cast(),
            size_of::<i32>() as u32,
        );
    }
}

/// Runs this program as administrator, which Windows asks about first. Its exit code, or None when that was declined.
pub fn as_administrator(owner: HWND, arguments: &str) -> Option<u32> {
    let program = std::env::current_exe().ok()?;
    let program = wide(&program.to_string_lossy());
    let arguments = wide(arguments);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        hwnd: owner,
        lpVerb: w!("runas"),
        lpFile: program.as_ptr(),
        lpParameters: arguments.as_ptr(),
        nShow: SW_HIDE,
        ..Default::default()
    };
    unsafe {
        if ShellExecuteExW(&mut info) == 0 || info.hProcess.is_null() {
            return None;
        }
        let mut code = u32::MAX;
        if WaitForSingleObject(info.hProcess, 20_000) == WAIT_OBJECT_0 {
            GetExitCodeProcess(info.hProcess, &mut code);
        }
        CloseHandle(info.hProcess);
        Some(code)
    }
}
