//! The Windows side: programs without a console window, the browser window, folders.

use std::env;
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{json, Value};
use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::UI::Shell::{FOLDERID_Downloads, SHGetKnownFolderPath};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetWindowTextW, IsIconic, IsWindowVisible, SetForegroundWindow,
    ShowWindow, SW_RESTORE,
};

/// The page's title, which is also how its window is found again.
pub const TITLE: &str = "手机助手";

pub fn quiet(program: impl AsRef<OsStr>) -> Command {
    let mut command = Command::new(program);
    command
        .creation_flags(0x0800_0000)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

pub fn sdk_roots() -> Vec<PathBuf> {
    let named = ["ANDROID_HOME", "ANDROID_SDK_ROOT"]
        .into_iter()
        .filter_map(env::var_os)
        .map(PathBuf::from);
    let usual = env::var_os("LOCALAPPDATA").map(|root| PathBuf::from(root).join("Android/Sdk"));
    named
        .chain(usual)
        .filter(|root| root.is_absolute())
        .collect()
}

pub fn find_adb() -> Option<PathBuf> {
    let path = env::var_os("PATH").unwrap_or_default();
    env::split_paths(&path)
        .filter(|folder| folder.is_absolute())
        .chain(
            sdk_roots()
                .into_iter()
                .map(|root| root.join("platform-tools")),
        )
        .map(|folder| folder.join("adb.exe"))
        .find(|file| file.is_file())
}

pub fn find_emulator() -> Option<PathBuf> {
    sdk_roots()
        .into_iter()
        .map(|root| root.join("emulator/emulator.exe"))
        .find(|file| file.is_file())
}

pub fn downloads() -> PathBuf {
    let mut raw = std::ptr::null_mut();
    // SAFETY: the call fills `raw` with a terminated string of its own, which is freed after it was copied.
    let known = unsafe {
        let found = SHGetKnownFolderPath(&FOLDERID_Downloads, 0, std::ptr::null_mut(), &mut raw);
        let path = (found == 0 && !raw.is_null()).then(|| {
            let length = (0..).take_while(|at| *raw.add(*at) != 0).count();
            PathBuf::from(std::ffi::OsString::from_wide(std::slice::from_raw_parts(
                raw, length,
            )))
        });
        CoTaskMemFree(raw.cast());
        path
    };
    known.filter(|folder| folder.is_dir()).unwrap_or_else(|| {
        PathBuf::from(env::var_os("USERPROFILE").unwrap_or_default()).join("Downloads")
    })
}

pub fn browser() -> Option<PathBuf> {
    [
        (
            "ProgramFiles(x86)",
            r"Microsoft\Edge\Application\msedge.exe",
        ),
        ("ProgramFiles", r"Microsoft\Edge\Application\msedge.exe"),
        ("ProgramFiles", r"Google\Chrome\Application\chrome.exe"),
        ("LOCALAPPDATA", r"Google\Chrome\Application\chrome.exe"),
    ]
    .iter()
    .filter_map(|(key, path)| env::var_os(key).map(|root| PathBuf::from(root).join(path)))
    .find(|file| file.is_file())
}

/// The window has a browser profile of its own, in which nothing is offered to be remembered.
fn preferences(profile: &Path) -> io::Result<()> {
    let file = profile.join("Default/Preferences");
    if file.exists() {
        return Ok(());
    }
    fs::create_dir_all(profile.join("Default"))?;
    let settings = json!({"credentials_enable_service":false,"credentials_enable_autosignin":false,
        "profile":{"password_manager_enabled":false},"autofill":{"profile_enabled":false,"credit_card_enabled":false}});
    fs::write(file, serde_json::to_vec(&settings)?)
}

/// With a new profile the browser tries to sign in to Windows with an empty password. Windows counts that as a wrong
/// password, and locks the account after ten (https://issues.chromium.org/issues/541310282).
const NO_SIGN_IN: &str = "--disable-features=AutofillAiWalletPrivatePasses";

pub fn open_window(data: &Path, address: &str) -> io::Result<()> {
    let browser = browser().ok_or_else(|| io::Error::other("请先安装 Microsoft Edge 或 Chrome"))?;
    let profile = data.join("browser-phone");
    preferences(&profile)?;
    quiet(browser)
        .arg(format!("--app={address}"))
        .arg(format!("--user-data-dir={}", profile.display()))
        .args([
            "--new-window",
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-sync",
            "--disable-component-update",
            NO_SIGN_IN,
            "--window-size=1180,800",
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    Ok(())
}

/// An empty browser window that can be told to show the DevTools it carries; see `inspect`.
pub fn open_inspector(profile: &Path) -> io::Result<()> {
    let browser = browser().ok_or_else(|| io::Error::other("请先安装 Microsoft Edge 或 Chrome"))?;
    preferences(profile)?;
    quiet(browser)
        .arg(format!("--user-data-dir={}", profile.display()))
        .args([
            "--remote-debugging-port=0",
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-sync",
            "--disable-component-update",
            NO_SIGN_IN,
            "--window-size=1200,820",
            "about:blank",
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    Ok(())
}

unsafe extern "system" fn find(window: HWND, found: LPARAM) -> i32 {
    let mut text = [0u16; 128];
    let class = GetClassNameW(window, text.as_mut_ptr(), text.len() as i32);
    if IsWindowVisible(window) != 0
        && String::from_utf16_lossy(&text[..class.max(0) as usize]) == "Chrome_WidgetWin_1"
    {
        let length = GetWindowTextW(window, text.as_mut_ptr(), text.len() as i32);
        if String::from_utf16_lossy(&text[..length.max(0) as usize]) == TITLE {
            *(found as *mut HWND) = window;
            return 0;
        }
    }
    1
}

/// Brings the open window forward; the program just started by a click may do that.
pub fn show_window() -> bool {
    let mut window: HWND = std::ptr::null_mut();
    // SAFETY: `find` writes only to `window`, which outlives the call.
    unsafe {
        EnumWindows(Some(find), &mut window as *mut HWND as LPARAM);
        if window.is_null() {
            return false;
        }
        if IsIconic(window) != 0 {
            ShowWindow(window, SW_RESTORE);
        }
        SetForegroundWindow(window);
    }
    true
}

pub fn reveal(path: &Path) -> io::Result<()> {
    let mut command = quiet("explorer.exe");
    if path.is_dir() {
        command.arg(path);
    } else {
        // Explorer wants the quotes around the path only.
        command.raw_arg(format!("/select,\"{}\"", path.display()));
    }
    command.spawn().map(|_| ())
}

/// The emulators made in Android Studio, with what their settings say.
pub fn emulators() -> Vec<Value> {
    let home = env::var_os("ANDROID_AVD_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            let user = env::var_os("ANDROID_USER_HOME")
                .map(PathBuf::from)
                .or_else(|| {
                    env::var_os("USERPROFILE").map(|home| PathBuf::from(home).join(".android"))
                });
            user.map(|folder| folder.join("avd"))
        });
    let mut rows: Vec<Value> = home
        .and_then(|folder| fs::read_dir(folder).ok())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|end| end == "ini"))
        .filter_map(|entry| {
            let file = entry.path();
            let name = file.file_stem()?.to_string_lossy().into_owned();
            let place = setting(&fs::read_to_string(&file).ok()?, "path")?;
            let config = fs::read_to_string(Path::new(&place).join("config.ini")).unwrap_or_default();
            let read = |key: &str| setting(&config, key).unwrap_or_default();
            Some(json!({"name":name,"title":read("avd.ini.displayname"),
                "width":read("hw.lcd.width"),"height":read("hw.lcd.height"),"density":read("hw.lcd.density"),
                "abi":read("abi.type"),"image":read("image.sysdir.1"),"memory":read("hw.ramSize")}))
        })
        .collect();
    rows.sort_by_key(|row| row["name"].as_str().unwrap_or_default().to_lowercase());
    rows
}

fn setting(text: &str, key: &str) -> Option<String> {
    text.lines()
        .filter_map(|line| line.split_once('='))
        .find(|(name, _)| name.trim() == key)
        .map(|(_, value)| value.trim().to_owned())
}

pub fn start_emulator(name: &str, mode: &str) -> io::Result<()> {
    let program = find_emulator().ok_or_else(|| {
        io::Error::other("没有找到模拟器程序，请在 Android Studio 里安装 Android Emulator")
    })?;
    let root = program.parent().and_then(Path::parent).map(Path::to_owned);
    let mut command = quiet(&program);
    command.arg("-avd").arg(name);
    match mode {
        "cold" => drop(command.arg("-no-snapshot-load")),
        "wipe" => drop(command.arg("-wipe-data")),
        _ => {}
    }
    if let Some(root) = root {
        // Of two installed SDKs the one this program belongs to.
        command
            .env("ANDROID_SDK_ROOT", &root)
            .env("ANDROID_HOME", &root);
    }
    command
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_are_read_by_their_whole_name() {
        let text = "hw.lcd.width = 1080\nhw.lcd=no\npath=C:\\a=b";
        assert_eq!(setting(text, "hw.lcd.width").as_deref(), Some("1080"));
        assert_eq!(setting(text, "path").as_deref(), Some("C:\\a=b"));
        assert_eq!(setting(text, "hw"), None);
    }

    #[test]
    fn the_downloads_folder_is_found() {
        assert!(downloads().is_absolute());
    }
}
