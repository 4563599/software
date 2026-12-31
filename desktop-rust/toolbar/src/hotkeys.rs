//! Keys that work in all of Windows: one opens Claude or puts it away, another one does so with Codex, and the others
//! start the tools for the screen.
//! They have a thread of their own, so that a menu or a question of the bar does not hold them up.

use crate::{
    actions,
    app::App,
    programs::{self, NAMES},
    settings, toolbar,
};
use serde_json::{json, Map, Value};
use std::{
    cell::Cell,
    fs, io,
    path::PathBuf,
    ptr::null_mut,
    sync::atomic::{AtomicU32, Ordering::SeqCst},
    thread,
};
use windows_sys::Win32::{
    System::Threading::GetCurrentThreadId,
    UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

/// A key and what is held down with it, counted the way `RegisterHotKey` does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hotkey {
    pub modifiers: u32,
    pub key: VIRTUAL_KEY,
}

/// The tools for the screen, as the file calls them and as the user does. In small letters the first one is what
/// `desktop-screen.exe` is started with.
pub const TOOLS: [(&str, &str); 4] = [
    ("Capture", "截屏"),
    ("Color", "屏幕取色"),
    ("Ruler", "量尺寸"),
    ("Text", "提取文字"),
];
/// Where the tools begin among the keys. The programs come before them, in the order of `programs::NAMES`.
pub const TOOL: usize = NAMES.len();
pub const COUNT: usize = TOOL + TOOLS.len();
pub type Hotkeys = [Option<Hotkey>; COUNT];

/// What the keys are for, as the file calls it.
fn uses() -> impl Iterator<Item = &'static str> {
    NAMES.into_iter().chain(TOOLS.map(|(name, _)| name))
}

const MODIFIERS: [(u32, &[VIRTUAL_KEY], &str); 4] = [
    (MOD_CONTROL, &[VK_CONTROL], "Ctrl"),
    (MOD_ALT, &[VK_MENU], "Alt"),
    (MOD_SHIFT, &[VK_SHIFT], "Shift"),
    (MOD_WIN, &[VK_LWIN, VK_RWIN], "Win"),
];

pub fn is_modifier(key: VIRTUAL_KEY) -> bool {
    MODIFIERS.iter().any(|(_, keys, _)| keys.contains(&key))
}

/// Which of Ctrl, Alt, Shift and Win are down.
pub fn held() -> u32 {
    let down = |key: &VIRTUAL_KEY| unsafe { GetKeyState((*key).into()) } < 0;
    let held = MODIFIERS
        .iter()
        .filter(|(_, keys, _)| keys.iter().any(down));
    held.map(|(bit, ..)| bit).sum()
}

/// Such as “Ctrl + Alt + ”.
pub fn prefix(modifiers: u32) -> String {
    let held = MODIFIERS.iter().filter(|(bit, ..)| modifiers & bit != 0);
    held.map(|(.., name)| format!("{name} + ")).collect()
}

fn key_name(key: VIRTUAL_KEY) -> String {
    let name = match key {
        VK_F1..=VK_F24 => return format!("F{}", key - VK_F1 + 1),
        VK_NUMPAD0..=VK_NUMPAD9 => return format!("小键盘 {}", key - VK_NUMPAD0),
        VK_MULTIPLY => "小键盘 *",
        VK_ADD => "小键盘 +",
        VK_SUBTRACT => "小键盘 -",
        VK_DECIMAL => "小键盘 .",
        VK_DIVIDE => "小键盘 /",
        VK_BACK => "Backspace",
        VK_TAB => "Tab",
        VK_RETURN => "Enter",
        VK_ESCAPE => "Esc",
        VK_SPACE => "空格",
        VK_PRIOR => "Page Up",
        VK_NEXT => "Page Down",
        VK_END => "End",
        VK_HOME => "Home",
        VK_LEFT => "←",
        VK_UP => "↑",
        VK_RIGHT => "→",
        VK_DOWN => "↓",
        VK_INSERT => "Insert",
        VK_DELETE => "Delete",
        VK_PAUSE => "Pause",
        VK_CAPITAL => "Caps Lock",
        VK_NUMLOCK => "Num Lock",
        VK_SCROLL => "Scroll Lock",
        VK_APPS => "菜单键",
        VK_SNAPSHOT => "Print Screen",
        _ => {
            // What is printed on the key.
            let sign = unsafe { MapVirtualKeyW(key.into(), MAPVK_VK_TO_CHAR) } & 0xffff;
            return char::from_u32(sign)
                .filter(|sign| !sign.is_control())
                .map_or_else(|| format!("按键 {key}"), String::from);
        }
    };
    name.to_owned()
}

/// Registered under what it is for, a bit for each. This one is only for trying.
const TRIAL: usize = 1 << COUNT;

impl Hotkey {
    /// Such as “Ctrl + Alt + C”.
    pub fn text(self) -> String {
        prefix(self.modifiers) + &key_name(self.key)
    }

    /// Why this is not a good choice: with it, no program would get these keys any more.
    fn refusal(self) -> Option<String> {
        let spare = matches!(
            self.key,
            VK_F1..=VK_F24
                | VK_SNAPSHOT
                | VK_PAUSE
                | VK_SCROLL
                | VK_APPS
                | VK_BROWSER_BACK..=VK_LAUNCH_APP2
        );
        if !spare && self.modifiers & !MOD_SHIFT == 0 {
            let text = self.text();
            return Some(format!(
                "{text} 平时打字要用，请配合 Ctrl、Alt 或 Win 一起按。"
            ));
        }
        let common = match self.modifiers {
            MOD_CONTROL => matches!(self.key, VK_A | VK_C | VK_S | VK_V | VK_X | VK_Y | VK_Z),
            MOD_ALT => self.key == VK_F4,
            _ => false,
        };
        common.then(|| format!("{} 在每个程序里都要用，请换一个。", self.text()))
    }

    /// Why this cannot be used, if so.
    pub fn problem(self) -> Option<String> {
        self.refusal().or_else(|| {
            let free = self.register(TRIAL);
            release(TRIAL);
            (!free).then(|| format!("{} 已经被别的程序占用了，请换一个。", self.text()))
        })
    }

    fn register(self, id: usize) -> bool {
        let modifiers = self.modifiers | MOD_NOREPEAT;
        unsafe { RegisterHotKey(null_mut(), id as i32, modifiers, self.key.into()) != 0 }
    }
}

fn release(id: usize) {
    unsafe { UnregisterHotKey(null_mut(), id as i32) };
}

fn file(app: &App) -> PathBuf {
    app.data.join("hotkeys.json")
}

fn read(saved: &Value) -> Option<Hotkey> {
    let number = |name: &str| saved[name].as_u64();
    let hotkey = Hotkey {
        modifiers: number("Modifiers")?.try_into().ok()?,
        key: number("Key")?.try_into().ok()?,
    };
    // Whatever happened to the file, it must not take the letters away from the keyboard.
    hotkey.refusal().is_none().then_some(hotkey)
}

fn load(app: &App) -> Hotkeys {
    let text = fs::read(file(app)).unwrap_or_default();
    let saved: Value = serde_json::from_slice(&text).unwrap_or_default();
    let mut hotkeys = [None; COUNT];
    for (index, name) in uses().enumerate() {
        let hotkey = read(&saved[name]);
        // Only the programs may share one: nothing must come in front of the screen a tool works on.
        if index < TOOL || !hotkeys.contains(&hotkey) {
            hotkeys[index] = hotkey;
        }
    }
    hotkeys
}

/// What the menu of the bar offers: a picture of the screen always, everything else once it has a key. Each with its
/// uses, a bit for each, and the key at the right, after a tab.
pub fn menu(app: &App) -> Vec<(usize, String)> {
    const CAPTURE: usize = 1 << TOOL;
    let name = |uses: usize| {
        let titles = NAMES.into_iter().chain(TOOLS.map(|(_, title)| title));
        let named = titles
            .enumerate()
            .filter(|(index, _)| uses & 1 << index != 0);
        named
            .map(|(_, title)| title)
            .collect::<Vec<_>>()
            .join(" 和 ")
    };
    let mut entries: Vec<_> = groups(&load(app))
        .into_iter()
        .map(|(uses, hotkey)| (uses, format!("{}\t{}", name(uses), hotkey.text())))
        .collect();
    if entries.iter().all(|(uses, _)| *uses != CAPTURE) {
        entries.push((CAPTURE, name(CAPTURE)));
    }
    // The tools come first, as in the window for the keys, then the programs.
    entries.sort_by_key(|(uses, _)| (*uses < CAPTURE, *uses));
    entries
}

fn store(app: &App, hotkeys: &Hotkeys) -> io::Result<()> {
    let set = uses().zip(hotkeys).filter_map(|(name, hotkey)| {
        let Hotkey { modifiers, key } = (*hotkey)?;
        let hotkey = json!({"Modifiers": modifiers, "Key": key});
        Some((name.to_string(), hotkey))
    });
    let saved = Value::Object(set.collect::<Map<_, _>>());
    fs::create_dir_all(&app.data)?;
    fs::write(file(app), saved.to_string())
}

/// Each key with what it is for. The same one for both programs opens them, or puts them away, together.
fn groups(hotkeys: &Hotkeys) -> Vec<(usize, Hotkey)> {
    let mut groups: Vec<(usize, Hotkey)> = Vec::new();
    for (index, hotkey) in hotkeys.iter().enumerate() {
        let Some(hotkey) = *hotkey else { continue };
        match groups.iter_mut().find(|(_, other)| *other == hotkey) {
            Some((uses, _)) => *uses |= 1 << index,
            None => groups.push((1 << index, hotkey)),
        }
    }
    groups
}

thread_local! {
    static SAVED: Cell<Hotkeys> = const { Cell::new([None; COUNT]) };
}

/// The keys in use. Only their thread knows them.
pub fn saved() -> Hotkeys {
    SAVED.get()
}

/// Lets the keys through, so that they can be pressed to choose them.
pub fn pause() {
    (1..TRIAL).for_each(release);
}

/// Registers these keys instead of the ones before. Names those that other programs already have.
fn apply(hotkeys: &Hotkeys) -> Option<String> {
    pause();
    let taken = groups(hotkeys).into_iter();
    let taken = taken.filter(|(uses, hotkey)| !hotkey.register(*uses));
    let names: Vec<_> = taken.map(|(_, hotkey)| hotkey.text()).collect();
    (!names.is_empty()).then(|| names.join("、"))
}

pub fn resume() -> Option<String> {
    apply(&SAVED.get())
}

/// Uses these keys from now on, or says why not and leaves the ones before.
pub fn save(app: &App, hotkeys: Hotkeys) -> Result<(), String> {
    let problem = match apply(&hotkeys) {
        Some(taken) => Some(format!("{taken} 已经被别的程序占用了，请换一个。")),
        None => store(app, &hotkeys)
            .err()
            .map(|error| format!("没有保存下来：{error}")),
    };
    if let Some(problem) = problem {
        resume();
        return Err(problem);
    }
    SAVED.set(hotkeys);
    Ok(())
}

static THREAD: AtomicU32 = AtomicU32::new(0);
const CHOOSE: u32 = WM_APP + 1;
const USE: u32 = WM_APP + 2;

/// Opens the window for choosing the keys.
pub fn choose() {
    unsafe { PostThreadMessageW(THREAD.load(SeqCst), CHOOSE, 0, 0) };
}

/// Does what the key does, for a choice in the menu.
pub fn chosen(uses: usize) {
    unsafe { PostThreadMessageW(THREAD.load(SeqCst), USE, uses, 0) };
}

/// `menu` says that it was chosen in a menu.
fn act(app: &App, uses: usize, menu: bool) {
    if uses < 1 << TOOL {
        programs::toggle(uses);
    } else {
        actions::screen(app, uses.trailing_zeros() as usize - TOOL, menu);
    }
}

pub fn start(app: App) {
    thread::spawn(move || unsafe {
        // Real points of every screen, whatever its scale.
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let mut message = MSG::default();
        // Creates the message queue before the bar may post to it.
        PeekMessageW(&mut message, null_mut(), 0, 0, PM_NOREMOVE);
        THREAD.store(GetCurrentThreadId(), SeqCst);
        SAVED.set(load(&app));
        if let Some(taken) = resume() {
            toolbar::tell(&format!(
                "快捷键 {taken} 已经被别的程序占用了，按了没有反应。在悬浮栏上点右键可以换一个。"
            ));
        }
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            match message.message {
                WM_HOTKEY => act(&app, message.wParam, false),
                USE if message.hwnd.is_null() => act(&app, message.wParam, true),
                CHOOSE if message.hwnd.is_null() => settings::open(&app),
                _ if settings::took(&message) => {}
                _ => {
                    TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn hotkey(modifiers: u32, key: VIRTUAL_KEY) -> Hotkey {
        Hotkey { modifiers, key }
    }

    #[test]
    fn hotkeys_are_written_as_on_the_keyboard() {
        let all = MOD_WIN | MOD_SHIFT | MOD_ALT | MOD_CONTROL;
        for (hotkey, text) in [
            (hotkey(MOD_CONTROL | MOD_ALT, VK_C), "Ctrl + Alt + C"),
            (hotkey(0, VK_F8), "F8"),
            (hotkey(0, VK_SNAPSHOT), "Print Screen"),
            (hotkey(all, VK_F24), "Ctrl + Alt + Shift + Win + F24"),
            (hotkey(MOD_ALT, VK_1), "Alt + 1"),
            (hotkey(MOD_ALT, VK_NUMPAD1), "Alt + 小键盘 1"),
            (hotkey(MOD_CONTROL, VK_SPACE), "Ctrl + 空格"),
            (hotkey(MOD_WIN, VK_LEFT), "Win + ←"),
            (hotkey(0, VK_LAUNCH_APP2), "按键 183"),
        ] {
            assert_eq!(hotkey.text(), text);
        }
        assert_eq!(prefix(0), "");
        assert!(is_modifier(VK_RWIN) && is_modifier(VK_MENU) && !is_modifier(VK_C));
    }

    #[test]
    fn keys_everything_needs_are_refused() {
        for needed in [
            hotkey(0, VK_A),
            hotkey(MOD_SHIFT, VK_A),
            hotkey(0, VK_SPACE),
            hotkey(0, VK_RETURN),
            hotkey(MOD_SHIFT, VK_LEFT),
            hotkey(0, VK_NUMPAD5),
            hotkey(MOD_CONTROL, VK_C),
            hotkey(MOD_CONTROL, VK_V),
            hotkey(MOD_ALT, VK_F4),
        ] {
            assert!(needed.refusal().is_some(), "{}", needed.text());
        }
        for spare in [
            hotkey(0, VK_F8),
            hotkey(MOD_SHIFT, VK_F8),
            hotkey(0, VK_PAUSE),
            hotkey(0, VK_SNAPSHOT),
            hotkey(MOD_ALT, VK_C),
            hotkey(MOD_CONTROL | MOD_ALT, VK_C),
            hotkey(MOD_CONTROL | MOD_SHIFT, VK_V),
            hotkey(MOD_CONTROL, VK_1),
            hotkey(MOD_WIN, VK_F4),
        ] {
            assert_eq!(spare.refusal(), None, "{}", spare.text());
        }
    }

    /// The first ones, and none for the rest.
    fn keys<const SET: usize>(set: [Option<Hotkey>; SET]) -> Hotkeys {
        std::array::from_fn(|index| set.get(index).copied().flatten())
    }

    #[test]
    fn one_key_for_both_is_registered_once() {
        let (one, other) = (hotkey(0, VK_F8), hotkey(MOD_ALT, VK_C));
        assert_eq!(groups(&keys([])), []);
        assert_eq!(groups(&keys([Some(one)])), [(1, one)]);
        assert_eq!(groups(&keys([None, Some(one)])), [(2, one)]);
        assert_eq!(
            groups(&keys([Some(one), Some(other)])),
            [(1, one), (2, other)]
        );
        assert_eq!(
            groups(&keys([Some(one), Some(one), Some(other)])),
            [(3, one), (1 << TOOL, other)]
        );
        let mut last = keys([]);
        last[COUNT - 1] = Some(one);
        assert_eq!(groups(&last), [(TRIAL / 2, one)]);
    }

    #[test]
    fn saved_keys_are_read_again() {
        let app = crate::app::test("hotkeys");
        let none = keys([]);
        assert_eq!(load(&app), none);
        let combination = Some(hotkey(MOD_CONTROL | MOD_ALT, VK_C));
        let each = [VK_F1, VK_F2, VK_F3, VK_F4, VK_F5, VK_F6].map(|key| Some(hotkey(0, key)));
        for hotkeys in [
            keys([combination, Some(hotkey(0, VK_F8))]),
            keys([None, combination, Some(hotkey(0, VK_SNAPSHOT))]),
            keys([combination, combination]),
            each,
            none,
        ] {
            store(&app, &hotkeys).unwrap();
            assert_eq!(load(&app), hotkeys);
        }
        for (text, hotkeys) in [
            ("not json", none),
            ("[]", none),
            (r#"{"Claude":{"Modifiers":3}}"#, none),
            // Neither a letter alone nor a number that is no key.
            (r#"{"Claude":{"Modifiers":0,"Key":65}}"#, none),
            (r#"{"Claude":{"Modifiers":3,"Key":99999}}"#, none),
            (
                r#"{"Claude":{"Modifiers":-1,"Key":67},"Codex":{"Modifiers":3,"Key":67}}"#,
                keys([None, combination]),
            ),
            // A tool needs a key of its own.
            (
                r#"{"Codex":{"Modifiers":3,"Key":67},"Capture":{"Modifiers":3,"Key":67}}"#,
                keys([None, combination]),
            ),
            (
                r#"{"Color":{"Modifiers":3,"Key":67},"Text":{"Modifiers":3,"Key":67}}"#,
                keys([None, None, None, combination]),
            ),
        ] {
            fs::write(file(&app), text).unwrap();
            assert_eq!(load(&app), hotkeys, "{text}");
        }
        fs::remove_dir_all(&app.data).unwrap();
    }

    #[test]
    fn the_menu_shows_what_has_a_key() {
        let app = crate::app::test("menu");
        let alt = |key| Some(hotkey(MOD_ALT, key));
        let capture = 1 << TOOL;
        for (hotkeys, shown) in [
            (keys([]), vec![(capture, "截屏")]),
            (
                keys([alt(VK_C), None, None, alt(VK_F2)]),
                vec![
                    (capture, "截屏"),
                    (capture << 1, "屏幕取色\tAlt + F2"),
                    (1, "Claude\tAlt + C"),
                ],
            ),
            (
                [VK_C, VK_D, VK_F1, VK_F2, VK_F3, VK_F5].map(alt),
                vec![
                    (capture, "截屏\tAlt + F1"),
                    (capture << 1, "屏幕取色\tAlt + F2"),
                    (capture << 2, "量尺寸\tAlt + F3"),
                    (capture << 3, "提取文字\tAlt + F5"),
                    (1, "Claude\tAlt + C"),
                    (2, "Codex\tAlt + D"),
                ],
            ),
            // One key opens both, and so does one line of the menu.
            (
                keys([alt(VK_C), alt(VK_C)]),
                vec![(capture, "截屏"), (3, "Claude 和 Codex\tAlt + C")],
            ),
        ] {
            store(&app, &hotkeys).unwrap();
            let entries = menu(&app);
            let entries: Vec<_> = entries
                .iter()
                .map(|(uses, text)| (*uses, text.as_str()))
                .collect();
            assert_eq!(entries, shown);
        }
        fs::remove_dir_all(&app.data).unwrap();
    }

    #[test]
    fn a_key_another_program_has_is_not_taken() {
        let app = crate::app::test("taken");
        let all = MOD_WIN | MOD_SHIFT | MOD_ALT | MOD_CONTROL;
        let (ours, theirs) = (hotkey(all, VK_F22), hotkey(all, VK_F23));
        let (ready, wait) = std::sync::mpsc::channel();
        let (done, end) = std::sync::mpsc::channel::<()>();
        // Another thread stands for another program: hotkeys belong to a thread.
        let other = thread::spawn(move || {
            ready.send(theirs.register(1)).unwrap();
            let _ = end.recv();
            release(1);
        });
        assert!(wait.recv().unwrap());
        assert_eq!(ours.problem(), None);
        assert!(theirs.problem().unwrap().contains("占用"));
        assert_eq!(save(&app, keys([Some(ours)])), Ok(()));
        assert!(save(&app, keys([Some(ours), Some(theirs)]))
            .unwrap_err()
            .starts_with(&theirs.text()));
        // Nothing changed, neither here nor in the file, and the first key still works.
        assert_eq!(saved(), keys([Some(ours)]));
        assert_eq!(load(&app), keys([Some(ours)]));
        assert!(ours.problem().is_some());
        pause();
        assert_eq!(ours.problem(), None);
        assert_eq!(resume(), None);
        done.send(()).unwrap();
        other.join().unwrap();
        assert_eq!(save(&app, keys([Some(theirs), Some(theirs)])), Ok(()));
        assert_eq!(ours.problem(), None);
        let mut last = keys([]);
        last[COUNT - 1] = Some(ours);
        assert_eq!(save(&app, last), Ok(()));
        assert!(ours.problem().is_some());
        assert_eq!(save(&app, keys([Some(theirs), None, Some(ours)])), Ok(()));
        assert!(ours.problem().is_some());
        pause();
        fs::remove_dir_all(&app.data).unwrap();
    }
}
