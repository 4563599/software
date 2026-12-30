use std::{
    env, fs,
    hash::{DefaultHasher, Hash, Hasher},
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    os::windows::process::CommandExt,
    path::PathBuf,
    process::Command,
    ptr::{null, null_mut},
    sync::Mutex,
    thread,
    time::Duration,
};
use windows_sys::Win32::{Foundation::*, System::Threading::*, UI::WindowsAndMessaging::*};

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

pub fn message(title: &str, text: &str) {
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(text).as_ptr(),
            wide(title).as_ptr(),
            MB_ICONWARNING,
        );
    }
}

#[derive(Clone)]
pub struct App {
    pub bin: PathBuf,
    pub assets: PathBuf,
    pub data: PathBuf,
    pub port: u16,
}

/// A name that keeps a test apart from the toolbar in use.
pub fn own_name(name: &str) -> String {
    match crate::update::test_root() {
        Some(_) => format!("{name}.Test"),
        None => name.to_owned(),
    }
}

pub struct Instance(HANDLE);

impl Instance {
    pub fn acquire(name: &str) -> Result<Option<Self>, String> {
        let name = format!(r"Local\{}", own_name(name));
        unsafe {
            let h = CreateMutexW(null(), 0, wide(&name).as_ptr());
            if h.is_null() {
                return Err(std::io::Error::last_os_error().to_string());
            }
            if GetLastError() == ERROR_ALREADY_EXISTS {
                CloseHandle(h);
                Ok(None)
            } else {
                Ok(Some(Self(h)))
            }
        }
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}

fn var_path(key: &str) -> Option<PathBuf> {
    env::var_os(key)
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
}

impl App {
    // A shortcut should resume the supervising process from this installation,
    // even after an intentional tray exit. Other portable copies remain separate.
    fn wake_name(&self) -> Vec<u16> {
        let mut hash = DefaultHasher::new();
        self.bin.hash(&mut hash);
        wide(&format!(
            r"Local\DesktopToolsRustWake-{:016x}",
            hash.finish()
        ))
    }

    fn resume(&self) -> bool {
        unsafe {
            let handle = OpenEventW(EVENT_MODIFY_STATE, 0, self.wake_name().as_ptr());
            if handle.is_null() {
                return false;
            }
            let ok = SetEvent(handle) != 0;
            CloseHandle(handle);
            ok
        }
    }

    fn load() -> Result<Self, String> {
        let bin = env::current_exe()
            .map_err(|e| e.to_string())?
            .parent()
            .unwrap()
            .to_owned();
        let assets = var_path("DESKTOP_SOURCE_DIR")
            .or_else(|| {
                bin.ancestors()
                    .map(|p| p.join("desktop"))
                    .find(|p| p.join("dev-tools/DevTools.ps1").is_file())
            })
            .ok_or("找不到界面文件，请完整解压程序包。")?;
        let data = var_path("TNOTES_DATA")
            .or_else(|| var_path("LOCALAPPDATA").map(|p| p.join("TNotes")))
            .ok_or("无法定位 T Notes 数据目录")?;
        let port = env::var("TNOTES_PORT")
            .unwrap_or_else(|_| "47321".into())
            .parse()
            .ok()
            .filter(|p| *p != 0)
            .ok_or("TNOTES_PORT 无效")?;
        Ok(Self {
            bin,
            assets,
            data,
            port,
        })
    }

    pub fn command(&self, path: PathBuf) -> Command {
        let mut c = Command::new(path);
        c.current_dir(&self.assets)
            .env("DESKTOP_SOURCE_DIR", &self.assets)
            .env("DESKTOP_RUST_BIN", &self.bin)
            .env("DESKTOP_RUST_BAR", crate::toolbar::name())
            .creation_flags(CREATE_NO_WINDOW);
        c
    }

    pub fn powershell(&self) -> PathBuf {
        var_path("SystemRoot")
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
            .join(r"System32\WindowsPowerShell\v1.0\powershell.exe")
    }

    pub fn ensure_backend(&self) -> Result<(), String> {
        static GATE: Mutex<()> = Mutex::new(());
        let _lock = GATE.lock().map_err(|_| "启动失败")?;
        if healthy(self.port)? {
            return Ok(());
        }
        let mut backend = self
            .command(self.bin.join("tnotes-backend.exe"))
            .spawn()
            .map_err(|e| format!("笔记后端启动失败\n{e}"))?;
        for _ in 0..60 {
            thread::sleep(Duration::from_millis(100));
            if healthy(self.port)? {
                return Ok(());
            }
            if matches!(backend.try_wait(), Ok(Some(_))) {
                break;
            }
        }
        Err(format!(
            "T Notes 启动失败，请检查端口 {} 和本地配置。",
            self.port
        ))
    }

    // The login process supervises the bar and server independently. An explicit
    // menu exit pauses only the bar. The next login or shortcut brings it back.
    fn watchdog(&self) -> Result<(), String> {
        let Some(_lock) = Instance::acquire("DesktopToolsRustWatchdog")? else {
            return Ok(());
        };
        let event = unsafe { CreateEventW(null(), 0, 0, self.wake_name().as_ptr()) };
        if event.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let wake = Instance(event);
        let mut child = None;
        let mut paused = false;
        let mut requested = false;
        let mut failures = 0;
        let mut ticks = 0u32;
        loop {
            if let Some(ref mut process) = child {
                let status = std::process::Child::try_wait(process).map_err(|e| e.to_string())?;
                if let Some(status) = status {
                    child = None;
                    paused = status.success();
                    if !paused {
                        failures += 1;
                    }
                }
            }
            if requested {
                paused = false;
                failures = 0;
                if child.is_some() {
                    crate::toolbar::reveal();
                }
            }
            if child.is_none() && !paused && failures < 5 {
                child = Some(
                    self.command(self.bin.join("desktop-tools.exe"))
                        .arg("--bar")
                        .spawn()
                        .map_err(|e| e.to_string())?,
                );
            }
            if ticks.is_multiple_of(10) {
                if let Err(e) = self.ensure_backend() {
                    let _ = fs::create_dir_all(&self.data);
                    let _ = fs::write(self.data.join("rust-watchdog.log"), e);
                }
            }
            requested = unsafe { WaitForSingleObject(wake.0, 3000) } == WAIT_OBJECT_0;
            ticks = ticks.wrapping_add(1);
        }
    }
}

pub fn healthy(port: u16) -> Result<bool, String> {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let timeout = Duration::from_millis(500);
    let Ok(mut socket) = TcpStream::connect_timeout(&addr, timeout) else {
        return Ok(false);
    };
    let occupied = || format!("本机端口 {port} 正在被其他程序使用。");
    socket
        .set_read_timeout(Some(timeout))
        .map_err(|_| occupied())?;
    write!(
        socket,
        "GET /health HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n"
    )
    .map_err(|_| occupied())?;
    let mut data = String::new();
    socket
        .take(8192)
        .read_to_string(&mut data)
        .map_err(|_| occupied())?;
    if !valid_health(&data) {
        return Err(occupied());
    }
    Ok(true)
}

fn valid_health(response: &str) -> bool {
    let Some((head, body)) = response.split_once("\r\n\r\n") else {
        return false;
    };
    head.split_whitespace().nth(1) == Some("200")
        && serde_json::from_str::<serde_json::Value>(body).is_ok_and(|v| v["app"] == "TNotes")
}

pub fn run(mode: &str) -> Result<(), String> {
    let app = App::load()?;
    match mode {
        "--self-test" => return crate::toolbar::run(app, true),
        "--watchdog" => return app.watchdog(),
        "--backend-only" => return app.ensure_backend(),
        "--switch" => {
            return crate::update::switch(&app, &env::args().nth(2).unwrap_or_default());
        }
        "" | "--bar" => {}
        _ => return Err("未知启动参数".into()),
    }
    if mode.is_empty() {
        let replaced = crate::upgrade::take_over(&app);
        if app.resume() {
            return Ok(());
        }
        // Goes on like after signing in, whichever way the other version was started.
        if replaced {
            return app.watchdog();
        }
    }
    let Some(_lock) = Instance::acquire("CodexFloatingButton")? else {
        if !crate::toolbar::reveal() && mode.is_empty() {
            return Err(
                "旧版悬浮栏正在运行。请先从旧版右键菜单退出悬浮按钮，再启动 Rust 版。".into(),
            );
        }
        return Ok(());
    };
    if mode.is_empty() {
        let copy = app.clone();
        thread::spawn(move || {
            let _ = copy.ensure_backend();
        });
    }
    crate::toolbar::run(app, false)
}

/// A copy with a data folder of its own. The test that asked for it takes the folder away again.
#[cfg(test)]
pub fn test(name: &str) -> App {
    let data = env::temp_dir().join(format!("desktop-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&data);
    App {
        bin: PathBuf::new(),
        assets: PathBuf::new(),
        data,
        port: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn health_requires_success_and_correct_app() {
        assert!(valid_health("HTTP/1.1 200 OK\r\n\r\n{\"app\":\"TNotes\"}"));
        assert!(!valid_health(
            "HTTP/1.1 500 Error\r\n\r\n{\"app\":\"TNotes\"}"
        ));
        assert!(!valid_health("HTTP/1.1 200 OK\r\n\r\n{\"app\":\"Other\"}"));
    }
}
