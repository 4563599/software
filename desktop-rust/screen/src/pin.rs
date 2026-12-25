//! 窗口置顶: a list of the open windows. The one that is clicked stays in front of the others, or no longer does.

use std::{
    mem::size_of,
    ptr::{null, null_mut},
    thread,
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Dwm::*,
    System::Threading::*,
    UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::*},
};

use crate::{canvas::Canvas, card::Card, frame, system};

/// Longer titles are cut in the menu.
const TITLE: usize = 56;

fn style(window: HWND) -> u32 {
    unsafe { GetWindowLongW(window, GWL_EXSTYLE) as u32 }
}

pub fn pinned(window: HWND) -> bool {
    style(window) & WS_EX_TOPMOST != 0
}

/// Visible for Windows but not for the user: on another desktop, or an app that is suspended.
pub fn cloaked(window: HWND) -> bool {
    let mut cloaked = 0u32;
    let place = (&mut cloaked as *mut u32).cast();
    let size = size_of::<u32>() as u32;
    unsafe { DwmGetWindowAttribute(window, DWMWA_CLOAKED as u32, place, size) >= 0 && cloaked != 0 }
}

unsafe extern "system" fn add(window: HWND, list: LPARAM) -> i32 {
    let style = style(window);
    // What the taskbar leaves out: tool windows, and dialogs that belong to another window.
    let hidden = style & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) != 0
        || !GetWindow(window, GW_OWNER).is_null();
    if IsWindowVisible(window) != 0
        && window != GetShellWindow()
        && (style & WS_EX_APPWINDOW != 0 || !hidden)
        && !cloaked(window)
        && GetWindowTextLengthW(window) > 0
    {
        (*(list as *mut Vec<HWND>)).push(window);
    }
    1
}

/// The windows the user can switch to, from the front to the back.
pub fn windows() -> Vec<HWND> {
    let mut list: Vec<HWND> = Vec::new();
    unsafe { EnumWindows(Some(add), &mut list as *mut Vec<HWND> as LPARAM) };
    list
}

/// The picture of a window, given back when the menu is done with it.
struct Icon(HICON, bool);

impl Drop for Icon {
    fn drop(&mut self) {
        if self.1 {
            unsafe { DestroyIcon(self.0) };
        }
    }
}

unsafe fn icon(window: HWND, size: i32) -> Option<Icon> {
    for kind in [ICON_BIG, ICON_SMALL2, ICON_SMALL] {
        let mut icon = 0;
        // A window that hangs must not hold the menu up.
        SendMessageTimeoutW(
            window,
            WM_GETICON,
            kind as WPARAM,
            0,
            SMTO_ABORTIFHUNG,
            60,
            &mut icon,
        );
        if icon != 0 {
            return Some(Icon(icon as HICON, false));
        }
    }
    for kind in [GCLP_HICON, GCLP_HICONSM] {
        let icon = GetClassLongPtrW(window, kind);
        if icon != 0 {
            return Some(Icon(icon as HICON, false));
        }
    }
    let mut process = 0;
    GetWindowThreadProcessId(window, &mut process);
    let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process);
    if handle.is_null() {
        return None;
    }
    let mut path = [0u16; MAX_PATH as usize];
    let mut length = path.len() as u32;
    let found = QueryFullProcessImageNameW(handle, 0, path.as_mut_ptr(), &mut length);
    CloseHandle(handle);
    let mut icon = null_mut();
    if found != 0 {
        PrivateExtractIconsW(
            path.as_ptr().cast(),
            0,
            size,
            size,
            &mut icon,
            null_mut(),
            1,
            0,
        );
    }
    (!icon.is_null()).then_some(Icon(icon, true))
}

/// An icon as a picture with transparency. Old icons have none of their own, so it is taken from how they look on
/// black and on white.
fn picture(icon: &Icon, size: i32) -> Option<Canvas> {
    let mut black = Canvas::new(size, size)?;
    let mut white = Canvas::new(size, size)?;
    white.fill(white.whole(), 0xFFFFFF);
    for canvas in [&black, &white] {
        unsafe {
            DrawIconEx(
                canvas.dc,
                0,
                0,
                icon.0,
                size,
                size,
                0,
                null_mut(),
                DI_NORMAL,
            )
        };
    }
    for (dark, light) in black.points_mut().iter_mut().zip(white.points()) {
        let cover = 255 - (light & 255).saturating_sub(*dark & 255);
        *dark = cover << 24 | *dark & 0xFFFFFF;
    }
    Some(black)
}

fn shorter(title: &str) -> String {
    let title: String = title.replace(['\t', '\r', '\n'], " ");
    let cut: String = title.chars().take(TITLE).collect();
    let end = if title.chars().count() > TITLE {
        "…"
    } else {
        ""
    };
    // One & would only underline the next letter.
    cut.trim().replace('&', "&&") + end
}

/// Lets the user pick a window from a menu under a place.
pub fn choose(owner: HWND, under: RECT, without: &[HWND]) -> Option<HWND> {
    let mut windows = windows();
    windows.retain(|window| !without.contains(window));
    unsafe {
        let size = 16 * GetDpiForWindow(owner).max(96) as i32 / 96;
        let menu = CreatePopupMenu();
        let head = system::wide(if windows.is_empty() {
            "没有打开的窗口"
        } else {
            "选一个窗口，让它一直在最前面；打勾的再点一次取消"
        });
        AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, head.as_ptr());
        if !windows.is_empty() {
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
        }
        // Until the menu is gone.
        let mut pictures = Vec::new();
        for (index, &window) in windows.iter().enumerate() {
            let words = system::wide(&shorter(&system::title(window)));
            let picture = icon(window, size).and_then(|icon| picture(&icon, size));
            let mut item = MENUITEMINFOW {
                cbSize: size_of::<MENUITEMINFOW>() as u32,
                fMask: MIIM_ID | MIIM_STRING | MIIM_STATE | MIIM_BITMAP,
                fState: if pinned(window) {
                    MFS_CHECKED
                } else {
                    MFS_UNCHECKED
                },
                wID: index as u32 + 1,
                dwTypeData: words.as_ptr().cast_mut(),
                ..Default::default()
            };
            if let Some(picture) = &picture {
                picture.points();
                item.hbmpItem = picture.bitmap();
            }
            InsertMenuItemW(menu, u32::MAX, 1, &item);
            pictures.push(picture);
        }
        let around = TPMPARAMS {
            cbSize: size_of::<TPMPARAMS>() as u32,
            rcExclude: under,
        };
        let chosen = TrackPopupMenuEx(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_VERTICAL,
            under.left,
            under.bottom,
            owner,
            &around,
        );
        DestroyMenu(menu);
        windows.get(usize::try_from(chosen - 1).ok()?).copied()
    }
}

#[derive(Debug, PartialEq)]
pub enum Answer {
    Done,
    /// The window belongs to a program that runs as administrator.
    Denied,
    Failed,
}

pub fn set(window: HWND, on: bool) -> Answer {
    let place = if on { HWND_TOPMOST } else { HWND_NOTOPMOST };
    unsafe {
        // Asynchronous, or a window that hangs would hold this program as well.
        let how = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
        if SetWindowPos(window, place, 0, 0, 0, 0, how) == 0 {
            return if GetLastError() == ERROR_ACCESS_DENIED {
                Answer::Denied
            } else {
                Answer::Failed
            };
        }
    }
    for _ in 0..40 {
        if pinned(window) == on {
            return Answer::Done;
        }
        thread::sleep(Duration::from_millis(25));
    }
    Answer::Failed
}

/// Brings a window to the front, restored when it is minimized.
fn front(window: HWND) {
    unsafe {
        if IsIconic(window) != 0 {
            ShowWindowAsync(window, SW_RESTORE);
        }
        SetForegroundWindow(window);
    }
}

/// The name of the job for `helper`.
pub const HELPER: &str = "pin-set";

/// Pins the window or lets it go and says what came of it.
pub fn change(window: HWND, owner: HWND) -> Card {
    let on = !pinned(window);
    let title = system::title(window);
    let mut problem = "";
    let mut answer = set(window, on);
    if answer == Answer::Denied {
        let job = format!("{HELPER} {} {}", window as usize, u8::from(on));
        match system::as_administrator(owner, &job) {
            Some(0) => answer = Answer::Done,
            Some(_) => {}
            None => problem = "这个窗口是用管理员身份运行的，要允许一次管理员权限才能改",
        }
    }
    if answer != Answer::Done {
        return Card {
            title: "没有改成".into(),
            body: if problem.is_empty() {
                format!("“{title}”没有反应，等它不忙了再试一次")
            } else {
                problem.into()
            },
            problem: true,
            ..Default::default()
        };
    }
    if on {
        front(window);
        frame::add(window);
    }
    Card {
        title: if on { "已置顶" } else { "已取消置顶" }.into(),
        body: title,
        ..Default::default()
    }
}

/// The same as administrator, for windows that only such a program may change. True when it worked.
pub fn helper(window: HWND, on: bool) -> bool {
    let done = set(window, on) == Answer::Done;
    if done && on {
        front(window);
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::{core::w, Win32::System::LibraryLoader::GetModuleHandleW};

    #[test]
    fn a_title_fits_the_menu() {
        assert_eq!(shorter("R&D – notes"), "R&&D – notes");
        assert_eq!(shorter("a\tb\nc "), "a b c");
        let long = "窗口".repeat(40);
        assert_eq!(shorter(&long).chars().count(), TITLE + 1);
    }

    /// A window of another thread, off the screens. Windows only pins what is shown.
    fn window() -> HWND {
        let (send, receive) = std::sync::mpsc::channel();
        thread::spawn(move || unsafe {
            let class = w!("DesktopTools.PinTest");
            system::class(class, Some(DefWindowProcW), IDC_ARROW);
            let program = GetModuleHandleW(null());
            let window = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class,
                w!("置顶"),
                WS_POPUP,
                -30_000,
                -30_000,
                200,
                100,
                null_mut(),
                null_mut(),
                program,
                null(),
            );
            ShowWindow(window, SW_SHOWNA);
            send.send(window as usize).unwrap();
            let mut message = MSG::default();
            while GetMessageW(&mut message, null_mut(), 0, 0) > 0 && message.message != WM_CLOSE {
                DispatchMessageW(&message);
            }
            DestroyWindow(window);
        });
        receive.recv().unwrap() as HWND
    }

    #[test]
    fn a_window_is_pinned_and_let_go() {
        let window = window();
        assert!(!pinned(window));
        assert_eq!(set(window, true), Answer::Done);
        assert!(pinned(window));
        // Not one of those the user can switch to.
        assert!(!windows().contains(&window));
        assert_eq!(set(window, false), Answer::Done);
        assert!(!pinned(window));
        unsafe { PostMessageW(window, WM_CLOSE, 0, 0) };
        while unsafe { IsWindow(window) } != 0 {
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(set(window, true), Answer::Failed);
    }

    #[test]
    fn an_icon_keeps_its_transparency() {
        let icon = Icon(unsafe { LoadIconW(null_mut(), IDI_WARNING) }, false);
        let picture = picture(&icon, 32).unwrap();
        let covers: Vec<u32> = picture.points().iter().map(|point| point >> 24).collect();
        assert_eq!(covers[0], 0);
        assert_eq!(covers[20 * 32 + 16], 255);
    }
}
