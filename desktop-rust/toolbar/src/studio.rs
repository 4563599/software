//! The AS button closes a snapshot of Android tooling in the interactive session.
//! Never pass a bare PID to an elevated process or to a tree-kill command.

use std::collections::{HashMap, HashSet};
use std::mem::size_of;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr::null_mut;
use std::time::Duration;
use windows_sys::Wdk::System::Threading::{
    NtQueryInformationProcess, ProcessCommandLineInformation,
};
use windows_sys::Win32::{
    Foundation::{
        GetLastError, ERROR_ACCESS_DENIED, ERROR_INVALID_PARAMETER, ERROR_NO_MORE_FILES, FILETIME,
        HANDLE, INVALID_HANDLE_VALUE, STILL_ACTIVE, UNICODE_STRING, WAIT_OBJECT_0,
    },
    System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
            TH32CS_SNAPPROCESS,
        },
        RemoteDesktop::ProcessIdToSessionId,
        SystemInformation::GetSystemTimeAsFileTime,
        Threading::{
            GetExitCodeProcess, GetProcessTimes, OpenProcess, QueryFullProcessImageNameW,
            TerminateProcess, WaitForSingleObject, INFINITE, PROCESS_QUERY_LIMITED_INFORMATION,
            PROCESS_TERMINATE,
        },
    },
    UI::{
        Shell::{
            IsUserAnAdmin, ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS,
            SHELLEXECUTEINFOW,
        },
        WindowsAndMessaging::{
            MessageBoxW, IDYES, MB_DEFBUTTON2, MB_ICONWARNING, MB_SETFOREGROUND, MB_YESNO,
            SW_SHOWNORMAL,
        },
    },
};

const ELEVATED_FLAG: &str = "--close-studio-elevated";

#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash)]
struct Identity {
    pid: u32,
    started: u64,
}

struct Process {
    identity: Identity,
    parent: u32,
    root: bool,
}

fn direct(name: &str) -> bool {
    matches!(
        name,
        "studio64.exe"
            | "studio.exe"
            | "adb.exe"
            | "emulator.exe"
            | "emulator-check.exe"
            | "gradle.exe"
            | "gradlew.exe"
    )
}

fn android_runtime(name: &str, command: &str, image: &str) -> bool {
    if matches!(name, "java.exe" | "javaw.exe") {
        let command = command.to_ascii_lowercase();
        return [
            "gradledaemon",
            "org.gradle.",
            "kotlincompiledaemon",
            "kotlin.daemon",
            "com.android.tools",
        ]
        .iter()
        .any(|part| command.contains(part));
    }
    name.starts_with("qemu-system-")
        && name.ends_with(".exe")
        && [image, command].iter().any(|source| {
            let path = source.replace('\\', "/").to_ascii_lowercase();
            path.split_once("/android/")
                .is_some_and(|(_, suffix)| suffix.starts_with("sdk/") || suffix.contains("/sdk/"))
        })
}

fn select(processes: &[Process], own_pid: u32) -> Vec<Identity> {
    let mut chosen = HashMap::new();
    for process in processes {
        if process.root && process.identity.pid != own_pid {
            chosen.insert(process.identity.pid, process.identity.started);
        }
    }
    loop {
        let count = chosen.len();
        for process in processes {
            let Identity { pid, started } = process.identity;
            if pid == own_pid || chosen.contains_key(&pid) {
                continue;
            }
            if chosen
                .get(&process.parent)
                .is_some_and(|parent_time| started >= *parent_time)
            {
                chosen.insert(pid, started);
            }
        }
        if count == chosen.len() {
            break;
        }
    }
    let mut targets: Vec<_> = chosen
        .into_iter()
        .map(|(pid, started)| Identity { pid, started })
        .collect();
    // Workers generally start after their parent. Stop them first to avoid orphaned processes.
    targets.sort_by_key(|p| std::cmp::Reverse((p.started, p.pid)));
    targets
}

fn ticks(time: FILETIME) -> u64 {
    (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
}

fn started(handle: HANDLE) -> Option<u64> {
    let mut birth = FILETIME::default();
    let mut exit = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    let ok = unsafe { GetProcessTimes(handle, &mut birth, &mut exit, &mut kernel, &mut user) };
    (ok != 0).then_some(ticks(birth))
}

fn session(pid: u32) -> Option<u32> {
    let mut id = 0;
    let ok = unsafe { ProcessIdToSessionId(pid, &mut id) };
    (ok != 0).then_some(id)
}

pub(crate) fn open(pid: u32, access: u32) -> Result<OwnedHandle, u32> {
    let raw = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | access, 0, pid) };
    if raw.is_null() {
        return Err(unsafe { GetLastError() });
    }
    Ok(unsafe { OwnedHandle::from_raw_handle(raw) })
}

pub(crate) fn image_path(handle: HANDLE) -> String {
    let mut text = vec![0u16; 32768];
    let mut length = text.len() as u32;
    if unsafe { QueryFullProcessImageNameW(handle, 0, text.as_mut_ptr(), &mut length) } == 0 {
        return String::new();
    }
    String::from_utf16_lossy(&text[..length as usize])
}

pub(crate) fn command_line(handle: HANDLE) -> Option<String> {
    // Windows returns a UNICODE_STRING followed by the text in the caller's buffer.
    // Validate the offsets against that buffer before interpreting UTF-16.
    let mut storage = vec![0u16; 32768 + size_of::<UNICODE_STRING>()];
    let mut written = 0u32;
    let status = unsafe {
        NtQueryInformationProcess(
            handle,
            ProcessCommandLineInformation,
            storage.as_mut_ptr().cast(),
            (storage.len() * 2) as u32,
            &mut written,
        )
    };
    if status < 0 || (written as usize) < size_of::<UNICODE_STRING>() {
        return None;
    }
    let info = unsafe { storage.as_ptr().cast::<UNICODE_STRING>().read_unaligned() };
    let offset = (info.Buffer as usize).checked_sub(storage.as_ptr() as usize)?;
    let end = offset.checked_add(info.Length as usize)?;
    if offset % 2 != 0 || info.Length % 2 != 0 || end > written as usize {
        return None;
    }
    Some(String::from_utf16_lossy(storage.get(offset / 2..end / 2)?))
}

struct Snapshot {
    targets: Vec<Identity>,
    unknown: usize,
}

/// The other processes of this desktop session.
pub(crate) struct Listed {
    pub pid: u32,
    pub parent: u32,
    /// The file name in lower case.
    pub name: String,
}

pub(crate) fn processes() -> Result<Vec<Listed>, String> {
    let own_pid = std::process::id();
    let current = session(own_pid).ok_or("无法确认当前桌面会话。")?;
    let raw = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if raw == INVALID_HANDLE_VALUE {
        return Err("无法读取进程列表。".to_owned());
    }
    let snapshot = unsafe { OwnedHandle::from_raw_handle(raw) };
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut list = Vec::new();
    let mut valid = unsafe { Process32FirstW(snapshot.as_raw_handle(), &mut entry) };
    while valid != 0 {
        let pid = entry.th32ProcessID;
        if pid != 0 && pid != own_pid && session(pid) == Some(current) {
            let length = entry
                .szExeFile
                .iter()
                .position(|c| *c == 0)
                .unwrap_or(entry.szExeFile.len());
            list.push(Listed {
                pid,
                parent: entry.th32ParentProcessID,
                name: String::from_utf16_lossy(&entry.szExeFile[..length]).to_ascii_lowercase(),
            });
        }
        valid = unsafe { Process32NextW(snapshot.as_raw_handle(), &mut entry) };
    }
    if unsafe { GetLastError() } != ERROR_NO_MORE_FILES {
        return Err("读取进程列表时中断，已取消关闭。".to_owned());
    }
    Ok(list)
}

fn snapshot() -> Result<Snapshot, String> {
    let own_pid = std::process::id();
    let mut start = FILETIME::default();
    unsafe { GetSystemTimeAsFileTime(&mut start) };
    let mut entries = Vec::new();
    let mut unknown = 0;
    for Listed { pid, parent, name } in processes()? {
        match open(pid, 0) {
            Ok(handle) => {
                let handle = handle.as_raw_handle();
                if let Some(birth) = started(handle) {
                    // Do not classify a process that inherited a PID after enumeration started.
                    if birth <= ticks(start) {
                        let runtime = matches!(name.as_str(), "java.exe" | "javaw.exe")
                            || name.starts_with("qemu-system-");
                        let root = direct(&name)
                            || (runtime
                                && android_runtime(
                                    &name,
                                    &command_line(handle).unwrap_or_default(),
                                    &image_path(handle),
                                ));
                        entries.push(Process {
                            identity: Identity {
                                pid,
                                started: birth,
                            },
                            parent,
                            root,
                        });
                    }
                } else if direct(&name) {
                    unknown += 1;
                }
            }
            Err(ERROR_ACCESS_DENIED) if direct(&name) => unknown += 1,
            _ => (),
        }
    }
    Ok(Snapshot {
        targets: select(&entries, own_pid),
        unknown,
    })
}

fn still_running(target: &Identity) -> bool {
    let handle = match open(target.pid, 0) {
        Ok(handle) => handle,
        Err(code) => return code != ERROR_INVALID_PARAMETER,
    };
    let raw = handle.as_raw_handle();
    if started(raw).is_some_and(|time| time != target.started) {
        return false;
    }
    let mut status = 0u32;
    unsafe { GetExitCodeProcess(raw, &mut status) == 0 || status == STILL_ACTIVE as u32 }
}

fn terminate(targets: &[Identity], allow_elevation: bool) -> Result<(), String> {
    let mut handles = Vec::new();
    for &target in targets {
        match open(target.pid, PROCESS_TERMINATE) {
            Ok(handle) => handles.push((target, handle)),
            // Do this before terminating parents so a privileged recheck can still
            // independently establish the ancestry of every requested child.
            Err(ERROR_ACCESS_DENIED) if allow_elevation => return elevate(targets),
            _ => continue,
        }
    }
    for (target, handle) in handles {
        let raw = handle.as_raw_handle();
        if started(raw) == Some(target.started) {
            // Windows handles stay bound to the same process even if its PID is reused.
            unsafe {
                TerminateProcess(raw, 1);
            }
        }
    }
    Ok(())
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain([0]).collect()
}

fn elevate(targets: &[Identity]) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|_| "无法定位桌面小工具。")?;
    let file: Vec<_> = exe.as_os_str().encode_wide().chain([0]).collect();
    let verb = wide("runas");
    let mut args = String::from(ELEVATED_FLAG);
    for target in targets {
        args.push_str(&format!(" {}:{}", target.pid, target.started));
    }
    let params = wide(&args);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: verb.as_ptr(),
        lpFile: file.as_ptr(),
        lpParameters: params.as_ptr(),
        nShow: SW_SHOWNORMAL,
        ..Default::default()
    };
    if unsafe { ShellExecuteExW(&mut info) } == 0 || info.hProcess.is_null() {
        return Err("未获得管理员权限。".to_owned());
    }
    let helper = unsafe { OwnedHandle::from_raw_handle(info.hProcess) };
    if unsafe { WaitForSingleObject(helper.as_raw_handle(), INFINITE) } != WAIT_OBJECT_0 {
        return Err("无法确认管理员操作结果。".to_owned());
    }
    Ok(())
}

fn parse_targets(args: impl Iterator<Item = String>) -> Option<HashSet<Identity>> {
    args.map(|arg| {
        let (pid, started) = arg.split_once(':')?;
        let identity = Identity {
            pid: pid.parse().ok()?,
            started: started.parse().ok()?,
        };
        (identity.pid > 0 && identity.started > 0).then_some(identity)
    })
    .collect()
}

fn revalidated(current: Vec<Identity>, requested: &HashSet<Identity>) -> Vec<Identity> {
    current
        .into_iter()
        .filter(|target| requested.contains(target))
        .collect()
}

/// Handle only the explicit, elevated helper invocation. Even caller-supplied PIDs
/// must match a fresh Android Studio classification, creation time and user consent.
pub fn run_elevated_if_requested() -> bool {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some(ELEVATED_FLAG) {
        return false;
    }
    if unsafe { IsUserAnAdmin() } == 0 {
        return true;
    }
    let Some(requested) = parse_targets(args) else {
        return true;
    };
    if requested.is_empty() {
        return true;
    }
    let Ok(before) = snapshot() else {
        return true;
    };
    let selected = revalidated(before.targets, &requested);
    if selected.is_empty() {
        return true;
    }
    let title = wide("关闭 Android Studio");
    let prompt=wide(&format!("将以管理员权限强制关闭 {} 个 Android Studio、Gradle、模拟器和 ADB 相关进程。\n未保存的修改可能丢失。是否继续？",selected.len()));
    let confirmed = unsafe {
        MessageBoxW(
            null_mut(),
            prompt.as_ptr(),
            title.as_ptr(),
            MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2 | MB_SETFOREGROUND,
        )
    } == IDYES;
    if confirmed {
        if let Ok(after) = snapshot() {
            let validated = revalidated(after.targets, &selected.into_iter().collect());
            let _ = terminate(&validated, false);
        }
    }
    true
}

pub fn close_studio() -> Result<String, String> {
    let original = snapshot()?;
    if original.targets.is_empty() && original.unknown == 0 {
        return Ok("没有发现正在运行的 Android Studio 相关进程。".to_owned());
    }
    let status = terminate(&original.targets, unsafe { IsUserAnAdmin() } == 0);
    std::thread::sleep(Duration::from_millis(300));
    let remaining = original
        .targets
        .iter()
        .filter(|target| still_running(target))
        .count();
    if remaining > 0 || original.unknown > 0 {
        let mut message = status.err().unwrap_or_default();
        if remaining > 0 {
            message.push_str(&format!("仍有 {remaining} 个进程未关闭。"));
        }
        if original.unknown > 0 {
            message.push_str(&format!(
                "另有 {} 个进程无法核对启动时间，已跳过。",
                original.unknown
            ));
        }
        return Err(message);
    }
    Ok(format!("已关闭 {} 个相关进程。", original.targets.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn process(pid: u32, started: u64, parent: u32, root: bool) -> Process {
        Process {
            identity: Identity { pid, started },
            parent,
            root,
        }
    }

    #[test]
    fn select_only_android_runtimes() {
        assert!(direct("studio64.exe") && direct("adb.exe"));
        assert!(android_runtime("java.exe", "java GradleDaemon 8.7", ""));
        assert!(android_runtime(
            "javaw.exe",
            "org.jetbrains.kotlin.daemon.KotlinCompileDaemon",
            ""
        ));
        assert!(!android_runtime("java.exe", "java example.Server", ""));
        assert!(android_runtime(
            "qemu-system-x86_64.exe",
            "",
            r"D:\Android\Sdk\emulator\qemu-system-x86_64.exe"
        ));
        assert!(!android_runtime(
            "qemu-system-x86_64.exe",
            "",
            r"D:\qemu\qemu-system-x86_64.exe"
        ));
    }

    #[test]
    fn descendants_respect_parent_lifetime_and_skip_the_toolbar() {
        let processes = [
            process(13, 90, 10, false),
            process(12, 120, 11, false),
            process(11, 110, 10, false),
            process(10, 100, 1, true),
            process(14, 150, 10, false),
            process(15, 160, 14, false),
        ];
        let ids: Vec<_> = select(&processes, 14).iter().map(|p| p.pid).collect();
        assert_eq!(ids, [12, 11, 10]);
    }

    #[test]
    fn requested_identity_must_still_be_an_android_target() {
        let requested = parse_targets(
            ["10:100", "11:110", "23:600"]
                .into_iter()
                .map(str::to_owned),
        )
        .unwrap();
        let current = select(
            &[
                process(10, 100, 1, true),
                process(11, 310, 1, true),
                process(23, 600, 1, false),
                process(24, 650, 1, true),
            ],
            42,
        );
        assert_eq!(
            revalidated(current, &requested),
            [Identity {
                pid: 10,
                started: 100
            }]
        );
        assert!(parse_targets(["0:1".to_owned()].into_iter()).is_none());
        assert!(parse_targets(["10:100".to_owned(), "11".to_owned()].into_iter()).is_none());
    }
}
