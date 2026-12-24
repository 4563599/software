//! Keeps an installed copy up to date by itself. The installer notes the folder it was started from. When another
//! package appears there, it is installed at once, which disturbs nothing that runs. The bar changes to it later,
//! when T Notes and the dev tools are not in use, and goes back when the new version does not come up.

use serde_json::{json, Value};
use std::{
    env, fs,
    fs::{File, OpenOptions},
    io::Write,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::System::{
    SystemInformation::GetLocalTime,
    Threading::{BELOW_NORMAL_PRIORITY_CLASS, CREATE_NO_WINDOW},
};

use crate::{
    app::{healthy, App, Instance},
    toolbar, upgrade,
};

const TEST: &str = "DESKTOP_RUST_TEST_ROOT";

/// Where a test keeps its installation. It also keeps the test apart from the toolbar in use, see `app::own_name`.
pub fn test_root() -> Option<PathBuf> {
    env::var_os(TEST)
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
}

/// An installation, and the version of it that this program is.
#[derive(Clone)]
pub struct Home {
    root: PathBuf,
    id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    Install,
    Switch(String),
}

fn valid(id: &str) -> bool {
    id.len() == 24 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn read(path: &Path) -> Value {
    let text = fs::read_to_string(path).unwrap_or_default();
    serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap_or_default()
}

/// When a package was made, from its mark such as 20261224-143005-1a2b3c4d.
fn made(package: &str) -> Option<String> {
    let number = |from: usize, to: usize| package.get(from..to)?.parse::<u32>().ok();
    let (month, day, hour) = (number(4, 6)?, number(6, 8)?, number(9, 11)?);
    Some(format!(
        "{month} 月 {day} 日 {hour:02}:{:02}",
        number(11, 13)?
    ))
}

impl Home {
    pub fn of(app: &App) -> Option<Self> {
        Self::at(&app.bin)
    }

    /// Copies that were only unpacked are not updated.
    fn at(bin: &Path) -> Option<Self> {
        let version = bin.parent()?;
        let versions = version.parent()?;
        let id = version.file_name()?.to_str()?.to_ascii_lowercase();
        if !versions.file_name()?.eq_ignore_ascii_case("versions") || !valid(&id) {
            return None;
        }
        let root = versions.parent()?.to_owned();
        Some(Self { root, id })
    }

    fn version(&self, id: &str) -> PathBuf {
        self.root.join("versions").join(id)
    }

    fn program(&self, id: &str) -> PathBuf {
        self.version(id).join(r"bin\desktop-tools.exe")
    }

    fn notes(&self) -> Value {
        read(&self.root.join("update.json"))
    }

    fn note(&self, changes: Value) {
        let mut notes = self.notes();
        if !notes.is_object() {
            notes = json!({});
        }
        for (key, value) in changes.as_object().into_iter().flatten() {
            notes[key] = value.clone();
        }
        let file = self.root.join("update.json");
        let part = self.root.join("update.json.part");
        if fs::write(&part, notes.to_string()).is_ok() {
            let _ = fs::rename(part, file);
        }
    }

    /// What there is to tell the user, once.
    pub fn notice(&self) -> Option<String> {
        let text = self.notes()["Notice"].as_str()?.to_owned();
        if text.is_empty() {
            return None;
        }
        self.note(json!({"Notice": ""}));
        Some(text)
    }

    /// The package in the folder, with the mark it was given when it was made.
    fn package(notes: &Value) -> Option<(PathBuf, String)> {
        let source = PathBuf::from(notes["Source"].as_str()?);
        let mark = fs::read_to_string(source.join("package.txt")).ok()?;
        let mark = mark.trim().to_owned();
        (!mark.is_empty()).then_some((source, mark))
    }

    pub fn next(&self) -> Option<Step> {
        let notes = self.notes();
        if Self::package(&notes).is_some_and(|(_, mark)| notes["Package"] != mark.as_str()) {
            return Some(Step::Install);
        }
        // Installed by hand counts as well, and so does an earlier version that was restored.
        let id = self.chosen()?;
        (id != self.id && notes["Failed"] != id.as_str() && self.program(&id).is_file())
            .then_some(Step::Switch(id))
    }

    /// The version the startup entries point to.
    fn chosen(&self) -> Option<String> {
        let state = read(&self.root.join("state.json"));
        let id = state["History"][0].as_str()?;
        (state["Pending"] != true && valid(id)).then(|| id.to_owned())
    }

    /// Copies the new version beside the others and lets the startup entries point to it.
    pub fn install(&self, app: &App) {
        let Some((source, mark)) = Self::package(&self.notes()) else {
            return;
        };
        log(app, &format!("Installing package {mark}"));
        match script(app, &source.join("Install.ps1")) {
            Ok(()) => {
                // A package is handled once, whatever its installer notes.
                if self.notes()["Package"] != mark.as_str() {
                    self.note(json!({ "Package": mark }));
                }
            }
            Err(error) => {
                log(app, &error);
                self.note(json!({
                    "Package": mark,
                    "Notice": format!("新版没有装上，现在的版本照常使用。原因记在 {}", log_file(app).display())
                }));
            }
        }
    }

    /// Lets a program of its own do the change: this one ends on the way.
    pub fn leave(&self, id: &str) {
        let _ = start(&self.program(&self.id), &["--switch", id]);
    }
}

fn log_file(app: &App) -> PathBuf {
    app.data.join("rust-update.log")
}

fn log_open(app: &App) -> Option<File> {
    let file = log_file(app);
    if fs::metadata(&file).is_ok_and(|about| about.len() > 256 * 1024) {
        let _ = fs::remove_file(&file);
    }
    let _ = fs::create_dir_all(&app.data);
    OpenOptions::new().create(true).append(true).open(file).ok()
}

fn log(app: &App, text: &str) {
    let mut now = Default::default();
    unsafe { GetLocalTime(&mut now) };
    if let Some(mut file) = log_open(app) {
        let _ = writeln!(
            file,
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02} {text}",
            now.wYear, now.wMonth, now.wDay, now.wHour, now.wMinute, now.wSecond
        );
    }
}

fn wait(mut child: Child, limit: Duration) -> Result<(), String> {
    let since = Instant::now();
    loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(status) if status.success() => return Ok(()),
            Some(status) => return Err(format!("Ended with {status}")),
            None if since.elapsed() > limit => {
                let _ = child.kill();
                return Err("Took too long".into());
            }
            None => thread::sleep(Duration::from_millis(100)),
        }
    }
}

fn script(app: &App, file: &Path) -> Result<(), String> {
    let mut command = Command::new(app.powershell());
    command
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy"])
        .args(["RemoteSigned", "-File"])
        .arg(file)
        .creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(log_open(app).map_or_else(Stdio::null, Stdio::from));
    if let Some(root) = test_root() {
        command.arg("-TestRoot").arg(root);
    }
    let child = command.spawn().map_err(|e| e.to_string())?;
    wait(child, Duration::from_secs(180)).map_err(|e| format!("{}: {e}", file.display()))
}

/// Starts a version from its own folder. What the running version told its helpers about its files must not reach it.
fn start(program: &Path, args: &[&str]) -> Result<Child, String> {
    let folder = program.parent().and_then(Path::parent);
    Command::new(program)
        .args(args)
        .current_dir(folder.ok_or("No folder")?)
        .env_remove("DESKTOP_SOURCE_DIR")
        .env_remove("DESKTOP_RUST_BIN")
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())
}

/// Whether a version shows its bar and answers for the notes, and goes on doing so.
fn works(app: &App, program: &Path) -> bool {
    let begin = Instant::now();
    let mut since = None;
    while begin.elapsed() < Duration::from_secs(45) {
        thread::sleep(Duration::from_millis(500));
        if toolbar::shown_by(program) && healthy(app.port) == Ok(true) {
            if since.get_or_insert_with(Instant::now).elapsed() >= Duration::from_secs(5) {
                return true;
            }
        } else {
            since = None;
        }
    }
    false
}

/// Changes from this version to another one. Runs in a program of its own that neither version stops.
pub fn switch(app: &App, id: &str) -> Result<(), String> {
    let home = Home::of(app).ok_or("Not installed")?;
    if !valid(id) || id == home.id {
        return Err("No other version".into());
    }
    let Some(_lock) = Instance::acquire("DesktopToolsRustSwitch")? else {
        return Ok(());
    };
    let program = home.program(id);
    log(app, &format!("Changing from {} to {id}", home.id));
    let tested =
        start(&program, &["--self-test"]).and_then(|child| wait(child, Duration::from_secs(30)));
    let begun = tested.is_ok();
    // Opened like this, the new version stops the old one and takes its place.
    let result =
        tested
            .and_then(|()| start(&program, &[]))
            .and_then(|_| match works(app, &program) {
                true => Ok(()),
                false => Err("The new version did not come up".to_owned()),
            });
    let Err(error) = result else {
        let package = home.notes()["Package"].as_str().and_then(made);
        let which = package.map_or(String::new(), |when| format!("到 {when} 打包的版本"));
        home.note(json!({"Failed": "", "Notice": format!("已自动更新{which}")}));
        log(app, "Done");
        return Ok(());
    };
    log(app, &format!("{error}. Going back to {}", home.id));
    upgrade::stop(&program);
    let own = home.version(&home.id);
    let mut restored = script(app, &own.join("Restore.ps1"));
    if home.chosen().as_deref() != Some(home.id.as_str()) {
        // The other version was not the next one but an earlier one.
        restored = script(app, &own.join("Install.ps1"));
    }
    if let Err(error) = &restored {
        log(app, error);
    }
    home.note(json!({
        "Failed": id,
        "Notice": format!("新版没有正常启动，已退回原来的版本。原因记在 {}", log_file(app).display())
    }));
    if begun {
        start(&home.program(&home.id), &["--watchdog"])?;
    }
    restored
}

#[cfg(test)]
mod tests {
    use super::*;

    const OLD: &str = "0123456789abcdef01234567";
    const NEW: &str = "89abcdef0123456789abcdef";

    fn home(name: &str) -> Home {
        let root = env::temp_dir().join(format!("desktop-update-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let home = Home::at(&root.join("versions").join(OLD).join("bin")).unwrap();
        fs::create_dir_all(home.program(NEW).parent().unwrap()).unwrap();
        fs::write(home.program(NEW), "x").unwrap();
        fs::create_dir_all(root.join("package")).unwrap();
        home
    }

    #[test]
    fn only_installed_copies_have_a_home() {
        let home = Home::at(Path::new(&format!(r"C:\Tools\Versions\{OLD}\bin"))).unwrap();
        assert_eq!(home.root, Path::new(r"C:\Tools"));
        assert_eq!(home.id, OLD);
        assert!(Home::at(Path::new(r"D:\portable\bin")).is_none());
        assert!(Home::at(Path::new(r"C:\Tools\versions\new\bin")).is_none());
        assert!(Home::at(Path::new(&format!(r"C:\Tools\other\{OLD}\bin"))).is_none());
    }

    #[test]
    fn a_package_is_installed_once_and_then_changed_to() {
        let home = home("steps");
        assert_eq!(home.next(), None);
        let source = home.root.join("package");
        let mark = |text: &str| fs::write(source.join("package.txt"), text).unwrap();
        let state = |id: &str, pending: bool| {
            let text = json!({"History": [id, OLD], "Pending": pending}).to_string();
            // Windows PowerShell may put a mark in front.
            fs::write(home.root.join("state.json"), format!("\u{feff}{text}")).unwrap();
        };
        state(OLD, false);
        home.note(json!({"Source": source, "Package": "one"}));
        assert_eq!(home.next(), None);
        mark("one\r\n");
        assert_eq!(home.next(), None);
        mark("two\r\n");
        assert_eq!(home.next(), Some(Step::Install));
        home.note(json!({"Package": "two"}));
        assert_eq!(home.next(), None);
        state(NEW, true);
        assert_eq!(home.next(), None);
        state(NEW, false);
        assert_eq!(home.next(), Some(Step::Switch(NEW.into())));
        // One that did not work is not tried again.
        home.note(json!({"Failed": NEW}));
        assert_eq!(home.next(), None);
        home.note(json!({"Failed": ""}));
        state(r"..\..\elsewhere", false);
        assert_eq!(home.next(), None);
        fs::remove_dir_all(&home.root).unwrap();
    }

    #[test]
    fn a_notice_is_given_once() {
        let home = home("notice");
        assert_eq!(home.notice(), None);
        home.note(json!({"Source": "kept", "Notice": "更新了"}));
        assert_eq!(home.notice().as_deref(), Some("更新了"));
        assert_eq!(home.notice(), None);
        assert_eq!(home.notes()["Source"], "kept");
        fs::remove_dir_all(&home.root).unwrap();
    }

    #[test]
    fn the_mark_of_a_package_tells_its_time() {
        assert_eq!(
            made("20261224-143005-1a2b3c4d").as_deref(),
            Some("12 月 24 日 14:30")
        );
        assert_eq!(made("something"), None);
        assert_eq!(made("更新包更新包更新包更新包"), None);
    }
}
