//! Opening an installed version takes over from another one that is still running.
//! Only programs from the same `versions` folder count; portable copies are left alone.

use std::os::windows::io::{AsRawHandle, OwnedHandle};
use std::path::Path;
use windows_sys::Win32::{
    Foundation::{HWND, WAIT_OBJECT_0},
    System::Threading::{
        TerminateProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
    },
    UI::WindowsAndMessaging::GetWindowThreadProcessId,
};

use crate::{actions, app::App, studio, toolbar};

const WAIT: u32 = 3000;

/// In the order they have to stop: the watchdog would start the other two again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Role {
    Watchdog,
    Bar,
    Backend,
}

struct Running {
    role: Role,
    pid: u32,
    handle: OwnedHandle,
}

impl Running {
    fn ended(&self) -> bool {
        unsafe { WaitForSingleObject(self.handle.as_raw_handle(), WAIT) == WAIT_OBJECT_0 }
    }
}

/// The versions folder and the version of a path inside `…\versions\<version>\`, in lower case.
fn version(path: &Path) -> Option<(String, String)> {
    let path = path.to_str()?.replace('/', "\\").to_ascii_lowercase();
    let (root, rest) = path.split_once(r"\versions\")?;
    let (version, _) = rest.split_once('\\')?;
    Some((root.to_owned(), version.to_owned()))
}

/// Whether a path belongs to another version of the installation `own` is part of.
fn replaced(own: &Path, other: &Path) -> bool {
    match (version(own), version(other)) {
        (Some(own), Some(other)) => own.0 == other.0 && own.1 != other.1,
        _ => false,
    }
}

/// What a program does, by its command line. One-off jobs, such as an export or the elevated helper, are none of these.
fn role(image: &Path, command: &str) -> Option<Role> {
    let name = image.file_name()?.to_str()?.to_ascii_lowercase();
    let args = actions::arguments(command);
    match (name.as_str(), args.get(1).map(String::as_str)) {
        ("desktop-tools.exe", Some("--watchdog")) => Some(Role::Watchdog),
        ("desktop-tools.exe", None | Some("--bar")) => Some(Role::Bar),
        ("tnotes-backend.exe", None) => Some(Role::Backend),
        _ => None,
    }
}

fn running(app: &App) -> Vec<Running> {
    let own = app.bin.join("desktop-tools.exe");
    let mut found = Vec::new();
    for studio::Listed { pid, name, .. } in studio::processes().unwrap_or_default() {
        if !matches!(name.as_str(), "desktop-tools.exe" | "tnotes-backend.exe") {
            continue;
        }
        let Ok(handle) = studio::open(pid, PROCESS_TERMINATE | PROCESS_SYNCHRONIZE) else {
            continue;
        };
        let image = studio::image_path(handle.as_raw_handle());
        let image = Path::new(&image);
        if !replaced(&own, image) {
            continue;
        }
        let command = studio::command_line(handle.as_raw_handle());
        if let Some(role) = command.and_then(|command| role(image, &command)) {
            found.push(Running { role, pid, handle });
        }
    }
    found.sort_by_key(|item| item.role);
    found
}

/// The dev tools window belongs to the version its script was started from.
fn old_tools(app: &App, window: HWND) -> bool {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(window, &mut pid) };
    studio::open(pid, 0)
        .ok()
        .and_then(|handle| studio::command_line(handle.as_raw_handle()))
        .is_some_and(|command| {
            actions::arguments(&command)
                .iter()
                .any(|arg| replaced(&app.bin.join("desktop-tools.exe"), Path::new(arg)))
        })
}

/// Stops the other versions that run and says whether one of them was supervised by a watchdog.
/// Their windows close the way they do after a long time unused: T Notes asks first when something
/// is not saved, and the dev tools stay when they are in use.
pub fn take_over(app: &App) -> bool {
    let old = running(app);
    if old.is_empty() {
        return false;
    }
    let notes = actions::window(app, true);
    if !notes.is_null() {
        actions::retire(notes, true);
    }
    let tools = actions::window(app, false);
    if !tools.is_null() && old_tools(app, tools) {
        actions::retire(tools, false);
    }
    for item in &old {
        // A bar that closes by itself also takes its tray icon away.
        if item.role == Role::Bar && toolbar::close(item.pid) && item.ended() {
            continue;
        }
        unsafe { TerminateProcess(item.handle.as_raw_handle(), 0) };
        item.ended();
    }
    old[0].role == Role::Watchdog
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWN: &str =
        r"C:\Users\me\AppData\Local\DesktopToolsRust\versions\new\bin\desktop-tools.exe";

    #[test]
    fn only_other_versions_of_the_same_installation_are_replaced() {
        let other = |path: &str| replaced(Path::new(OWN), Path::new(path));
        assert!(other(
            r"c:\users\ME\appdata\local\desktoptoolsrust\Versions\old\bin\tnotes-backend.exe"
        ));
        assert!(other(
            r"C:\Users\me\AppData\Local\DesktopToolsRust\versions\old\desktop/dev-tools/DevTools.ps1"
        ));
        assert!(!other(OWN));
        assert!(!other(r"D:\other\versions\old\bin\desktop-tools.exe"));
        assert!(!other(r"D:\portable\bin\desktop-tools.exe"));
        // A portable copy replaces nothing.
        assert!(!replaced(
            Path::new(r"D:\portable\bin\desktop-tools.exe"),
            Path::new(OWN)
        ));
    }

    #[test]
    fn one_off_jobs_keep_running() {
        let of = |name: &str, args: &str| {
            let image = format!(r"C:\Desktop Tools\versions\old\bin\{name}");
            role(Path::new(&image), &format!("\"{image}\" {args}"))
        };
        assert_eq!(of("desktop-tools.exe", "--watchdog"), Some(Role::Watchdog));
        assert_eq!(of("desktop-tools.exe", ""), Some(Role::Bar));
        assert_eq!(of("Desktop-Tools.exe", "--bar"), Some(Role::Bar));
        assert_eq!(of("tnotes-backend.exe", ""), Some(Role::Backend));
        assert_eq!(of("tnotes-backend.exe", r"export-codex D:\out"), None);
        assert_eq!(of("desktop-tools.exe", "--close-studio-elevated 1:2"), None);
        assert!(Role::Watchdog < Role::Bar && Role::Bar < Role::Backend);
    }
}
