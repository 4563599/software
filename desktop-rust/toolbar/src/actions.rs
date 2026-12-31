use crate::{
    app::{own_name, wide, App},
    hotkeys, programs, recent, studio, toolbar,
};
use serde_json::{json, Value};
use std::{
    env, fs,
    mem::size_of,
    path::{Path, PathBuf},
    process::{self, Child},
    ptr::null_mut,
    thread,
    time::Duration,
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::{Diagnostics::ToolHelp::*, Threading::*},
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};

pub const TITLES: [&str; 4] = [
    "彻底关闭 Codex / ChatGPT / Claude",
    "关闭 Android Studio",
    "T Notes",
    "开发工具",
];
const QUESTIONS:[&str;2]=[
"将关闭 Codex、ChatGPT、Claude 及确认归属它们的后台进程。\n未保存的对话和任务状态可能丢失。\n需要管理员授权，悬浮栏和 T 记录工具会保留。",
"将强制关闭 Android Studio、Gradle、模拟器和 ADB。\n未保存的修改可能丢失。"
];

pub fn confirm(owner: HWND, index: usize) -> bool {
    index >= 2
        || unsafe {
            MessageBoxW(
                owner,
                wide(QUESTIONS[index]).as_ptr(),
                wide(TITLES[index]).as_ptr(),
                MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
            ) == IDYES
        }
}

pub fn work_area(point: POINT) -> RECT {
    unsafe {
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let monitor = MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST);
        if GetMonitorInfoW(monitor, &mut info) != 0 {
            return info.rcWork;
        }
        RECT {
            left: 0,
            top: 0,
            right: GetSystemMetrics(SM_CXSCREEN),
            bottom: GetSystemMetrics(SM_CYSCREEN),
        }
    }
}

/// The screen a button of the bar is on.
fn screen_of(place: RECT) -> RECT {
    work_area(POINT {
        x: place.left,
        y: place.top,
    })
}

/// Where a window goes that belongs to the button at `place`.
fn bounds(place: RECT, width: i32, height: i32, area: RECT, fit: bool) -> (i32, i32, i32, i32) {
    let mut w = width;
    let mut h = height;
    let above = (place.top - 2 - area.top).max(0);
    let below = (area.bottom - place.bottom - 2).max(0);
    if fit {
        w = w.min(area.right - area.left).max(1);
        h = h.min(area.bottom - area.top).max(1);
        let room = if above >= 240.min(h) || above >= below {
            above
        } else {
            below
        };
        if room > 0 {
            h = h.min(room);
        }
    }
    let x = ((place.left + place.right) / 2 - w / 2)
        .min(area.right - w)
        .max(area.left);
    let y = if above >= h {
        place.top - 2 - h
    } else if below >= h {
        place.bottom + 2
    } else {
        area.top
    };
    (x, y, w, h)
}

pub(crate) fn arguments(command: &str) -> Vec<String> {
    let mut count = 0;
    let command = wide(command);
    unsafe {
        let args = CommandLineToArgvW(command.as_ptr(), &mut count);
        if args.is_null() {
            return Vec::new();
        }
        let mut result = Vec::new();
        for arg in std::slice::from_raw_parts(args, count as usize) {
            let mut len = 0;
            while *arg.add(len) != 0 {
                len += 1;
            }
            let value = String::from_utf16_lossy(std::slice::from_raw_parts(*arg, len));
            result.push(value);
        }
        LocalFree(args.cast());
        result
    }
}

fn profile_matches(command: &str, profile: &Path) -> bool {
    let args = arguments(command);
    let expected = format!("--user-data-dir={}", profile.display()).replace('/', "\\");
    !args.iter().any(|s| s.starts_with("--type="))
        && args.iter().any(|s| {
            s.replace('/', "\\")
                .trim_end_matches('\\')
                .eq_ignore_ascii_case(&expected)
        })
}

fn devtools_script(command: &str) -> Option<PathBuf> {
    let args = arguments(command);
    let mut pairs = args.windows(2);
    let pair = pairs.find(|pair| {
        pair[0].eq_ignore_ascii_case("-File")
            && pair[1]
                .replace('/', "\\")
                .to_ascii_lowercase()
                .ends_with(r"\dev-tools\devtools.ps1")
    })?;
    Some(PathBuf::from(&pair[1]))
}

enum Wanted<'a> {
    Notes(&'a Path),
    Tools(&'a dyn Fn(&Path) -> bool),
}
struct Search<'a> {
    wanted: Wanted<'a>,
    found: HWND,
}

unsafe extern "system" fn find(window: HWND, ctx: LPARAM) -> i32 {
    let search = &mut *(ctx as *mut Search<'_>);
    if IsWindowVisible(window) == 0 || !GetWindow(window, GW_OWNER).is_null() {
        return 1;
    }
    let mut text = [0u16; 96];
    if matches!(search.wanted, Wanted::Notes(_)) {
        let n = GetClassNameW(window, text.as_mut_ptr(), text.len() as i32);
        if String::from_utf16_lossy(&text[..n as usize]) != "Chrome_WidgetWin_1" {
            return 1;
        }
    } else {
        let n = GetWindowTextW(window, text.as_mut_ptr(), text.len() as i32);
        if String::from_utf16_lossy(&text[..n as usize]) != TITLES[3] {
            return 1;
        }
    }
    let mut pid = 0;
    GetWindowThreadProcessId(window, &mut pid);
    let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if h.is_null() {
        return 1;
    }
    let image = studio::image_path(h).to_ascii_lowercase();
    let ok = match search.wanted {
        Wanted::Notes(profile) => {
            (image.ends_with(r"\msedge.exe") || image.ends_with(r"\chrome.exe"))
                && studio::command_line(h).is_some_and(|cmd| profile_matches(&cmd, profile))
        }
        Wanted::Tools(chosen) => {
            image.ends_with(r"\powershell.exe")
                && studio::command_line(h)
                    .and_then(|cmd| devtools_script(&cmd))
                    .is_some_and(|script| chosen(&script))
        }
    };
    CloseHandle(h);
    if ok {
        search.found = window;
        0
    } else {
        1
    }
}

pub fn window(app: &App, notes: bool) -> HWND {
    if notes {
        search(Wanted::Notes(&app.data.join("browser-v3")))
    } else {
        tools(&|_| true)
    }
}

/// The dev tools window whose script is a chosen one.
pub fn tools(chosen: &dyn Fn(&Path) -> bool) -> HWND {
    search(Wanted::Tools(chosen))
}

fn search(wanted: Wanted<'_>) -> HWND {
    let mut search = Search {
        wanted,
        found: null_mut(),
    };
    unsafe {
        EnumWindows(Some(find), (&mut search as *mut Search<'_>) as isize);
    }
    search.found
}

/// The page notes in its title that something is not saved.
pub fn unsaved(notes: HWND) -> bool {
    let mut title = [0u16; 64];
    let n = unsafe { GetWindowTextW(notes, title.as_mut_ptr(), title.len() as i32) };
    String::from_utf16_lossy(&title[..n as usize]).ends_with("未保存")
}

unsafe fn signal(name: &str) {
    let name = wide(&format!(r"Local\{}", own_name(name)));
    let event = OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr());
    if !event.is_null() {
        SetEvent(event);
        CloseHandle(event);
    }
}

/// Closes a window nobody has looked at for a while. T Notes asks first when something is not
/// saved. The dev tools stay when they are busy or have another window open.
pub fn retire(target: HWND, notes: bool) {
    unsafe {
        if notes {
            PostMessageW(target, WM_CLOSE, 0, 0);
        } else {
            signal("CodexDevToolsIdle");
        }
    }
}

pub fn quit(app: &App, notes: bool) {
    let target = window(app, notes);
    if target.is_null() {
        return;
    }
    unsafe {
        if notes {
            PostMessageW(target, WM_CLOSE, 0, 0);
        } else {
            signal("CodexDevToolsQuit");
        }
    }
}

fn position(target: HWND, place: RECT, notes: bool, toggle: bool) {
    unsafe {
        if notes {
            let disable = 1i32;
            DwmSetWindowAttribute(
                target,
                DWMWA_TRANSITIONS_FORCEDISABLED as u32,
                (&disable as *const i32).cast(),
                4,
            );
        }
        if toggle && GetForegroundWindow() == target && IsIconic(target) == 0 {
            ShowWindowAsync(target, SW_MINIMIZE);
            return;
        }
        if IsIconic(target) != 0 {
            ShowWindowAsync(target, SW_RESTORE);
            for _ in 0..25 {
                if IsIconic(target) == 0 {
                    break;
                }
                thread::sleep(Duration::from_millis(20));
            }
        }
        let mut rect = RECT::default();
        if IsZoomed(target) == 0 && IsIconic(target) == 0 && GetWindowRect(target, &mut rect) != 0 {
            let mut placement = WINDOWPLACEMENT {
                length: size_of::<WINDOWPLACEMENT>() as u32,
                ..Default::default()
            };
            if GetWindowPlacement(target, &mut placement) != 0
                && placement.rcNormalPosition.right > placement.rcNormalPosition.left
            {
                rect = placement.rcNormalPosition;
            }
            let (x, y, w, h) = bounds(
                place,
                rect.right - rect.left,
                rect.bottom - rect.top,
                screen_of(place),
                notes,
            );
            SetWindowPos(
                target,
                null_mut(),
                x,
                y,
                w,
                h,
                SWP_NOZORDER | SWP_ASYNCWINDOWPOS | SWP_NOACTIVATE,
            );
        }
    }
    front(target);
}

/// Starts one of the tools for the screen. A program of its own does the work and ends with it. `menu` says that it was
/// chosen in a menu, which has to be gone from the screen first.
pub fn screen(app: &App, tool: usize, menu: bool) {
    let (name, title) = hotkeys::TOOLS[tool];
    let mut command = app.command(app.bin.join("desktop-screen.exe"));
    command.arg(name.to_lowercase());
    if menu {
        command.arg("250");
    }
    // Only the program that got the key or the click may let another one have the keyboard.
    unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    match command.spawn() {
        Ok(_) => toolbar::used(name),
        Err(error) => toolbar::tell(&format!("{title}没有打开：{error}")),
    }
}

/// Puts a window away that the user sees, and brings it to the front otherwise.
pub fn toggle(window: HWND) {
    unsafe {
        if IsIconic(window) != 0 {
            ShowWindowAsync(window, SW_RESTORE);
            front(window);
        } else if programs::seen(window) {
            ShowWindowAsync(window, SW_MINIMIZE);
        } else {
            // A question it asks stands before it.
            front(GetLastActivePopup(window));
        }
    }
}

/// Makes a window the active one, or at least puts it before the others when Windows does not allow that.
pub fn front(target: HWND) {
    unsafe {
        if SetForegroundWindow(target) == 0 {
            for order in [HWND_TOPMOST, HWND_NOTOPMOST] {
                SetWindowPos(
                    target,
                    order,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOMOVE | SWP_ASYNCWINDOWPOS,
                );
            }
            SetForegroundWindow(target);
        }
    }
}

// Edge can keep the dedicated profile open after the last visible window
// closes. In that case the running browser still owns Preferences.
fn profile_in_use(profile: &Path) -> std::io::Result<bool> {
    unsafe {
        let list = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if list == INVALID_HANDLE_VALUE {
            return Err(std::io::Error::last_os_error());
        }
        let mut item = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut ok = Process32FirstW(list, &mut item);
        let mut found = false;
        while ok != 0 {
            let n = item
                .szExeFile
                .iter()
                .position(|&v| v == 0)
                .unwrap_or(item.szExeFile.len());
            let name = String::from_utf16_lossy(&item.szExeFile[..n]).to_ascii_lowercase();
            if matches!(name.as_str(), "msedge.exe" | "chrome.exe") {
                let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, item.th32ProcessID);
                if !process.is_null() {
                    found = studio::command_line(process)
                        .is_some_and(|cmd| profile_matches(&cmd, profile));
                    CloseHandle(process);
                    if found {
                        break;
                    }
                }
            }
            ok = Process32NextW(list, &mut item);
        }
        CloseHandle(list);
        Ok(found)
    }
}

fn browser_preferences(profile: &Path) -> std::io::Result<()> {
    let file = profile.join("Default/Preferences");
    let mut config: Value = match fs::read(&file) {
        Ok(raw) => serde_json::from_slice(&raw)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => json!({}),
        Err(e) => return Err(e),
    };
    if !config.is_object() {
        return Err(std::io::Error::other("Invalid profile"));
    }
    let before = config.clone();
    for key in ["profile", "autofill"] {
        if !config[key].is_object() {
            config[key] = json!({});
        }
    }
    config["credentials_enable_service"] = json!(false);
    config["credentials_enable_autosignin"] = json!(false);
    config["profile"]["password_manager_enabled"] = json!(false);
    config["autofill"]["profile_enabled"] = json!(false);
    config["autofill"]["credit_card_enabled"] = json!(false);
    if before != config && !profile_in_use(profile)? {
        fs::create_dir_all(file.parent().unwrap())?;
        let temp = file.with_extension("tnotes-tmp");
        fs::write(&temp, serde_json::to_vec(&config)?)?;
        fs::rename(temp, file)?;
    }
    Ok(())
}

/// Edge comes with much that this window never uses. Without its background add-ons, the page it keeps ready for the
/// next address and a process of its own for the network, it needs a quarter less memory. Without updates of its
/// extra parts it does not load hundreds of megabytes of them into the profile either.
///
/// AutofillAiWalletPrivatePasses makes Edge try to sign in to Windows with an empty password whenever a profile is new.
/// Windows counts that as a wrong password, and locks the account after ten (https://issues.chromium.org/issues/541310282).
/// Edge only goes by the last switch of this kind, so all features to turn off belong in this one.
const LEAN: [&str; 5] = [
    "--disable-component-update",
    "--disable-background-networking",
    "--disable-component-extensions-with-background-pages",
    "--disable-features=SpareRendererForSitePerProcess,AutofillAiWalletPrivatePasses",
    "--enable-features=NetworkServiceInProcess2",
];

/// The largest of these parts, from the time when they were still updated.
fn remove_parts(profile: &Path) {
    let parts = ["component_crx_cache", "ProvenanceData"].map(|name| profile.join(name));
    if parts.iter().any(|part| part.is_dir()) && matches!(profile_in_use(profile), Ok(false)) {
        for part in parts {
            let _ = fs::remove_dir_all(part);
        }
    }
}

fn open_notes(app: &App, place: RECT) -> Result<(), String> {
    let browser = [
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
    .find(|p| p.is_file())
    .ok_or("请先安装 Microsoft Edge 或 Chrome。")?;
    let profile = app.data.join("browser-v3");
    browser_preferences(&profile)
        .map_err(|e| format!("无法设置 T Notes 专用浏览器的隐私选项。\n{e}"))?;
    remove_parts(&profile);
    let (x, y, w, h) = bounds(place, 470, 810, screen_of(place), true);
    app.command(browser)
        .arg(format!("--app=http://127.0.0.1:{}/?v=4", app.port))
        .arg(format!("--user-data-dir={}", profile.display()))
        .args([
            "--new-window",
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-sync",
        ])
        .args(LEAN)
        .arg(format!("--window-position={x},{y}"))
        .arg(format!("--window-size={w},{h}"))
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Starts the dev tools. With the name of one of their tools only the window of that one shows itself.
pub fn start_tools(app: &App, place: RECT, tool: Option<&str>) -> Result<Child, String> {
    let (width, height) = (place.right - place.left, place.bottom - place.top);
    app.command(app.powershell())
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "RemoteSigned",
            "-WindowStyle",
            "Hidden",
            "-File",
        ])
        .arg(app.assets.join("dev-tools").join("DevTools.ps1"))
        .arg("-Anchor")
        .arg(format!("p{},{},{width},{height}", place.left, place.top))
        .args(tool.map(|tool| ["-Tool", tool]).into_iter().flatten())
        .spawn()
        .map_err(|e| e.to_string())
}

fn launch(app: &App, place: RECT, notes: bool) -> Result<String, String> {
    if notes {
        app.ensure_backend()?;
    }
    let target = window(app, notes);
    if !target.is_null() {
        position(target, place, notes, true);
        return Ok(String::new());
    }
    if notes {
        open_notes(app, place)?;
    } else {
        start_tools(app, place, None)?;
    }
    for _ in 0..80 {
        thread::sleep(Duration::from_millis(200));
        let target = window(app, notes);
        if !target.is_null() {
            position(target, place, notes, false);
            return Ok(String::new());
        }
    }
    Err(recent::NO_WINDOW.into())
}

// Keep the original audited, elevated cleanup worker and its multi-pass result checks.
fn close_ai(app: &App) -> Result<String, String> {
    let worker = app.assets.join("ai-process-cleanup-worker.ps1");
    if !worker.is_file() {
        return Err("未找到清理程序。".into());
    }
    let id = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    let result = app.assets.join(format!("ai-cleanup-result-{id:032x}.json"));
    let params=wide(&format!("-NoProfile -NonInteractive -ExecutionPolicy RemoteSigned -WindowStyle Hidden -File \"{}\" -Mode Clean -ResultPath \"{}\" -ProtectedProcessId {}",worker.display(),result.display(),process::id()));
    let exe = wide(&app.powershell().to_string_lossy());
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: exe.as_ptr(),
        lpParameters: params.as_ptr(),
        nShow: SW_HIDE,
        ..Default::default()
    };
    unsafe {
        if ShellExecuteExW(&mut info) == 0 || info.hProcess.is_null() {
            return Err("管理员授权已取消，或清理检查未完成。".into());
        }
        let wait = WaitForSingleObject(info.hProcess, INFINITE);
        CloseHandle(info.hProcess);
        if wait != WAIT_OBJECT_0 {
            return Err("清理检查未完成。".into());
        }
    }
    let report: Value = fs::read(&result)
        .ok()
        .and_then(|s| serde_json::from_slice(&s).ok())
        .ok_or("未收到清理结果。")?;
    let count = report["ClosedCount"].as_u64().unwrap_or(0);
    if report["Status"] == "Complete" {
        let _ = fs::remove_file(result);
        Ok(format!(
            "已关闭 {count} 个相关进程，并完成多轮复查。\n悬浮栏和 T 记录工具保持运行。"
        ))
    } else {
        Err(format!(
            "未能确认全部关闭。结果文件位于\n{}",
            result.display()
        ))
    }
}

/// `place` is where the button is, with what stands beside it.
pub fn run(app: &App, index: usize, place: RECT) -> Result<String, String> {
    match index {
        0 => close_ai(app),
        1 => studio::close_studio(),
        2 | 3 => launch(app, place, index == 2),
        _ => Err("无效操作".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn devtools_script_must_be_the_launched_file() {
        let devtools_matches = |command: &str| devtools_script(command).is_some();
        assert!(devtools_matches(
            r#"powershell.exe -File "C:\Desktop Tools\dev-tools/DevTools.ps1" -Anchor p0,0,52,52"#
        ));
        assert!(devtools_matches(
            r"powershell.exe -file C:\中文\dev-tools\DevTools.ps1"
        ));
        assert!(!devtools_matches(
            r"powershell.exe -File C:\dev-tools\DevTools.ps1.bak"
        ));
        assert!(!devtools_matches(
            r"powershell.exe -Command type C:\dev-tools\DevTools.ps1"
        ));
    }
    #[test]
    fn matches_only_dedicated_browser() {
        let p = Path::new(r"C:\my notes\browser-v3");
        assert!(profile_matches(
            r#"chrome.exe "--user-data-dir=C:\my notes\browser-v3" --new-window"#,
            p
        ));
        assert!(profile_matches(
            r#"msedge.exe --user-data-dir="C:\my notes\browser-v3""#,
            p
        ));
        assert!(!profile_matches(
            r#"chrome.exe "--user-data-dir=C:\my notes\browser-v3-other""#,
            p
        ));
        assert!(!profile_matches(
            r#"chrome.exe "--user-data-dir=C:\my notes\browser-v3" --type=renderer"#,
            p
        ));
    }
    #[test]
    fn only_parts_of_the_browser_are_removed() {
        let profile = env::temp_dir().join(format!("desktop-profile-{}", process::id()));
        for name in ["component_crx_cache", "ProvenanceData", "Default"] {
            fs::create_dir_all(profile.join(name)).unwrap();
            fs::write(profile.join(name).join("file"), "x").unwrap();
        }
        remove_parts(&profile);
        let left: Vec<_> = fs::read_dir(&profile)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(left, ["Default"]);
        fs::remove_dir_all(&profile).unwrap();
    }
    #[test]
    fn notes_above_or_below_and_contained() {
        let area = RECT {
            left: -1200,
            top: 0,
            right: 0,
            bottom: 900,
        };
        let button = |left, top| RECT {
            left,
            top,
            right: left + 52,
            bottom: top + 52,
        };
        assert_eq!(
            bounds(button(-100, 780), 470, 810, area, true),
            (-470, 0, 470, 778)
        );
        assert_eq!(
            bounds(button(-1199, 8), 470, 810, area, true),
            (-1200, 62, 470, 810)
        );
        assert_eq!(
            bounds(button(-600, 500), 360, 260, area, false),
            (-754, 238, 360, 260)
        );
        // With the small round button above it, and under it.
        let (mut high, mut low) = (button(-600, 500), button(-1199, 8));
        high.top -= recent::ROOM;
        low.bottom += recent::ROOM;
        assert_eq!(bounds(high, 360, 260, area, false), (-754, 192, 360, 260));
        assert_eq!(bounds(low, 470, 810, area, true), (-1200, 108, 470, 792));
    }
}
