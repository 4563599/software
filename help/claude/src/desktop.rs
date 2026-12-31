use crate::profiles::{Slot, Store};
use std::{
    ffi::{OsStr, OsString},
    fs::{self, File, OpenOptions},
    io::{self, Error, ErrorKind, Read},
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::{Path, PathBuf},
};
use windows_sys::{
    Win32::{
        Foundation::{CloseHandle, ERROR_NO_MORE_FILES, INVALID_HANDLE_VALUE},
        Storage::FileSystem::*,
        System::{Com::CoTaskMemFree, Diagnostics::ToolHelp::*, WindowsProgramming::DRIVE_FIXED},
        UI::Shell::{
            FOLDERID_LocalAppData, FOLDERID_Profile, FOLDERID_RoamingAppData, SHGetKnownFolderPath,
        },
    },
    core::GUID,
};

pub fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}

pub(crate) fn folder(id: &GUID) -> io::Result<PathBuf> {
    let mut ptr = std::ptr::null_mut();
    // The shell allocates the UTF-16 path with the COM allocator.
    unsafe {
        let hr = SHGetKnownFolderPath(id, 0, std::ptr::null_mut(), &mut ptr);
        if hr < 0 || ptr.is_null() {
            return Err(Error::other("无法定位 Windows 用户目录"));
        }
        let mut len = 0;
        while *ptr.add(len) != 0 {
            len += 1;
        }
        let path = OsString::from_wide(std::slice::from_raw_parts(ptr, len));
        CoTaskMemFree(ptr.cast());
        Ok(PathBuf::from(path))
    }
}

pub fn metadata(path: &Path) -> io::Result<Option<fs::Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 => {
            Err(Error::other("检测到链接或重解析点，已停止"))
        }
        Ok(m) => Ok(Some(m)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

pub fn directory(path: &Path) -> io::Result<bool> {
    match metadata(path)? {
        None => Ok(false),
        Some(m) if m.is_dir() => Ok(true),
        _ => Err(Error::other("资料目录与已有文件冲突")),
    }
}

pub fn validate_parent(parent: &Path) -> io::Result<()> {
    if !matches!(parent.components().next(), Some(std::path::Component::Prefix(p))
        if matches!(p.kind(), std::path::Prefix::Disk(_)))
    {
        return Err(Error::other("只支持本机固定磁盘"));
    }
    for p in parent.ancestors() {
        if !directory(p)? {
            return Err(Error::other("找不到资料所在的目录"));
        }
        if p.parent().is_none() && unsafe { GetDriveTypeW(wide(p).as_ptr()) } != DRIVE_FIXED {
            return Err(Error::other("资料不在本机固定磁盘"));
        }
    }
    Ok(())
}

pub fn identity(path: &Path) -> io::Result<String> {
    if !directory(path)? {
        return Err(Error::other("找不到资料目录"));
    }
    let file = OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return Err(Error::last_os_error());
    }
    if info.dwFileAttributes & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT)
        != FILE_ATTRIBUTE_DIRECTORY
        || (info.nFileIndexHigh == 0 && info.nFileIndexLow == 0)
    {
        return Err(Error::other("无法确认目录身份"));
    }
    Ok(format!(
        "{:08x}:{:08x}{:08x}",
        info.dwVolumeSerialNumber, info.nFileIndexHigh, info.nFileIndexLow
    ))
}

pub fn rename_directory(src: &Path, dst: &Path, expected: &str) -> io::Result<()> {
    if identity(src)? != expected || metadata(dst)?.is_some() {
        return Err(Error::other("目录已改变，拒绝覆盖现有资料"));
    }
    // Neither replace-existing nor copy-across-volumes is permitted.
    if unsafe {
        MoveFileExW(
            wide(src).as_ptr(),
            wide(dst).as_ptr(),
            MOVEFILE_WRITE_THROUGH,
        )
    } == 0
    {
        return Err(Error::last_os_error());
    }
    Ok(())
}

pub fn small_file(path: &Path) -> io::Result<File> {
    let m = metadata(path)?.ok_or_else(|| Error::other("缺少资料索引"))?;
    if !m.is_file() || m.len() > 4096 {
        return Err(Error::other("资料索引格式异常"));
    }
    OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
}

pub fn ensure_closed() -> io::Result<()> {
    if process_exists(|name| {
        matches!(
            name,
            "claude.exe"
                | "claude desktop.exe"
                | "claude-desktop.exe"
                | "claude-code.exe"
                | "claude code.exe"
        )
    })? {
        return Err(Error::other(
            "Claude 仍在运行，请先完全退出（含托盘和同名 CLI）",
        ));
    }
    Ok(())
}

pub(crate) fn system_directory() -> io::Result<PathBuf> {
    use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
    let mut dir = [0u16; 512];
    let n = unsafe { GetSystemDirectoryW(dir.as_mut_ptr(), dir.len() as u32) } as usize;
    if n == 0 || n >= dir.len() {
        return Err(Error::other("无法定位 Windows 系统目录"));
    }
    Ok(PathBuf::from(String::from_utf16_lossy(&dir[..n])))
}

pub(crate) fn process_exists(mut matches_name: impl FnMut(&str) -> bool) -> io::Result<bool> {
    scan_processes(|_, name| matches_name(name))
}
pub(crate) fn scan_processes(mut visit: impl FnMut(u32, &str) -> bool) -> io::Result<bool> {
    // Enumerate process names only. No handle to Claude is opened.
    unsafe {
        let handle = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if handle == INVALID_HANDLE_VALUE {
            return Err(Error::last_os_error());
        }
        let mut row = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut next = Process32FirstW(handle, &mut row);
        let result = loop {
            if next == 0 {
                let e = Error::last_os_error();
                break if e.raw_os_error() == Some(ERROR_NO_MORE_FILES as i32) {
                    Ok(false)
                } else {
                    Err(e)
                };
            }
            let end = row
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(row.szExeFile.len());
            let name = String::from_utf16_lossy(&row.szExeFile[..end]).to_ascii_lowercase();
            if visit(row.th32ProcessID, &name) {
                break Ok(true);
            }
            next = Process32NextW(handle, &mut row);
        };
        CloseHandle(handle);
        result
    }
}

fn msix_name(name: &str) -> bool {
    name.to_ascii_lowercase()
        .strip_prefix("claude_")
        .is_some_and(|s| s.len() == 13 && s.bytes().all(|b| b.is_ascii_alphanumeric()))
}

pub(crate) enum Client {
    Store,
    Classic(PathBuf),
}

impl Client {
    pub fn for_profile(store: &Store) -> io::Result<Self> {
        let name = store
            .live
            .file_name()
            .and_then(OsStr::to_str)
            .unwrap_or_default();
        if name.eq_ignore_ascii_case("Claude_pzs8sxrjxfjjc") {
            return Ok(Self::Store);
        }
        if name.eq_ignore_ascii_case("Claude") {
            let local = folder(&FOLDERID_LocalAppData)?;
            for path in [r"AnthropicClaude\Claude.exe", r"Programs\Claude\Claude.exe"] {
                let exe = local.join(path);
                if metadata(&exe)?.is_some_and(|m| m.is_file()) {
                    validate_parent(exe.parent().unwrap())?;
                    return Ok(Self::Classic(exe));
                }
            }
        }
        Err(Error::other("未找到与当前资料匹配的 Claude 桌面版"))
    }

    pub fn open(self) -> io::Result<()> {
        match self {
            Self::Classic(exe) => {
                std::process::Command::new(&exe)
                    .current_dir(exe.parent().unwrap())
                    .spawn()?;
                Ok(())
            }
            Self::Store => activate_store().map_err(Error::other),
        }
    }
}

fn activate_store() -> windows::core::Result<()> {
    use windows::{
        Win32::{
            System::Com::*,
            UI::Shell::{AO_NONE, ApplicationActivationManager, IApplicationActivationManager},
        },
        core::{PCWSTR, w},
    };
    // Activate the registered desktop app, not a similarly named executable from PATH.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let result = (|| {
            let manager: IApplicationActivationManager = CoCreateInstance(
                &ApplicationActivationManager,
                None,
                CLSCTX_INPROC_SERVER | CLSCTX_LOCAL_SERVER,
            )?;
            manager.ActivateApplication(
                w!("Claude_pzs8sxrjxfjjc!Claude"),
                PCWSTR::null(),
                AO_NONE,
            )?;
            Ok(())
        })();
        CoUninitialize();
        result
    }
}

pub fn discover() -> io::Result<Store> {
    let roaming = folder(&FOLDERID_RoamingAppData)?;
    let msix = folder(&FOLDERID_LocalAppData)?.join("Claude-Data");
    let mut found = Vec::new();
    validate_parent(&roaming)?;
    let classic = Store::new(roaming.join("Claude"));
    if directory(&classic.live)? || directory(&classic.root)? {
        found.push(classic);
    }
    if directory(&msix)? {
        validate_parent(&msix)?;
        let mut names = Vec::new();
        for e in fs::read_dir(&msix)? {
            let e = e?;
            if msix_name(&e.file_name().to_string_lossy()) && directory(&e.path())? {
                names.push(e.path());
            }
        }
        let root = msix.join(crate::profiles::ROOT);
        if directory(&root)? {
            let index = crate::profiles::read_index(&root)?;
            if !msix_name(&index.name) {
                return Err(Error::other("商店版资料索引不匹配"));
            }
            let managed = msix.join(index.name);
            if !names.contains(&managed) {
                names.push(managed);
            }
        }
        found.extend(names.into_iter().map(Store::new));
    }
    match found.len() {
        1 => Ok(found.remove(0)),
        0 => Err(Error::other("未找到现有 Claude 桌面资料目录")),
        _ => Err(Error::other("发现多套 Claude 资料，无法安全判断当前目录")),
    }
}

// Deliberately separate from the writable Rust store. Old archives are never traversed.
pub fn legacy_status() -> io::Result<String> {
    let base = folder(&FOLDERID_Profile)?.join(".claude-switcher");
    if !directory(&base)? {
        return Ok("未找到原版切换器的记录。".into());
    }
    validate_parent(&base)?;
    let current = base.join("current.txt");
    let active = if metadata(&current)?.is_some() {
        let mut text = String::new();
        small_file(&current)?.take(64).read_to_string(&mut text)?;
        Slot::all()
            .into_iter()
            .find(|s| s.label() == text.trim_start_matches('\u{feff}').trim())
            .map_or("未知", Slot::label)
    } else {
        "未知"
    };
    let mut result = format!("原版上次记录：{active}\n");
    let accounts = base.join("accounts");
    if directory(&accounts)? {
        for s in Slot::all() {
            let kind = if directory(&accounts.join(s.label()))? {
                "有存档"
            } else {
                "无存档"
            };
            result.push_str(&format!("\n{}   {kind}", s.label()));
        }
    }
    result.push_str("\n\n这是独立的历史记录，不代表实时登录状态。Rust 版不导入或改写原版存档。");
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_package_family_names() {
        assert!(msix_name("Claude_123456789abcd"));
        assert!(!msix_name("Claude_1234"));
        assert!(!msix_name("Claude_..\\1234567890"));
        assert!(!msix_name("Other_123456789abcd"));
    }
    #[test]
    fn store_launch_is_bound_to_the_claude_package() {
        let app =
            |name: &str| Client::for_profile(&Store::new(PathBuf::from("Claude-Data").join(name)));
        assert!(matches!(app("claude_pzs8sxrjxfjjc"), Ok(Client::Store)));
        assert!(app("Claude_123456789abcd").is_err());
        assert!(app("Claude_pzs8sxrjxfjjc!Other").is_err());
    }
}
