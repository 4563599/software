//! Opening an installed version takes over from another one that is still running.
//! Only programs from the same `versions` folder count; portable copies are left alone.

use std::os::windows::io::{AsRawHandle, OwnedHandle};
use std::path::Path;
use windows_sys::Win32::{
    Foundation::{HWND, WAIT_OBJECT_0},
    System::Threading::{
        TerminateProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
    },
};

use crate::{actions, app::App, studio, toolbar};

const WAIT: u32 = 3000;

/// In the order they have to stop: a watchdog would start the bar and the backend again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Role {
    Watchdog,
    /// Shows the bar itself, or became the watchdog when it took over from another version.
    Opened,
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
        ("desktop-tools.exe", None) => Some(Role::Opened),
        ("desktop-tools.exe", Some("--bar")) => Some(Role::Bar),
        ("tnotes-backend.exe", None) => Some(Role::Backend),
        _ => None,
    }
}

fn running(chosen: impl Fn(&Path) -> bool) -> Vec<Running> {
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
        if !chosen(image) {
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

/// The dev tools window of this installation, of whichever version it is.
pub fn own_tools(app: &App) -> HWND {
    let own = version(&app.bin.join("desktop-tools.exe"));
    actions::tools(&|script| match (&own, version(script)) {
        (Some(own), Some(other)) => own.0 == other.0,
        _ => false,
    })
}

/// Ends everything a version left running.
pub fn stop(program: &Path) {
    let wanted = version(program);
    if wanted.is_none() {
        return;
    }
    // One of them may just have started another.
    for _ in 0..3 {
        let left = running(|image| version(image) == wanted);
        if left.is_empty() {
            return;
        }
        for item in left {
            unsafe { TerminateProcess(item.handle.as_raw_handle(), 0) };
            item.ended();
        }
    }
}

/// Whether a program of the version a path belongs to runs, or a window made by one of its scripts is open.
pub fn in_use(path: &Path) -> bool {
    let wanted = version(path);
    let Ok(all) = studio::processes() else {
        return true;
    };
    all.iter().any(|item| {
        let Ok(handle) = studio::open(item.pid, 0) else {
            return false;
        };
        let of = |path: &str| version(Path::new(path)) == wanted;
        let command = studio::command_line(handle.as_raw_handle()).unwrap_or_default();
        of(&studio::image_path(handle.as_raw_handle()))
            || actions::arguments(&command).iter().any(|item| of(item))
    })
}

/// Stops the other versions that run and says whether there were any.
/// Their windows close the way they do after a long time unused: T Notes asks first when something
/// is not saved, and the dev tools stay when they are in use.
pub fn take_over(app: &App) -> bool {
    let own = app.bin.join("desktop-tools.exe");
    let old = running(|image| replaced(&own, image));
    if old.is_empty() {
        return false;
    }
    let notes = actions::window(app, true);
    if !notes.is_null() {
        actions::retire(notes, true);
    }
    // The dev tools belong to the version their script was started from.
    let tools = actions::tools(&|script| replaced(&own, script));
    if !tools.is_null() {
        actions::retire(tools, false);
    }
    for item in &old {
        // A bar that closes by itself also takes its tray icon away.
        if toolbar::close(item.pid) && item.ended() {
            continue;
        }
        unsafe { TerminateProcess(item.handle.as_raw_handle(), 0) };
        item.ended();
    }
    true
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
        assert_eq!(of("desktop-tools.exe", ""), Some(Role::Opened));
        assert_eq!(of("Desktop-Tools.exe", "--bar"), Some(Role::Bar));
        assert_eq!(of("tnotes-backend.exe", ""), Some(Role::Backend));
        assert_eq!(of("tnotes-backend.exe", r"export-codex D:\out"), None);
        assert_eq!(of("desktop-tools.exe", "--close-studio-elevated 1:2"), None);
        assert_eq!(of("desktop-tools.exe", "--switch 0123"), None);
        // Whoever starts another one stops before it.
        assert!(Role::Watchdog < Role::Bar && Role::Opened < Role::Bar);
        assert!(Role::Bar < Role::Backend);
    }
}
