//! 改 hosts: the window in which the entries of the hosts file are switched, added, changed and saved.

use std::{
    cell::RefCell,
    collections::VecDeque,
    fs, io,
    mem::size_of,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{
            ApplicationInstallationAndServicing::*, LibraryLoader::GetModuleHandleW,
            SystemInformation::GetSystemWindowsDirectoryW,
        },
        UI::{
            Controls::*, HiDpi::*, Input::KeyboardAndMouse::*, Shell::ShellExecuteW,
            WindowsAndMessaging::*,
        },
    },
};

use crate::{
    canvas::*,
    hosts::{self, Entry, Hosts},
    shot::{nearest, screens},
    system,
};

const CLASS: *const u16 = w!("DesktopTools.Hosts");
const WIDE: i32 = 800;
const HIGH: i32 = 600;
const ROW: i32 = 40;
/// The name of the job for `helper`.
pub const HELPER: &str = "hosts-write";

#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    Row(usize),
    Switch(usize),
    Remove(usize),
    Add,
    Cancel,
    Save,
    Restore,
    Backups,
    Thumb,
}

#[derive(Clone, Copy, PartialEq)]
enum Tone {
    Plain,
    Good,
    Problem,
}

/// The fields to type in, in this order.
const ADDRESS: usize = 0;
const NAMES: usize = 1;
const NOTE: usize = 2;
const SEARCH: usize = 3;
const HINTS: [&str; 4] = [
    "IP 地址",
    "域名，几个就用空格隔开",
    "备注，可以不填",
    "搜索",
];

/// Everything that is drawn.
struct View {
    hosts: Hosts,
    path: PathBuf,
    /// The numbers of the entries that match the search.
    shown: Vec<usize>,
    /// How many points of the list are above what is seen.
    above: i32,
    over: Option<Part>,
    pressed: Option<Part>,
    /// The entry that is in the fields to be changed.
    chosen: Option<usize>,
    /// Whether the fields hold something that the list does not have yet.
    typing: bool,
    focus: Option<usize>,
    message: (String, Tone),
    /// Whether the copies of older versions are offered.
    saved: bool,
    scale: f32,
}

impl View {
    fn new(path: PathBuf, bytes: &[u8], scale: f32) -> Self {
        let mut view = Self {
            hosts: Hosts::new(bytes),
            path,
            shown: Vec::new(),
            above: 0,
            over: None,
            pressed: None,
            chosen: None,
            typing: false,
            focus: None,
            message: (String::new(), Tone::Plain),
            saved: false,
            scale,
        };
        view.search("");
        view
    }

    fn of(&self, length: i32) -> i32 {
        scaled(length, self.scale)
    }

    fn place(&self, x: i32, y: i32, wide: i32, high: i32) -> RECT {
        RECT {
            left: self.of(x),
            top: self.of(y),
            right: self.of(x + wide),
            bottom: self.of(y + high),
        }
    }

    fn field(&self, index: usize) -> RECT {
        match index {
            ADDRESS => self.place(24, 76, 158, 36),
            NAMES => self.place(190, 76, 296, 36),
            NOTE => self.place(494, 76, 172, 36),
            _ => self.place(WIDE - 24 - 210, 20, 210, 36),
        }
    }

    fn add(&self) -> RECT {
        let wide = if self.chosen.is_some() { 62 } else { 102 };
        self.place(674, 76, wide, 36)
    }

    fn cancel(&self) -> RECT {
        self.place(740, 76, 36, 36)
    }

    fn card(&self) -> RECT {
        self.place(24, 126, WIDE - 48, HIGH - 126 - 68)
    }

    fn list(&self) -> RECT {
        self.place(25, 158, WIDE - 50, HIGH - 158 - 72)
    }

    fn save(&self) -> RECT {
        self.place(WIDE - 24 - 104, HIGH - 54, 104, 36)
    }

    fn restore(&self) -> RECT {
        self.place(WIDE - 24 - 104 - 8 - 76, HIGH - 54, 76, 36)
    }

    fn backups(&self) -> RECT {
        self.place(WIDE - 24 - 104 - 8 - 76 - 84, HIGH - 54, 76, 36)
    }

    fn row(&self, index: usize) -> RECT {
        let list = self.list();
        let high = self.of(ROW);
        area(
            list.left,
            list.top + index as i32 * high - self.above,
            width(list),
            high,
        )
    }

    fn switch(&self, row: RECT) -> RECT {
        let (wide, high) = (self.of(34), self.of(18));
        area(
            row.left + self.of(15),
            row.top + (height(row) - high) / 2,
            wide,
            high,
        )
    }

    fn remove(&self, row: RECT) -> RECT {
        area(row.right - self.of(46), row.top, self.of(36), height(row))
    }

    /// How far the list can be moved, and the handle for that.
    fn most(&self) -> i32 {
        let all = self.shown.len() as i32 * self.of(ROW);
        (all - height(self.list())).max(0)
    }

    fn thumb(&self) -> Option<RECT> {
        let most = self.most();
        if most == 0 {
            return None;
        }
        let list = grown(self.list(), -self.of(3));
        let share = height(list) as f32 / (most + height(list)) as f32;
        let high = ((height(list) as f32 * share) as i32).max(self.of(28));
        let free = height(list) - high;
        let top = list.top + (free as f32 * self.above as f32 / most as f32) as i32;
        Some(area(list.right - self.of(6), top, self.of(6), high))
    }

    fn scroll(&mut self, to: i32) {
        self.above = to.clamp(0, self.most());
    }

    /// Whether there is something to save.
    fn changed(&self) -> bool {
        self.typing || self.hosts.changes() > 0
    }

    fn part(&self, at: POINT) -> Option<Part> {
        let changed = self.changed();
        for (place, part, there) in [
            (self.add(), Part::Add, true),
            (self.cancel(), Part::Cancel, self.chosen.is_some()),
            (self.save(), Part::Save, changed),
            (self.restore(), Part::Restore, changed),
            (self.backups(), Part::Backups, self.saved),
        ] {
            if there && within(place, at) {
                return Some(part);
            }
        }
        let thumb = self.thumb();
        if thumb.is_some_and(|thumb| within(grown(thumb, self.of(3)), at)) {
            return Some(Part::Thumb);
        }
        let list = self.list();
        if !within(list, at) {
            return None;
        }
        let index = ((at.y - list.top + self.above) / self.of(ROW)) as usize;
        let number = *self.shown.get(index)?;
        // What another program looks after is only shown.
        if !self.hosts.keeper(number).is_empty() {
            return None;
        }
        let row = self.row(index);
        Some(if within(grown(self.switch(row), self.of(8)), at) {
            Part::Switch(number)
        } else if within(self.remove(row), at) {
            Part::Remove(number)
        } else {
            Part::Row(number)
        })
    }

    fn search(&mut self, words: &str) {
        let words = words.trim().to_lowercase();
        let found = |entry: &Entry| {
            [&entry.address, &entry.names, &entry.note]
                .iter()
                .any(|text| text.to_lowercase().contains(&words))
        };
        self.shown = self
            .hosts
            .entries()
            .filter(|(_, entry)| found(entry))
            .map(|(number, _)| number)
            .collect();
        self.scroll(self.above);
    }

    /// What stands at the bottom as long as there is nothing more important.
    fn status(&self) -> (String, Tone) {
        if !self.message.0.is_empty() {
            return self.message.clone();
        }
        let changes = self.hosts.changes();
        if let Some(name) = self.hosts.doubled() {
            let text = format!("“{name}”有几条开着，IP 不一样，通常只有最前面那条有效");
            return (text, Tone::Problem);
        }
        if changes > 0 {
            let text = format!("有 {changes} 处改动，还没保存");
            return (text, Tone::Plain);
        }
        ("点一条可以修改，改完要保存".into(), Tone::Plain)
    }

    fn draw_box(&self, canvas: &mut Canvas, place: RECT, focus: bool) {
        canvas.round(place, self.of(6), CARD);
        let (thick, color) = if focus { (1.5, ACCENT) } else { (1.0, BORDER) };
        canvas.ring(place, self.of(6), thick * self.scale, color);
    }

    fn draw_button(&self, canvas: &mut Canvas, place: RECT, words: &str, part: Part, on: bool) {
        let font = Font(Face::Strong, self.of(13));
        let hot = self.over == Some(part);
        let down = hot && self.pressed == Some(part);
        let main = matches!(part, Part::Add | Part::Save);
        let (ground, ink) = match (main, on) {
            (true, true) => (if hot { DARK } else { ACCENT }, 0xFFFFFF),
            (true, false) => (0xB8CDF8, 0xFFFFFF),
            (false, true) if down => (PRESS, TEXT),
            (false, true) if hot => (SOFT, TEXT),
            (false, true) => (CARD, TEXT),
            (false, false) => (PAGE, OFF),
        };
        canvas.round(place, self.of(6), ground);
        if !main {
            canvas.ring(place, self.of(6), self.scale, BORDER);
        }
        canvas.text(place, words, font, ink, CENTER);
    }

    fn draw_row(&self, canvas: &mut Canvas, index: usize) {
        let number = self.shown[index];
        let Some(entry) = self.hosts.entry(number) else {
            return;
        };
        let keeper = self.hosts.keeper(number);
        let row = self.row(index);
        let of_row = [
            Part::Row(number),
            Part::Switch(number),
            Part::Remove(number),
        ];
        let hot = self.over.is_some_and(|part| of_row.contains(&part));
        if self.chosen == Some(number) {
            canvas.fill(row, PRESS);
        } else if hot {
            canvas.fill(row, SOFT);
        }
        let line = area(row.left, row.bottom - 1, width(row), 1);
        canvas.fill(line, 0xEEF1F6);

        let switch = self.switch(row);
        let radius = height(switch) / 2;
        let track = match (entry.on, keeper.is_empty()) {
            (true, true) => ACCENT,
            (true, false) => 0xB8CDF8,
            (false, _) => 0xCBD2DC,
        };
        canvas.round(switch, radius, track);
        let side = height(switch) - self.of(4);
        let edge = self.of(2);
        let left = if entry.on {
            switch.right - edge - side
        } else {
            switch.left + edge
        };
        canvas.round(area(left, switch.top + edge, side, side), side / 2, CARD);

        let ink = if entry.on && keeper.is_empty() {
            TEXT
        } else {
            MUTED
        };
        let column = |from: i32, to: i32| RECT {
            left: row.left + self.of(from),
            right: row.left + self.of(to),
            ..row
        };
        let code = Font(Face::Code, self.of(14));
        let plain = Font(Face::Plain, self.of(13));
        canvas.text(column(66, 226), &entry.address, code, ink, LEFT);
        canvas.text(column(234, 510), &entry.names, code, ink, LEFT);
        if !keeper.is_empty() {
            let words = format!("{keeper} 自己管理，这里不能改");
            canvas.text(column(520, 742), &words, plain, OFF, LEFT);
            return;
        }
        canvas.text(column(520, 700), &entry.note, plain, MUTED, LEFT);
        if hot {
            let color = if self.over == Some(Part::Remove(number)) {
                PROBLEM
            } else {
                OFF
            };
            let icon = Font(Face::Icon, self.of(14));
            canvas.text(self.remove(row), "\u{E74D}", icon, color, CENTER);
        }
    }

    fn draw(&self, canvas: &mut Canvas) {
        let plain = Font(Face::Plain, self.of(12));
        canvas.clip(canvas.whole());
        canvas.fill(canvas.whole(), PAGE);
        let title = Font(Face::Strong, self.of(19));
        canvas.text(self.place(24, 14, 300, 30), "改 hosts", title, TEXT, LEFT);
        let on = self.hosts.entries().filter(|(_, entry)| entry.on).count();
        let about = format!(
            "{}　共 {} 条，开着 {on} 条",
            self.path.display(),
            self.hosts.entries().count()
        );
        canvas.text(self.place(24, 44, 520, 20), &about, plain, MUTED, LEFT);
        for index in 0..HINTS.len() {
            self.draw_box(canvas, self.field(index), self.focus == Some(index));
        }
        let search = self.field(SEARCH);
        let icon = area(search.left, search.top, self.of(34), height(search));
        canvas.text(icon, "\u{E721}", Font(Face::Icon, self.of(13)), OFF, CENTER);
        let words = if self.chosen.is_some() {
            "改好了"
        } else {
            "添加"
        };
        self.draw_button(canvas, self.add(), words, Part::Add, true);
        if self.chosen.is_some() {
            self.draw_button(canvas, self.cancel(), "", Part::Cancel, true);
            let icon = Font(Face::Icon, self.of(11));
            canvas.text(self.cancel(), "\u{E711}", icon, MUTED, CENTER);
        }

        let card = self.card();
        canvas.round(card, self.of(8), CARD);
        canvas.ring(card, self.of(8), self.scale, BORDER);
        let head = area(card.left, card.top, width(card), self.of(32));
        for (from, words) in [(15, "开关"), (66, "IP 地址"), (234, "域名"), (520, "备注")] {
            let place = RECT {
                left: head.left + self.of(from + 1),
                ..head
            };
            canvas.text(place, words, plain, MUTED, LEFT);
        }
        let list = self.list();
        canvas.fill(area(list.left, list.top - 1, width(list), 1), BORDER);
        if self.shown.is_empty() {
            let words = if self.hosts.entries().next().is_none() {
                "还没有条目。在上面填好 IP 和域名，再点“添加”"
            } else {
                "没有找到"
            };
            let font = Font(Face::Plain, self.of(14));
            canvas.text(list, words, font, MUTED, CENTER);
        }
        canvas.clip(list);
        let first = (self.above / self.of(ROW)) as usize;
        let last = first + (height(list) / self.of(ROW)) as usize + 2;
        for index in first..last.min(self.shown.len()) {
            self.draw_row(canvas, index);
        }
        if let Some(thumb) = self.thumb() {
            let hot = self.over == Some(Part::Thumb) || self.pressed == Some(Part::Thumb);
            let color = if hot { OFF } else { 0xCBD2DC };
            canvas.round(thumb, width(thumb) / 2, color);
        }
        canvas.clip(canvas.whole());

        let changed = self.changed();
        self.draw_button(canvas, self.save(), "保存", Part::Save, changed);
        self.draw_button(canvas, self.restore(), "还原", Part::Restore, changed);
        if self.saved {
            self.draw_button(canvas, self.backups(), "看备份", Part::Backups, true);
        }
        let (words, tone) = self.status();
        let color = match tone {
            Tone::Plain => MUTED,
            Tone::Good => 0x15803D,
            Tone::Problem => PROBLEM,
        };
        let end = if self.saved {
            self.backups()
        } else {
            self.restore()
        };
        let place = RECT {
            left: self.of(26),
            right: end.left - self.of(10),
            ..end
        };
        let font = Font(Face::Plain, self.of(13));
        // On two lines when it is long.
        let size = measure(&words, font, Some(width(place)));
        if size.cy > self.of(24) {
            let top = place.top + (height(place) - size.cy) / 2;
            let place = RECT {
                top,
                bottom: top + size.cy,
                ..place
            };
            canvas.text(place, &words, font, color, LINES);
        } else {
            canvas.text(place, &words, font, color, LEFT);
        }
    }
}

thread_local!(static EVENTS: RefCell<VecDeque<(u32, WPARAM, LPARAM)>> = RefCell::default());

unsafe extern "system" fn procedure(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_ERASEBKGND => return 1,
        WM_SETCURSOR if w as HWND == window && l as u16 as u32 == HTCLIENT => return 1,
        WM_PAINT => {
            ValidateRect(window, null());
        }
        WM_DPICHANGED => {
            let place = *(l as *const RECT);
            let (wide, high) = (width(place), height(place));
            let how = SWP_NOZORDER | SWP_NOACTIVATE;
            SetWindowPos(window, null_mut(), place.left, place.top, wide, high, how);
        }
        WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MOUSELEAVE | WM_MOUSEWHEEL
        | WM_COMMAND | WM_CLOSE => {}
        _ => return DefWindowProcW(window, message, w, l),
    }
    EVENTS.with_borrow_mut(|events| events.push_back((message, w, l)));
    0
}

const ACTCTX_FLAG_RESOURCE_NAME_VALID: u32 = 8;
const ACTCTX_FLAG_SET_PROCESS_DEFAULT: u32 = 16;

/// The controls as Windows has drawn them since XP; without this they look as before that.
fn modern() {
    // Not found by its name alone.
    let shell = system::wide(&windows(r"System32\shell32.dll").to_string_lossy());
    let info = ACTCTXW {
        cbSize: size_of::<ACTCTXW>() as u32,
        dwFlags: ACTCTX_FLAG_RESOURCE_NAME_VALID | ACTCTX_FLAG_SET_PROCESS_DEFAULT,
        lpSource: shell.as_ptr(),
        lpResourceName: 124 as *const u16,
        ..Default::default()
    };
    let mut cookie = 0;
    unsafe {
        let context = CreateActCtxW(&info);
        if context != INVALID_HANDLE_VALUE {
            ActivateActCtx(context, &mut cookie);
        }
    }
}

struct Editor {
    window: HWND,
    fields: [HWND; 4],
    canvas: Canvas,
    view: View,
    /// Where the handle of the list was taken hold of.
    grip: i32,
}

impl Editor {
    fn text(&self, field: usize) -> String {
        unsafe {
            let field = self.fields[field];
            let mut text = vec![0u16; GetWindowTextLengthW(field) as usize + 1];
            GetWindowTextW(field, text.as_mut_ptr(), text.len() as i32);
            system::text(&text)
        }
    }

    fn put(&self, field: usize, text: &str) {
        unsafe { SetWindowTextW(self.fields[field], system::wide(text).as_ptr()) };
    }

    fn focus(&self, field: usize) {
        unsafe {
            SetFocus(self.fields[field]);
            SendMessageW(self.fields[field], EM_SETSEL, 0, -1);
        }
    }

    fn arrange(&mut self) {
        let mut inside = RECT::default();
        unsafe {
            self.view.scale = GetDpiForWindow(self.window).max(96) as f32 / 96.0;
            GetClientRect(self.window, &mut inside);
        }
        if let Some(canvas) = Canvas::new(width(inside).max(1), height(inside).max(1)) {
            self.canvas = canvas;
        }
        let font = Font(Face::Plain, self.view.of(14));
        let high = measure("国g", font, None).cy;
        for (index, &field) in self.fields.iter().enumerate() {
            let place = self.view.field(index);
            let left = self.view.of(if index == SEARCH { 34 } else { 10 });
            unsafe {
                SendMessageW(field, WM_SETFONT, handle(font) as WPARAM, 1);
                MoveWindow(
                    field,
                    place.left + left,
                    place.top + (height(place) - high) / 2,
                    width(place) - left - self.view.of(8),
                    high,
                    1,
                );
            }
        }
        self.view.scroll(self.view.above);
    }

    fn paint(&mut self) {
        self.view.draw(&mut self.canvas);
        unsafe {
            let screen = GetDC(self.window);
            self.canvas.show(screen, self.canvas.whole());
            ReleaseDC(self.window, screen);
        }
    }

    fn say(&mut self, words: String, tone: Tone) {
        self.view.message = (words, tone);
    }

    /// See `View::typing`.
    fn typing(&self) -> bool {
        let typed = [ADDRESS, NAMES, NOTE].map(|field| self.text(field));
        let chosen = self.view.chosen;
        match chosen.and_then(|number| self.view.hosts.entry(number)) {
            Some(entry) => typed != [&*entry.address, &entry.names, &entry.note],
            None => typed.iter().any(|text| !text.trim().is_empty()),
        }
    }

    fn done_with_fields(&mut self) {
        self.view.chosen = None;
        for field in [ADDRESS, NAMES, NOTE] {
            self.put(field, "");
        }
    }

    /// Takes what is in the fields as a new entry or as the changed one. False when something is wrong with it.
    fn apply(&mut self) -> bool {
        let [address, names, note] = [ADDRESS, NAMES, NOTE].map(|field| self.text(field));
        let entry = match hosts::typed(&address, &names, &note) {
            Ok(entry) => entry,
            Err(problem) => {
                let field = if problem.contains("IP") {
                    ADDRESS
                } else {
                    NAMES
                };
                self.say(problem, Tone::Problem);
                self.focus(field);
                return false;
            }
        };
        let number = match self.view.chosen {
            Some(number) => {
                let on = self.view.hosts.entry(number).is_some_and(|old| old.on);
                self.view.hosts.set(number, Entry { on, ..entry });
                number
            }
            None => self.view.hosts.add(entry),
        };
        self.done_with_fields();
        self.view.search(&self.text(SEARCH));
        // So that the new one is seen.
        if let Some(index) = self.view.shown.iter().position(|&shown| shown == number) {
            let (row, list) = (self.view.row(index), self.view.list());
            if row.top < list.top || row.bottom > list.bottom {
                self.view.scroll(self.view.above + row.bottom - list.bottom);
            }
        }
        self.focus(ADDRESS);
        true
    }

    fn load(&mut self) {
        match read(&self.view.path) {
            Ok(bytes) => self.view.hosts = Hosts::new(&bytes),
            Err(error) => self.say(format!("读不了这个文件：{error}"), Tone::Problem),
        }
        self.done_with_fields();
        self.view.search(&self.text(SEARCH));
    }

    fn store(&mut self) -> Result<(), String> {
        let path = self.view.path.clone();
        let now = read(&path).map_err(|error| format!("没有保存，读不了这个文件：{error}"))?;
        let Some(bytes) = self.view.hosts.applied(&now) else {
            self.load();
            return Err("没有保存：别的程序刚改过这个文件。已经重新读取，请再改一次".into());
        };
        let folder = backups(&path);
        hosts::back_up(&folder, &now)
            .map_err(|error| format!("没有保存，旧内容备份不了：{error}"))?;
        match hosts::write(&path, &bytes) {
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied && path == file() => {
                self.store_as_administrator(&folder, &bytes)?;
            }
            Err(error) => return Err(format!("没有保存：{error}")),
            Ok(()) => {}
        }
        self.load();
        Ok(())
    }

    fn store_as_administrator(&self, folder: &Path, bytes: &[u8]) -> Result<(), String> {
        let new = folder.join("new");
        fs::write(&new, bytes).map_err(|error| format!("没有保存：{error}"))?;
        let job = format!("{HELPER} \"{}\" {}", new.display(), hosts::mark(bytes));
        let answer = system::as_administrator(self.window, &job);
        let _ = fs::remove_file(&new);
        match answer {
            Some(0) => Ok(()),
            Some(code) => {
                let error = io::Error::from_raw_os_error(code as i32);
                Err(format!("没有保存：{error}"))
            }
            None => Err("没有保存：要允许一次管理员权限才能改这个文件".into()),
        }
    }

    fn save(&mut self) -> bool {
        // An entry that is still in the fields belongs to it.
        if self.typing() && !self.apply() {
            return false;
        }
        self.say("正在保存…".into(), Tone::Plain);
        self.paint();
        let result = self.store();
        let done = result.is_ok();
        match result {
            Ok(()) => {
                self.view.saved = true;
                self.say(
                    "已保存，马上生效。浏览器里没变的话，重开浏览器".into(),
                    Tone::Good,
                );
            }
            Err(problem) => self.say(problem, Tone::Problem),
        }
        done
    }

    /// Whether the window may go: with changes in it, the user is asked.
    fn may_close(&mut self) -> bool {
        if self.view.hosts.changes() == 0 && !self.typing() {
            return true;
        }
        let answer = unsafe {
            MessageBoxW(
                self.window,
                w!("有改动还没保存。要保存再关吗？"),
                w!("改 hosts"),
                MB_YESNOCANCEL | MB_ICONQUESTION,
            )
        };
        match answer {
            IDYES => self.save(),
            IDNO => true,
            _ => false,
        }
    }

    fn click(&mut self, part: Part) {
        self.say(String::new(), Tone::Plain);
        match part {
            Part::Add => {
                self.apply();
            }
            Part::Cancel => self.done_with_fields(),
            Part::Save => {
                self.save();
            }
            Part::Restore => self.load(),
            Part::Backups => {
                let folder = system::wide(&backups(&self.view.path).to_string_lossy());
                unsafe {
                    ShellExecuteW(
                        self.window,
                        w!("open"),
                        folder.as_ptr(),
                        null(),
                        null(),
                        SW_SHOW,
                    )
                };
            }
            Part::Switch(number) => {
                if let Some(entry) = self.view.hosts.entry(number).cloned() {
                    let on = !entry.on;
                    self.view.hosts.set(number, Entry { on, ..entry });
                }
            }
            Part::Remove(number) => {
                if self.view.chosen == Some(number) {
                    self.done_with_fields();
                }
                self.view.hosts.remove(number);
                self.view.search(&self.text(SEARCH));
            }
            Part::Row(number) => {
                let before = self.view.chosen;
                // What was typed is not lost by going on.
                if self.typing() && !self.apply() {
                    return;
                }
                self.done_with_fields();
                let entry = self.view.hosts.entry(number).cloned();
                if let Some(entry) = entry.filter(|_| before != Some(number)) {
                    self.view.chosen = Some(number);
                    self.put(ADDRESS, &entry.address);
                    self.put(NAMES, &entry.names);
                    self.put(NOTE, &entry.note);
                    self.focus(NAMES);
                }
            }
            Part::Thumb => {}
        }
    }

    /// False when the window is to go.
    fn handle(&mut self, message: u32, w: WPARAM, l: LPARAM) -> bool {
        let at = POINT {
            x: l as i16 as i32,
            y: (l >> 16) as i16 as i32,
        };
        match message {
            WM_CLOSE => return !self.may_close(),
            WM_DPICHANGED => self.arrange(),
            WM_MOUSEWHEEL => {
                let step = (w >> 16) as i16 as i32 * self.view.of(ROW) / 40;
                self.view.scroll(self.view.above - step);
            }
            WM_MOUSELEAVE => self.view.over = None,
            WM_MOUSEMOVE if self.view.pressed == Some(Part::Thumb) => {
                if let Some(thumb) = self.view.thumb() {
                    let list = grown(self.view.list(), -self.view.of(3));
                    let free = (height(list) - height(thumb)).max(1) as f32;
                    let share = (at.y - self.grip - list.top) as f32 / free;
                    self.view.scroll((share * self.view.most() as f32) as i32);
                }
            }
            WM_MOUSEMOVE => {
                let before = self.view.over;
                self.view.over = self.view.part(at);
                let shape = if self.view.over.is_some() {
                    IDC_HAND
                } else {
                    IDC_ARROW
                };
                let mut leave = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: self.window,
                    dwHoverTime: 0,
                };
                unsafe {
                    SetCursor(LoadCursorW(null_mut(), shape));
                    TrackMouseEvent(&mut leave);
                }
                if before == self.view.over {
                    return true;
                }
            }
            WM_LBUTTONDOWN => {
                unsafe { SetCapture(self.window) };
                self.view.pressed = self.view.part(at);
                if let Some(thumb) = self.view.thumb() {
                    self.grip = at.y - thumb.top;
                }
            }
            WM_LBUTTONUP => {
                unsafe { ReleaseCapture() };
                let part = self.view.pressed.take();
                if let Some(part) = part.filter(|_| part == self.view.part(at)) {
                    self.click(part);
                }
                self.view.over = self.view.part(at);
            }
            WM_COMMAND => {
                let from = self.fields.iter().position(|&field| field as LPARAM == l);
                match (from, (w >> 16) as u32, w as u16 as i32) {
                    (Some(field), EN_SETFOCUS, _) => self.view.focus = Some(field),
                    (Some(_), EN_KILLFOCUS, _) => self.view.focus = None,
                    (Some(SEARCH), EN_CHANGE, _) => self.view.search(&self.text(SEARCH)),
                    (Some(_), EN_CHANGE, _) => {
                        let typing = self.typing();
                        if typing == self.view.typing {
                            return true;
                        }
                        self.view.typing = typing;
                    }
                    // Enter and Esc
                    (None, _, IDOK) if self.view.focus == Some(SEARCH) => return true,
                    (None, _, IDOK) => {
                        self.say(String::new(), Tone::Plain);
                        self.apply();
                    }
                    (None, _, IDCANCEL) => {
                        self.done_with_fields();
                        self.put(SEARCH, "");
                        self.say(String::new(), Tone::Plain);
                    }
                    _ => return true,
                }
            }
            _ => {}
        }
        self.paint();
        true
    }
}

/// A file of this Windows.
fn windows(name: &str) -> PathBuf {
    let mut folder = [0u16; 260];
    unsafe { GetSystemWindowsDirectoryW(folder.as_mut_ptr(), folder.len() as u32) };
    Path::new(&system::text(&folder)).join(name)
}

fn file() -> PathBuf {
    windows(r"System32\drivers\etc\hosts")
}

/// Without the file there are no entries yet.
fn read(path: &Path) -> io::Result<Vec<u8>> {
    match fs::read(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        result => result,
    }
}

/// Where older versions of a file are kept: for that of Windows with the other data of the tools.
fn backups(path: &Path) -> PathBuf {
    let own = std::env::var_os("LOCALAPPDATA").filter(|_| path == file());
    match own {
        Some(data) => Path::new(&data).join(r"TNotes\hosts-backup"),
        None => path.with_file_name("hosts-backup"),
    }
}

/// Writes the file of Windows as administrator. The exit code, which is that of Windows when it did not work.
pub fn helper(from: &str, mark: &str) -> i32 {
    let bytes = match fs::read(from) {
        Ok(bytes) if hosts::mark(&bytes) == mark => bytes,
        _ => return ERROR_INVALID_DATA as i32,
    };
    match hosts::write(&file(), &bytes) {
        Ok(()) => 0,
        Err(error) => error.raw_os_error().unwrap_or(ERROR_WRITE_FAULT as i32),
    }
}

/// `other` is a file to change instead of that of Windows, for a test.
pub fn run(near: &[HWND], other: Option<PathBuf>) {
    unsafe {
        let open = FindWindowW(CLASS, null());
        if !open.is_null() {
            if IsIconic(open) != 0 {
                ShowWindowAsync(open, SW_RESTORE);
            }
            SetForegroundWindow(open);
            return;
        }
    }
    let path = other.unwrap_or_else(file);
    let bytes = match read(&path) {
        Ok(bytes) => bytes,
        Err(error) => return system::problem(&format!("读不了 {}：{error}", path.display())),
    };
    modern();
    let Some(mut editor) = open(near, path, &bytes) else {
        return system::problem("改 hosts 的窗口没有打开");
    };
    editor.arrange();
    editor.paint();
    unsafe { ShowWindow(editor.window, SW_SHOW) };
    editor.paint();
    editor.focus(ADDRESS);
    loop {
        let mut message = MSG::default();
        unsafe {
            if GetMessageW(&mut message, null_mut(), 0, 0) <= 0 {
                return;
            }
            let control = GetKeyState(VK_CONTROL as i32) < 0;
            match (message.message, control, message.wParam as u8) {
                (WM_KEYDOWN, true, b'S') if editor.view.changed() => {
                    editor.click(Part::Save);
                    editor.paint();
                }
                (WM_KEYDOWN, true, b'F') => editor.focus(SEARCH),
                _ if IsDialogMessageW(editor.window, &message) == 0 => {
                    TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
                _ => {}
            }
        }
        while let Some((message, w, l)) = EVENTS.with_borrow_mut(|events| events.pop_front()) {
            if !editor.handle(message, w, l) {
                unsafe { DestroyWindow(editor.window) };
                return;
            }
        }
    }
}

/// The window in the middle of the one it was opened from.
fn open(near: &[HWND], path: PathBuf, bytes: &[u8]) -> Option<Editor> {
    let seen =
        |window: &&HWND| unsafe { IsWindowVisible(**window) != 0 && IsIconic(**window) == 0 };
    let mut around = RECT::default();
    if let Some(&window) = near.iter().rev().find(seen) {
        unsafe { GetWindowRect(window, &mut around) };
    }
    let mut middle = POINT {
        x: (around.left + around.right) / 2,
        y: (around.top + around.bottom) / 2,
    };
    if width(around) == 0 {
        // Not from a window: the screen on which it was asked for.
        unsafe { GetCursorPos(&mut middle) };
    }
    let screen = nearest(&screens(), middle);
    if width(around) == 0 {
        around = screen.work;
    }
    let mut whole = area(0, 0, scaled(WIDE, screen.scale), scaled(HIGH, screen.scale));
    let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
    unsafe {
        AdjustWindowRectExForDpi(&mut whole, style, 0, 0, (screen.scale * 96.0) as u32);
        let program = GetModuleHandleW(null());
        system::class(CLASS, Some(procedure), IDC_ARROW);
        let (wide, high) = (width(whole), height(whole));
        let left = (around.left + around.right - wide) / 2;
        let top = (around.top + around.bottom - high) / 2;
        let window = CreateWindowExW(
            0,
            CLASS,
            w!("改 hosts"),
            style,
            left.min(screen.work.right - wide).max(screen.work.left),
            top.min(screen.work.bottom - high).max(screen.work.top),
            wide,
            high,
            null_mut(),
            null_mut(),
            program,
            null(),
        );
        if window.is_null() {
            return None;
        }
        // The picture of the tools, which this program lies beside.
        if let Some(folder) = std::env::current_exe()
            .ok()
            .as_deref()
            .and_then(Path::parent)
        {
            let icon = folder.join(r"..\desktop\icons\desktop-tools.ico");
            let icon = system::wide(&icon.to_string_lossy());
            for (kind, size) in [(ICON_BIG, 32), (ICON_SMALL, 16)] {
                let size = scaled(size, screen.scale);
                let icon = LoadImageW(
                    null_mut(),
                    icon.as_ptr(),
                    IMAGE_ICON,
                    size,
                    size,
                    LR_LOADFROMFILE,
                );
                SendMessageW(window, WM_SETICON, kind as WPARAM, icon as LPARAM);
            }
        }
        let fields = HINTS.map(|hint| {
            let field = CreateWindowExW(
                0,
                w!("EDIT"),
                w!(""),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL as u32,
                0,
                0,
                0,
                0,
                window,
                null_mut(),
                program,
                null(),
            );
            let hint = system::wide(hint);
            SendMessageW(field, EM_SETCUEBANNER, 1, hint.as_ptr() as LPARAM);
            // As many names as a line can have, of the greatest length.
            SendMessageW(field, EM_LIMITTEXT, 9 * 254, 0);
            field
        });
        Some(Editor {
            window,
            fields,
            canvas: Canvas::new(1, 1)?,
            view: View::new(path, bytes, screen.scale),
            grip: 0,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "10.0.0.5 api.test web.test # 测试环境\n#192.168.1.8 old.test\n\
        # TailscaleHostsSectionStart\n100.101.102.103 desktop.tail3.ts.net. desktop\n\
        # TailscaleHostsSectionEnd\n10.0.2.2 emulator.test # 模拟器里的本机\n";

    fn view(text: &str, scale: f32) -> View {
        let path = PathBuf::from(r"C:\Windows\System32\drivers\etc\hosts");
        View::new(path, text.as_bytes(), scale)
    }

    fn middle(place: RECT) -> POINT {
        POINT {
            x: (place.left + place.right) / 2,
            y: (place.top + place.bottom) / 2,
        }
    }

    #[test]
    fn a_click_finds_its_part() {
        for scale in [1.0, 1.25, 1.5] {
            let mut view = view(FILE, scale);
            assert_eq!(view.shown.len(), 4);
            let row = view.row(1);
            let number = view.shown[1];
            assert_eq!(view.part(middle(row)), Some(Part::Row(number)));
            assert_eq!(
                view.part(middle(view.switch(row))),
                Some(Part::Switch(number))
            );
            assert_eq!(
                view.part(middle(view.remove(row))),
                Some(Part::Remove(number))
            );
            // That of Tailscale cannot be changed.
            assert_eq!(view.part(middle(view.switch(view.row(2)))), None);
            assert_eq!(view.part(middle(view.add())), Some(Part::Add));
            assert_eq!(view.part(middle(view.save())), None);
            view.hosts.remove(number);
            assert_eq!(view.part(middle(view.save())), Some(Part::Save));
            assert_eq!(view.part(middle(view.cancel())), Some(Part::Add));
            view.chosen = Some(0);
            assert_eq!(view.part(middle(view.cancel())), Some(Part::Cancel));
        }
    }

    #[test]
    fn a_long_list_is_moved_and_searched() {
        let many: String = (0..200)
            .map(|number| format!("10.0.0.1 name{number}.test\n"))
            .collect();
        let mut view = view(&many, 1.0);
        view.scroll(i32::MAX);
        let (list, last) = (view.list(), view.row(199));
        assert_eq!(last.bottom, list.bottom);
        assert_eq!(view.thumb().unwrap().bottom, list.bottom - 3);
        let at = POINT {
            x: list.left + 300,
            y: list.bottom - 5,
        };
        assert_eq!(view.part(at), Some(Part::Row(199)));
        view.search("NAME19");
        assert_eq!(view.shown.len(), 11);
        assert_eq!(view.above, view.most());
        view.search("nothing");
        assert_eq!(
            (view.shown.len(), view.above, view.thumb().is_none()),
            (0, 0, true)
        );
    }

    #[test]
    fn a_field_says_what_belongs_in_it() {
        modern();
        unsafe {
            let parent = HWND_MESSAGE;
            let program = GetModuleHandleW(null());
            let (class, name) = (w!("EDIT"), w!(""));
            let field = CreateWindowExW(
                0,
                class,
                name,
                WS_CHILD,
                0,
                0,
                9,
                9,
                parent,
                null_mut(),
                program,
                null(),
            );
            let hint = system::wide(HINTS[0]);
            assert_ne!(
                SendMessageW(field, EM_SETCUEBANNER, 1, hint.as_ptr() as LPARAM),
                0,
                "{}",
                io::Error::last_os_error()
            );
            DestroyWindow(field);
        }
    }

    #[test]
    fn it_can_be_looked_at() {
        let mut one = view(FILE, 1.0);
        one.focus = Some(NAMES);
        one.chosen = Some(one.shown[0]);
        one.over = Some(Part::Remove(one.shown[1]));
        one.hosts.remove(5);
        one.search("");
        let mut two = view(&FILE.repeat(5), 1.25);
        two.saved = true;
        two.message = (
            "已保存，马上生效。浏览器里没变的话，重开浏览器".into(),
            Tone::Good,
        );
        two.over = Some(Part::Switch(two.shown[0]));
        let empty = view("", 1.0);
        for (name, view) in [("hosts", one), ("hosts-125", two), ("hosts-empty", empty)] {
            let mut canvas = Canvas::new(view.of(WIDE), view.of(HIGH)).unwrap();
            view.draw(&mut canvas);
            save(&canvas, name);
        }
    }
}
