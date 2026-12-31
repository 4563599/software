//! Claude and Codex: finds their windows, puts them away or opens them.

use crate::{
    actions,
    app::{own_name, wide},
    recent, studio, toolbar, update,
};
use std::{
    mem::size_of,
    os::windows::io::AsRawHandle,
    path::PathBuf,
    process::Command,
    ptr::null,
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    System::Com::*,
    UI::{Shell::*, WindowsAndMessaging::*},
};

pub const NAMES: [&str; 2] = ["Claude", "Codex"];

pub fn assistant_exe() -> PathBuf {
    match update::test_root() {
        Some(root) => root.join("claude-help.exe"),
        None => PathBuf::from(
            r"D:\claudehelp\claude-switcher-rust\target\guard-build\release\claude-help.exe",
        ),
    }
}

/// The guard uses the same executable but never creates this window.
pub fn assistant_window() -> HWND {
    let class = wide(&own_name("ClaudeHelp.ProfileWindow"));
    unsafe { FindWindowW(class.as_ptr(), null()) }
}

pub fn minimize_assistant() -> bool {
    let window = assistant_window();
    unsafe {
        !window.is_null()
            && IsWindowVisible(window) != 0
            && IsIconic(window) == 0
            && ShowWindowAsync(window, SW_MINIMIZE) != 0
    }
}

pub fn open_assistant() -> Result<String, String> {
    let mut window = assistant_window();
    if window.is_null() {
        let exe = assistant_exe();
        let mut child = Command::new(&exe)
            .current_dir(exe.parent().unwrap())
            .spawn()
            .map_err(|error| format!("Claude 助手未能启动：{error}\n{}", exe.display()))?;
        let started = Instant::now();
        loop {
            window = assistant_window();
            if !window.is_null() && unsafe { IsWindowVisible(window) } != 0 {
                break;
            }
            if started.elapsed() >= Duration::from_secs(15) || !matches!(child.try_wait(), Ok(None))
            {
                return Err(recent::NO_WINDOW.into());
            }
            thread::sleep(Duration::from_millis(80));
        }
    }
    unsafe {
        if IsIconic(window) != 0 || IsWindowVisible(window) == 0 {
            ShowWindowAsync(window, SW_RESTORE);
        }
        actions::front(GetLastActivePopup(window));
    }
    Ok(String::new())
}

/// What starts them: the entry in the Start menu, or the file of the installer Claude had before that.
const ENTRIES: [&[&str]; 2] = [
    &[
        r"shell:AppsFolder\Claude_pzs8sxrjxfjjc!Claude",
        r"%LOCALAPPDATA%\AnthropicClaude\claude.exe",
    ],
    &[r"shell:AppsFolder\OpenAI.Codex_2p2nqsd0c76g0!App"],
];

/// Which of the two a running file belongs to.
fn owner(image: &str) -> Option<usize> {
    let image = image.to_ascii_lowercase();
    let (folder, name) = image.rsplit_once('\\')?;
    match name {
        "claude.exe" => Some(0),
        "codex.exe" => Some(1),
        // The Codex package calls its program this since it does more than write code.
        "chatgpt.exe" if folder.contains(r"\openai.codex_") => Some(1),
        _ => None,
    }
}

unsafe extern "system" fn find(window: HWND, found: LPARAM) -> i32 {
    // Main windows can be minimized. Those kept in reserve, menus and hints are hidden or cannot.
    let wanted = WS_VISIBLE | WS_MINIMIZEBOX;
    if GetWindowLongW(window, GWL_STYLE) as u32 & wanted != wanted
        || !GetWindow(window, GW_OWNER).is_null()
    {
        return 1;
    }
    let mut pid = 0;
    GetWindowThreadProcessId(window, &mut pid);
    if let Ok(process) = studio::open(pid, 0) {
        if let Some(index) = owner(&studio::image_path(process.as_raw_handle())) {
            (*(found as *mut [Vec<HWND>; 2]))[index].push(window);
        }
    }
    1
}

/// The main windows of both, the front one first.
fn windows() -> [Vec<HWND>; 2] {
    let mut found = [Vec::new(), Vec::new()];
    unsafe { EnumWindows(Some(find), &raw mut found as LPARAM) };
    found
}

fn open(window: HWND) -> bool {
    unsafe { IsIconic(window) == 0 }
}

/// Whether the user sees a window: it is the active one, or at least half of it is free of others.
pub fn seen(window: HWND) -> bool {
    // A question or a menu of the window counts as the window itself.
    let own = |other: HWND| unsafe { GetAncestor(other, GA_ROOTOWNER) } == window;
    let mut place = RECT::default();
    unsafe {
        if own(GetForegroundWindow()) {
            return true;
        }
        if GetWindowRect(window, &mut place) == 0 {
            return false;
        }
    }
    let at = |from: i32, to: i32, step: i32| from + (to - from) * (2 * step + 1) / 10;
    let free = (0..25).filter(|spot| {
        own(unsafe {
            WindowFromPoint(POINT {
                x: at(place.left, place.right, spot % 5),
                y: at(place.top, place.bottom, spot / 5),
            })
        })
    });
    free.count() > 12
}

/// Puts programs away when one of them can be seen, otherwise opens them. `chosen` has a bit for each program.
pub fn toggle(chosen: usize) {
    let found = windows();
    let chosen = || (0..NAMES.len()).filter(|index| chosen & 1 << index != 0);
    let shown = |window: &&HWND| open(**window);
    if chosen().any(|index| {
        found[index]
            .iter()
            .filter(shown)
            .any(|&window| seen(window))
    }) {
        for window in chosen().flat_map(|index| found[index].iter().filter(shown)) {
            unsafe { ShowWindowAsync(*window, SW_MINIMIZE) };
        }
        return;
    }
    for index in chosen() {
        // The one that was in front comes last, so that it is in front again.
        for &window in found[index].iter().rev() {
            if !open(window) {
                unsafe { ShowWindowAsync(window, SW_RESTORE) };
            }
            actions::front(window);
        }
        if found[index].is_empty() {
            start(index);
        }
    }
}

/// Starts a program. One that only keeps an icon in the tray opens its window again.
fn start(index: usize) {
    let entries: Vec<_> = match update::test_root() {
        // A test has programs of its own and leaves the real ones alone.
        Some(root) => vec![root.join(NAMES[index]).with_extension("exe")],
        None => ENTRIES[index].iter().map(Into::into).collect(),
    };
    // Windows may take a moment for it.
    thread::spawn(move || unsafe {
        CoInitializeEx(
            null(),
            (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
        );
        let started = entries.iter().any(|entry| {
            let file = wide(&entry.to_string_lossy());
            let mut info = SHELLEXECUTEINFOW {
                cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
                fMask: SEE_MASK_NOASYNC | SEE_MASK_DOENVSUBST | SEE_MASK_FLAG_NO_UI,
                lpFile: file.as_ptr(),
                nShow: SW_SHOWNORMAL,
                ..Default::default()
            };
            ShellExecuteExW(&mut info) != 0
        });
        if !started {
            let name = NAMES[index];
            toolbar::tell(&format!("没有打开 {name}：这台电脑上没有找到它。"));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_are_known_by_their_files() {
        for (image, index) in [
            (
                r"C:\Program Files\WindowsApps\Claude_20.3155.1.0_x64__pzs8sxrjxfjjc\app\Claude.exe",
                Some(0),
            ),
            (
                r"C:\Users\me\AppData\Local\AnthropicClaude\app-1.2.3\claude.exe",
                Some(0),
            ),
            (
                r"C:\Program Files\WindowsApps\OpenAI.Codex_26.1218.6710.0_x64__2p2nqsd0c76g0\app\ChatGPT.exe",
                Some(1),
            ),
            (r"D:\Codex\Codex.exe", Some(1)),
            // The other program of that name.
            (
                r"C:\Program Files\WindowsApps\OpenAI.ChatGPT-Desktop_1.2026.1.0_x64__2p2nqsd0c76g0\app\ChatGPT.exe",
                None,
            ),
            (r"C:\Windows\explorer.exe", None),
            (r"C:\tools\not-claude.exe", None),
            ("", None),
        ] {
            assert_eq!(owner(image), index, "{image}");
        }
    }
}
