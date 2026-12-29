//! 截屏: a part of the screen as a picture, either a window or a box that is drawn. Things can be marked on it before
//! it is copied, saved or read.

use std::{
    cell::Cell,
    mem::take,
    path::PathBuf,
    ptr::null_mut,
    sync::mpsc::{Receiver, TryRecvError},
    time::{Duration, Instant},
};
use windows_sys::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::*,
        Graphics::Gdi::InvalidateRect,
        System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentProcessId},
        UI::{Controls::EM_SETMARGINS, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

use crate::{
    canvas::*,
    card::{Card, COPIED, NOT_COPIED},
    frame,
    hint::{label, label_place, label_size, Hint},
    lens::{Lens, Line},
    marks::{letters, Kind, Mark},
    overlay::{self, Input, Next, Tool},
    picture,
    pin::cloaked,
    shot::{Screen, Shot},
    system,
    text::{self, Answer, Found},
};

const HINT: Hint =
    Hint("点一下选中窗口，或者按住拖出一个框　Ctrl + A 整个屏幕　滚轮放大　Esc 退出");

const COLORS: [Color; 4] = [0xE5352B, 0xF59E0B, 0x16A34A, 0x2563EB];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Job {
    Draw(Kind),
    Color(usize),
    Undo,
    Read,
    Save,
    Leave,
    Copy,
}

/// The buttons with their icons and what is said about them, in groups.
const JOBS: [&[(Job, &str, &str)]; 4] = [
    &[
        (Job::Draw(Kind::Box), "", "方框"),
        (Job::Draw(Kind::Arrow), "", "箭头"),
        (Job::Draw(Kind::Pen), "\u{E76D}", "画笔"),
        (Job::Draw(Kind::Words), "\u{E8D2}", "文字"),
        (Job::Draw(Kind::Squares), "", "马赛克，框住不想给人看的地方"),
    ],
    &[
        (Job::Color(0), "", "红色"),
        (Job::Color(1), "", "橙色"),
        (Job::Color(2), "", "绿色"),
        (Job::Color(3), "", "蓝色"),
    ],
    &[
        (Job::Undo, "\u{E7A7}", "撤销　Ctrl + Z"),
        (Job::Read, "\u{E8C1}", "提取文字"),
        (Job::Save, "\u{E74E}", "保存成图片文件　Ctrl + S"),
    ],
    &[
        (Job::Leave, "\u{E711}", "退出　Esc"),
        (Job::Copy, "\u{E73E}", "复制　回车或双击"),
    ],
];

fn jobs() -> impl Iterator<Item = &'static (Job, &'static str, &'static str)> {
    JOBS.into_iter().flatten()
}

/// What came of it, and the place on the screens to say so.
pub struct Taken {
    what: What,
    at: POINT,
}

enum What {
    Copied(String),
    Saved(PathBuf),
    Read(Found),
}

impl Taken {
    fn card(self) -> (Card, Option<PathBuf>) {
        match self.what {
            What::Copied(size) => {
                let title = format!("{COPIED}截屏　{size}");
                (
                    Card {
                        title,
                        ..Default::default()
                    },
                    None,
                )
            }
            What::Saved(path) => {
                let card = Card {
                    title: "已保存".into(),
                    body: path.display().to_string(),
                    again: "打开文件夹",
                    ..Default::default()
                };
                (card, Some(path))
            }
            What::Read(found) => {
                let card = Card {
                    again: "",
                    ..found.card()
                };
                (card, None)
            }
        }
    }

    pub fn show(self) {
        let at = self.at;
        let (card, file) = self.card();
        if card.show(at) {
            if let Some(file) = file {
                picture::reveal(&file);
            }
        }
    }
}

/// Where the things around the chosen part are.
#[derive(Default)]
struct Layout {
    screen: Option<Screen>,
    bar: RECT,
    buttons: Vec<RECT>,
    size: RECT,
}

/// The places of the things beside the part, the message, and what is chosen among the buttons.
type Look = (
    Vec<i32>,
    Option<&'static str>,
    Option<usize>,
    Option<Kind>,
    usize,
);

/// The side or corner that is moved, -1 for left or top and 1 for right or bottom; both 0 for all of it.
type Grip = (i32, i32);

struct Typing {
    field: HWND,
    mark: Mark,
}

#[derive(Default)]
pub struct Capture {
    /// The picture darkened, for everything that is not chosen.
    dark: Option<Canvas>,
    /// The windows in the picture, from the front to the back. Until it begins, where they are on the screens.
    pub windows: Vec<RECT>,
    at: POINT,
    lens: Lens,
    /// What is or would be taken.
    part: RECT,
    chosen: bool,
    /// Where the button went down for a box.
    from: Option<POINT>,
    /// What is moved, from where, and the part as it was.
    grip: Option<(Grip, POINT, RECT)>,
    kind: Option<Kind>,
    color: usize,
    marks: Vec<Mark>,
    /// The last mark is still being drawn.
    drawing: bool,
    typing: Option<Typing>,
    layout: Layout,
    over: Option<usize>,
    pressed: Option<usize>,
    clicked: Option<(Instant, POINT)>,
    work: Option<Receiver<Answer>>,
    note: &'static str,
    /// What else has to be drawn again.
    stale: Cell<Vec<RECT>>,
    pub taken: Option<Taken>,
}

/// Whether a window is only a part of the one it belongs to, such as a title bar that a program draws in a window of
/// its own: inside, and as wide or as high.
fn piece(window: RECT, owner: RECT) -> bool {
    same(shared(window, owner), window)
        && (width(window) == width(owner) || height(window) == height(owner))
}

unsafe extern "system" fn add(window: HWND, list: LPARAM) -> i32 {
    let mut process = 0;
    GetWindowThreadProcessId(window, &mut process);
    let mut name = [0u16; 32];
    GetClassNameW(window, name.as_mut_ptr(), name.len() as i32);
    let style = GetWindowLongW(window, GWL_EXSTYLE) as u32;
    let (mut alpha, mut how) = (255, 0);
    if style & WS_EX_LAYERED != 0 {
        GetLayeredWindowAttributes(window, null_mut(), &mut alpha, &mut how);
    }
    if IsWindowVisible(window) != 0
        && IsIconic(window) == 0
        && process != GetCurrentProcessId()
        // Clicks go through it, as through the borders of windows that are kept in front.
        && style & WS_EX_TRANSPARENT == 0
        && (how & LWA_ALPHA == 0 || alpha > 0)
        // The desktop, which covers all screens.
        && !matches!(system::text(&name).as_str(), "Progman" | "WorkerW")
        && !cloaked(window)
    {
        let place = frame::edges(window);
        let owner = GetWindow(window, GW_OWNER);
        if owner.is_null() || !piece(place, frame::edges(owner)) {
            (*(list as *mut Vec<RECT>)).push(place);
        }
    }
    1
}

/// The windows that can be seen now, from the front to the back.
pub fn windows() -> Vec<RECT> {
    let mut windows: Vec<RECT> = Vec::new();
    unsafe { EnumWindows(Some(add), &raw mut windows as LPARAM) };
    windows
}

fn control() -> bool {
    unsafe { GetKeyState(VK_CONTROL as i32) < 0 }
}

fn far(one: POINT, other: POINT, most: i32) -> bool {
    (one.x - other.x).abs() > most || (one.y - other.y).abs() > most
}

/// The nearest place in an area.
fn inside(part: RECT, at: POINT) -> POINT {
    POINT {
        x: at.x.clamp(part.left, part.right - 1),
        y: at.y.clamp(part.top, part.bottom - 1),
    }
}

/// The part after the cursor has gone by `x` and `y` with this side, corner or all of it.
fn moved(part: RECT, (across, down): Grip, x: i32, y: i32, room: RECT) -> RECT {
    if (across, down) == (0, 0) {
        let x = x.clamp(room.left - part.left, room.right - part.right);
        let y = y.clamp(room.top - part.top, room.bottom - part.bottom);
        return area(part.left + x, part.top + y, width(part), height(part));
    }
    // Pulled over the opposite side, it goes on from there.
    let side = |first: i32, last: i32, which: i32, by: i32| match which {
        -1 => (first + by, last),
        1 => (first, last + by),
        _ => (first, last),
    };
    let (left, right) = side(part.left, part.right - 1, across, x);
    let (top, bottom) = side(part.top, part.bottom - 1, down, y);
    let one = inside(room, POINT { x: left, y: top });
    let other = inside(
        room,
        POINT {
            x: right,
            y: bottom,
        },
    );
    between(one, other)
}

/// Where the squares are that show what can be pulled.
fn corners(part: RECT) -> Vec<(Grip, POINT)> {
    let place = |which: i32, first: i32, last: i32| match which {
        -1 => first,
        0 => (first + last) / 2,
        _ => last,
    };
    let sides = (0..9).map(|index| (index % 3 - 1, index / 3 - 1));
    sides
        .filter(|&grip| grip != (0, 0))
        .map(|grip| {
            let x = place(grip.0, part.left, part.right - 1);
            let y = place(grip.1, part.top, part.bottom - 1);
            (grip, POINT { x, y })
        })
        .collect()
}

impl Capture {
    fn scale(&self) -> f32 {
        self.layout.screen.map_or(1.0, |screen| screen.scale)
    }

    fn of(&self, length: i32) -> i32 {
        scaled(length, self.scale())
    }

    /// Everything that is drawn for the part, but not what stands beside it.
    fn around(&self) -> RECT {
        grown(self.part, self.of(6) + 2)
    }

    fn redraw(&self, part: RECT) {
        let mut stale = self.stale.take();
        stale.push(part);
        self.stale.set(stale);
    }

    /// The window at a place, or the screen when there is none.
    fn window(&self, at: POINT, shot: &Shot) -> RECT {
        let screen = shot.screen(at).area;
        let window = self.windows.iter().find(|&&window| within(window, at));
        window.copied().unwrap_or(screen)
    }

    fn arrange(&mut self, shot: &Shot) {
        let part = self.part;
        let end = POINT {
            x: part.right - 1,
            y: part.bottom - 1,
        };
        let screen = shot.screen(end);
        let of = |length| scaled(length, screen.scale);
        let size = SIZE {
            cx: of(34),
            cy: of(32),
        };
        let (edge, gap) = (of(5), of(11));
        let across = |job: Job| match job {
            Job::Color(_) => of(24),
            Job::Copy => of(68),
            _ => size.cx,
        };
        let buttons: i32 = jobs().map(|(job, ..)| across(*job)).sum();
        let wide = buttons + gap * (JOBS.len() as i32 - 1) + 2 * edge;
        let high = size.cy + 2 * edge;
        let away = of(10);
        let near = of(4);
        let left = (part.right - wide)
            .min(screen.area.right - near - wide)
            .max(screen.area.left + near);
        let below = part.bottom + away;
        let above = part.top - away - high;
        let top = if below + high + near <= screen.area.bottom {
            below
        } else if above >= screen.area.top + near {
            above
        } else {
            // The part is as high as the screen.
            (part.bottom - away - high).min(screen.area.bottom - away - high)
        };
        let bar = area(left, top, wide, high);
        let mut x = left + edge;
        let mut buttons = Vec::new();
        for group in JOBS {
            for (job, ..) in group {
                buttons.push(area(x, top + edge, across(*job), size.cy));
                x += across(*job);
            }
            x += gap;
        }
        let words = label_size(&self.measure(), screen.scale);
        let over = part.top - of(8) - words.cy;
        let start = shot.screen(POINT {
            x: part.left,
            y: part.top,
        });
        let free = |place: RECT| {
            let both = shared(place, grown(bar, of(4)));
            let seen = shared(place, start.area);
            width(seen) == words.cx && height(seen) == words.cy && width(both) * height(both) == 0
        };
        let label = |x: i32, y: i32| area(x, y, words.cx, words.cy);
        let within = label(part.left + of(8), part.top + of(8));
        // A small part would disappear behind it.
        let roomy = width(part) > 2 * words.cx && height(part) > 2 * words.cy;
        let places = [
            label(part.left, over),
            if roomy { within } else { RECT::default() },
            label(part.right + of(8), part.top),
            label(part.left - of(8) - words.cx, part.top),
        ];
        let size = places.into_iter().find(|&place| free(place));
        let size = size.unwrap_or(within);
        self.layout = Layout {
            screen: Some(screen),
            bar,
            buttons,
            size,
        };
    }

    fn measure(&self) -> String {
        format!("{} × {}", width(self.part), height(self.part))
    }

    /// What is said about the button under the cursor.
    fn tip(&self) -> Option<(RECT, &'static str)> {
        let screen = self.layout.screen?;
        let over = self.over?;
        let words = jobs().nth(over)?.2;
        let button = self.layout.buttons[over];
        let size = label_size(words, screen.scale);
        let left = (button.left + button.right - size.cx) / 2;
        let left = left.min(screen.area.right - size.cx).max(screen.area.left);
        let away = self.of(8);
        let below = self.layout.bar.bottom + away;
        let top = if below + size.cy <= screen.area.bottom {
            below
        } else {
            self.layout.bar.top - away - size.cy
        };
        Some((area(left, top, size.cx, size.cy), words))
    }

    /// What stands beside the part, and how it looks.
    fn beside(&self) -> (Vec<RECT>, Look) {
        let mut places = Vec::new();
        let (tip, message) = (self.tip(), self.message());
        if self.chosen {
            places.extend([grown(self.layout.bar, self.of(14)), self.layout.size]);
            places.extend(tip.map(|(place, _)| place));
            places.extend(message.map(|(place, _)| place));
        }
        let numbers: Vec<_> = places
            .iter()
            .flat_map(|place| [place.left, place.top, place.right, place.bottom])
            .collect();
        let words = message.map(|(_, words)| words);
        (places, (numbers, words, self.over, self.kind, self.color))
    }

    /// Has it drawn again when it is no longer as it was.
    fn compare(&self, (places, look): (Vec<RECT>, Look)) {
        let (now, new) = self.beside();
        if look != new {
            places
                .into_iter()
                .chain(now)
                .for_each(|place| self.redraw(place));
        }
    }

    fn message(&self) -> Option<(RECT, &'static str)> {
        let words = if self.work.is_some() {
            "正在识别…"
        } else {
            self.note
        };
        let screen = self.layout.screen.filter(|_| !words.is_empty())?;
        let size = label_size(words, screen.scale);
        let taken = grown(self.layout.bar, self.of(4));
        Some((label_place(self.part, size, screen, taken), words))
    }

    fn choose(&mut self, at: POINT, input: Input, shot: &Shot) {
        let most = scaled(4, shot.screen(at).scale);
        let box_of = |from: POINT| far(from, at, most).then(|| between(from, at));
        let mut chosen = false;
        match input {
            Input::Press => self.from = Some(at),
            Input::Release => chosen = self.from.is_some(),
            Input::Enter => chosen = true,
            Input::Wheel(closer) => self.lens.zoom(closer),
            _ => {}
        }
        let mut part = self
            .from
            .and_then(box_of)
            .unwrap_or_else(|| self.window(at, shot));
        if matches!(input, Input::Key(VK_A)) && control() {
            part = shot.screen(at).area;
            chosen = true;
        }
        if !same(part, self.part) || chosen {
            self.redraw(self.around());
            self.part = part;
            self.redraw(self.around());
        }
        if chosen {
            self.chosen = true;
            self.from = None;
            // The next click may be the second one of a double click.
            self.clicked = Some((Instant::now(), at));
        }
    }

    /// Lets the user choose again.
    fn restart(&mut self) {
        self.redraw(self.around());
        self.chosen = false;
        self.from = None;
        self.grip = None;
        self.kind = None;
        self.marks.clear();
        self.drawing = false;
        self.over = None;
        self.pressed = None;
    }

    fn grip_at(&self, at: POINT) -> Option<Grip> {
        let part = self.part;
        let near = |room: i32| self.of(8).min(room / 4).max(2);
        let side = |at: i32, first: i32, last: i32| {
            let near = near(last - first);
            if (at - first).abs() <= near {
                -1
            } else if (at - last).abs() <= near {
                1
            } else {
                0
            }
        };
        let grip = (
            side(at.x, part.left, part.right - 1),
            side(at.y, part.top, part.bottom - 1),
        );
        let reach = grown(part, self.of(8));
        (within(part, at) || (grip != (0, 0) && within(reach, at))).then_some(grip)
    }

    fn change(&mut self, at: POINT, input: Input, shot: &Shot, window: HWND) -> Next {
        let free = self.grip.is_none() && !self.drawing;
        let button = |place: &RECT| within(*place, at);
        self.over = self.layout.buttons.iter().position(button).filter(|_| free);
        match input {
            Input::Press if within(self.layout.bar, at) => self.pressed = self.over,
            Input::Release if self.pressed.is_some() => {
                let pressed = self.pressed.take();
                let button = pressed.filter(|_| pressed == self.over);
                if let Some((job, ..)) = button.and_then(|index| jobs().nth(index)) {
                    return self.act(*job, shot, window);
                }
            }
            Input::Press if self.typing.is_some() => self.typed(window),
            Input::Press => match (self.kind, self.grip_at(at)) {
                (Some(kind), _) if within(self.part, at) => self.mark(kind, at, window),
                (Some(_), _) => {}
                (None, Some(grip)) => self.grip = Some((grip, at, self.part)),
                // Beside it a new box begins, as long as nothing would be lost.
                (None, None) if self.marks.is_empty() => {
                    self.restart();
                }
                (None, None) => {}
            },
            Input::Release => {
                self.follow(at, shot);
                return self.release(at, shot, window);
            }
            Input::Enter => return self.act(Job::Copy, shot, window),
            Input::Key(key) if control() => match key {
                VK_Z => return self.act(Job::Undo, shot, window),
                VK_S => return self.act(Job::Save, shot, window),
                VK_C => return self.act(Job::Copy, shot, window),
                _ => {}
            },
            Input::Wake if self.typing.is_some() => self.fit(),
            Input::Wake => return self.answer(shot, window),
            _ => self.follow(at, shot),
        }
        Next::Stay
    }

    /// Moves the part, or draws on, up to the cursor.
    fn follow(&mut self, at: POINT, shot: &Shot) {
        if let Some((grip, from, before)) = self.grip {
            let room = shot.image.whole();
            let part = moved(before, grip, at.x - from.x, at.y - from.y, room);
            if !same(part, self.part) {
                self.redraw(self.around());
                self.part = part;
                self.redraw(self.around());
            }
        }
        if self.drawing {
            let at = inside(self.part, at);
            if let Some(mark) = self.marks.last_mut() {
                mark.to(at);
            }
        }
    }

    fn release(&mut self, at: POINT, shot: &Shot, window: HWND) -> Next {
        if self.drawing {
            self.drawing = false;
            if self.marks.last().is_some_and(Mark::empty) {
                self.marks.pop();
            }
            self.redraw(self.around());
        }
        let Some((_, from, _)) = self.grip.take() else {
            return Next::Stay;
        };
        let most = self.of(4);
        if far(from, at, most) {
            self.clicked = None;
            return Next::Stay;
        }
        let twice = Duration::from_millis(unsafe { GetDoubleClickTime() }.into());
        let before = self.clicked.replace((Instant::now(), at));
        if before.is_some_and(|(when, place)| when.elapsed() < twice && !far(place, at, most)) {
            return self.act(Job::Copy, shot, window);
        }
        Next::Stay
    }

    fn mark(&mut self, kind: Kind, at: POINT, window: HWND) {
        let mark = Mark::new(kind, COLORS[self.color], self.scale(), at);
        if kind == Kind::Words {
            return self.write(mark, at, window);
        }
        self.marks.push(mark);
        self.drawing = true;
    }

    /// Opens a field for words. The line it begins with has its middle where the click was.
    fn write(&mut self, mut mark: Mark, at: POINT, window: HWND) {
        let part = self.part;
        let line = measure("国", letters(mark.scale), None).cy;
        let from = POINT {
            x: at.x.min(part.right - self.of(80)).max(part.left),
            y: (at.y - line / 2).min(part.bottom - line).max(part.top),
        };
        let to = POINT {
            x: part.right.max(from.x + self.of(80)),
            y: part.bottom.max(from.y + line),
        };
        mark.points = vec![from, to];
        let field = unsafe {
            overlay::INK.set(mark.color);
            let style = WS_CHILD | (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32;
            let field = CreateWindowExW(
                0,
                w!("EDIT"),
                w!(""),
                style,
                from.x,
                from.y,
                self.of(80),
                line,
                window,
                null_mut(),
                GetModuleHandleW(std::ptr::null()),
                std::ptr::null(),
            );
            SendMessageW(field, WM_SETFONT, handle(letters(mark.scale)) as WPARAM, 0);
            // No margins, so that the words are where they will be drawn.
            SendMessageW(field, EM_SETMARGINS, 3, 0);
            field
        };
        self.typing = Some(Typing { field, mark });
        self.fit();
        unsafe {
            ShowWindow(field, SW_SHOWNA);
            SetFocus(field);
        }
        // Esc belongs to the field now: an input method needs it as well.
        overlay::escape(window, false);
    }

    fn words(field: HWND) -> String {
        let mut words = vec![0u16; 4000];
        unsafe { GetWindowTextW(field, words.as_mut_ptr(), words.len() as i32) };
        system::text(&words)
    }

    /// Makes the field as large as its words need.
    fn fit(&self) {
        let Some(Typing { field, mark }) = &self.typing else {
            return;
        };
        let (from, to) = (mark.points[0], mark.points[1]);
        // One line more, or the field would push the first one up while a new one begins.
        let words = Self::words(*field) + "\n国";
        let room = to.x - from.x;
        let size = measure(&words, letters(mark.scale), Some(room));
        let wide = (size.cx + self.of(12)).clamp(self.of(80).min(room), room);
        unsafe {
            let how = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
            SetWindowPos(*field, null_mut(), 0, 0, wide, size.cy, how);
        }
        self.redraw(grown(between(from, to), 3));
    }

    /// Takes the field away and gives back what was typed.
    fn close(&mut self, window: HWND) -> Option<Mark> {
        let Typing { field, mut mark } = self.typing.take()?;
        mark.words = Self::words(field);
        unsafe {
            DestroyWindow(field);
            SetFocus(window);
        }
        overlay::escape(window, true);
        self.redraw(grown(between(mark.points[0], mark.points[1]), 3));
        Some(mark)
    }

    /// The words that were typed become a mark.
    fn typed(&mut self, window: HWND) {
        let mark = self.close(window);
        self.marks.extend(mark.filter(|mark| !mark.empty()));
    }

    fn act(&mut self, job: Job, shot: &Shot, window: HWND) -> Next {
        match job {
            Job::Color(color) => {
                self.color = color;
                if let Some(Typing { field, mark }) = &mut self.typing {
                    mark.color = COLORS[color];
                    overlay::INK.set(mark.color);
                    unsafe { InvalidateRect(*field, std::ptr::null(), 1) };
                }
                return Next::Stay;
            }
            Job::Undo if self.typing.is_some() => {
                self.close(window);
                return Next::Stay;
            }
            Job::Leave => return Next::Leave,
            _ => self.typed(window),
        }
        match job {
            Job::Draw(kind) => {
                // A second click on it lets the part be moved again.
                self.kind = (self.kind != Some(kind)).then_some(kind);
                self.redraw(self.around());
            }
            Job::Undo => {
                self.marks.pop();
                self.redraw(self.around());
            }
            Job::Read => {
                self.work = Some(text::begin(&shot.image, self.part, window));
            }
            Job::Save => return self.save(shot, window),
            _ => {
                let copied = self
                    .finished(shot)
                    .is_some_and(|picture| picture::copy(window, &picture));
                if copied {
                    return self.done(What::Copied(self.measure()), shot);
                }
                self.note = NOT_COPIED;
            }
        }
        Next::Stay
    }

    fn done(&mut self, what: What, shot: &Shot) -> Next {
        let at = shot.outside(POINT {
            x: self.part.left,
            y: self.part.bottom,
        });
        self.taken = Some(Taken { what, at });
        Next::Done
    }

    fn save(&mut self, shot: &Shot, window: HWND) -> Next {
        let Some(picture) = self.finished(shot) else {
            return Next::Stay;
        };
        // The question has an Esc of its own.
        overlay::escape(window, false);
        let path = picture::ask(window);
        overlay::escape(window, true);
        let Some(path) = path else {
            return Next::Stay;
        };
        if picture::write(&picture, &path).is_ok() {
            return self.done(What::Saved(path), shot);
        }
        self.note = "没有保存成功，换个文件夹再试试";
        Next::Stay
    }

    fn answer(&mut self, shot: &Shot, window: HWND) -> Next {
        // Something else may have woken it.
        let answer = match self.work.as_ref().map(Receiver::try_recv) {
            None | Some(Err(TryRecvError::Empty)) => return Next::Stay,
            answer => answer,
        };
        self.work = None;
        match answer {
            Some(Ok(Ok(words))) => {
                let at = shot.outside(POINT {
                    x: self.part.left,
                    y: self.part.bottom,
                });
                return self.done(What::Read(Found::new(window, words, at)), shot);
            }
            Some(Ok(Err(problem))) => self.note = problem,
            _ => self.note = text::NOTHING,
        }
        Next::Stay
    }

    /// The part with everything that was drawn on it.
    fn finished(&self, shot: &Shot) -> Option<Canvas> {
        let mut canvas = Canvas::new(shot.image.width, shot.image.height)?;
        canvas.clip(self.part);
        canvas.copy(&shot.image, self.part);
        for mark in &self.marks {
            mark.draw(&mut canvas, &shot.image);
        }
        canvas.cut(self.part)
    }

    fn draw_bar(&self, canvas: &mut Canvas) {
        let of = |length| self.of(length);
        let Layout { bar, buttons, .. } = &self.layout;
        canvas.panel(*bar, self.scale());
        let mut index = 0;
        for group in JOBS {
            if index > 0 {
                let x = (buttons[index - 1].right + buttons[index].left) / 2;
                canvas.fill(area(x, bar.top + of(11), 1, height(*bar) - of(22)), BORDER);
            }
            for &(job, icon, _) in group {
                let button = buttons[index];
                let inner = grown(button, -of(1));
                let chosen = matches!(job, Job::Draw(kind) if self.kind == Some(kind));
                let over = self.over == Some(index);
                index += 1;
                let mut ink = if job == Job::Leave { MUTED } else { TEXT };
                if chosen || job == Job::Copy {
                    canvas.round(inner, of(6), if over { DARK } else { ACCENT });
                    ink = 0xFFFFFF;
                } else if over && !matches!(job, Job::Color(_)) {
                    canvas.round(inner, of(6), SOFT);
                    ink = ACCENT;
                }
                self.draw_icon(canvas, button, job, icon, ink);
            }
        }
    }

    fn draw_icon(&self, canvas: &mut Canvas, button: RECT, job: Job, icon: &str, ink: Color) {
        let of = |length| self.of(length);
        let middle = POINT {
            x: (button.left + button.right) / 2,
            y: (button.top + button.bottom) / 2,
        };
        let square = |half: i32| area(middle.x - half, middle.y - half, 2 * half, 2 * half);
        let line = 1.5 * self.scale();
        match job {
            Job::Draw(Kind::Box) => {
                let frame = square(of(8));
                canvas.ring(grown(frame, -of(1)), of(1), line, ink);
            }
            Job::Draw(Kind::Arrow) => {
                let away = of(7);
                let from = POINT {
                    x: middle.x - away,
                    y: middle.y + away,
                };
                let to = POINT {
                    x: middle.x + away,
                    y: middle.y - away,
                };
                canvas.arrow(from, to, line, ink);
            }
            Job::Draw(Kind::Squares) => {
                let size = of(5);
                for place in (0..9).step_by(2) {
                    let left = middle.x - size * 3 / 2 + place % 3 * size;
                    let top = middle.y - size * 3 / 2 + place / 3 * size;
                    canvas.fill(area(left, top, size, size), ink);
                }
            }
            Job::Color(color) => {
                let dot = square(of(7));
                canvas.round(dot, of(7), COLORS[color]);
                if color == self.color {
                    let ring = grown(dot, of(3));
                    canvas.ring(ring, height(ring) / 2, line, COLORS[color]);
                }
            }
            Job::Copy => {
                let half = area(button.left + of(8), button.top, of(18), height(button));
                canvas.text(half, icon, Font(Face::Icon, of(13)), ink, CENTER);
                let rest = RECT {
                    left: half.right + of(4),
                    ..button
                };
                canvas.text(rest, "复制", Font(Face::Strong, of(13)), ink, LEFT);
            }
            _ => canvas.text(button, icon, Font(Face::Icon, of(15)), ink, CENTER),
        }
    }
}

impl Tool for Capture {
    fn begin(&mut self, shot: &Shot) {
        let whole = shot.image.whole();
        self.dark = shot.image.cut(whole).map(|mut dark| {
            dark.tint(whole, 0, 0.45);
            dark
        });
        if self.windows.is_empty() {
            self.windows = windows();
        }
        self.windows = take(&mut self.windows)
            .into_iter()
            .map(|window| {
                let x = window.left - shot.origin.x;
                let y = window.top - shot.origin.y;
                shared(area(x, y, width(window), height(window)), whole)
            })
            .filter(|&window| width(window) > 8 && height(window) > 8)
            .collect();
    }

    fn input(&mut self, at: POINT, input: Input, shot: &Shot, window: HWND) -> Next {
        self.at = at;
        if self.work.is_some() && !matches!(input, Input::Wake) {
            return Next::Stay;
        }
        if !matches!(input, Input::Move | Input::Release | Input::Wake) {
            self.note = "";
        }
        let before = self.beside();
        let next = if self.chosen {
            self.change(at, input, shot, window)
        } else {
            Next::Stay
        };
        // A press beside the part has just begun a new box.
        if !self.chosen {
            self.choose(at, input, shot);
        }
        self.arrange(shot);
        self.compare(before);
        next
    }

    fn back(&mut self, escape: bool, shot: &Shot, window: HWND) -> Next {
        let before = self.beside();
        if self.close(window).is_some() {
            return Next::Stay;
        }
        if escape || !self.chosen || self.work.is_some() {
            return Next::Leave;
        }
        if self.kind.take().is_some() {
            self.redraw(self.around());
        } else {
            self.restart();
            self.note = "";
            self.choose(self.at, Input::Move, shot);
            self.arrange(shot);
        }
        self.compare(before);
        Next::Stay
    }

    fn areas(&self, shot: &Shot) -> Vec<RECT> {
        let mut areas = self.stale.take();
        if !self.chosen {
            areas.push(self.lens.area(self.at, shot));
            areas.push(HINT.area(self.at, shot));
            return areas;
        }
        if let Some(mark) = self.marks.last().filter(|_| self.drawing) {
            areas.push(shared(mark.area(), self.part));
        }
        areas
    }

    fn draw(&self, canvas: &mut Canvas, shot: &Shot) {
        let clip = canvas.clipped();
        canvas.copy(self.dark.as_ref().unwrap_or(&shot.image), clip);
        let seen = shared(self.part, clip);
        if width(seen) > 0 && height(seen) > 0 {
            canvas.copy(&shot.image, seen);
            canvas.clip(seen);
            for mark in &self.marks {
                mark.draw(canvas, &shot.image);
            }
            canvas.clip(clip);
        }
        // At the edge of the screens the border is on the part itself, or it could not be seen.
        let border = shared(grown(self.part, 2), shot.image.whole());
        canvas.outline(border, ACCENT, 2);
        if !self.chosen {
            if self.from.is_none() {
                HINT.draw(canvas, shot, self.at);
            }
            self.lens
                .draw(canvas, shot, self.at, Line::Words(&self.measure()));
            return;
        }
        if self.kind.is_none() {
            for (_, at) in corners(self.part) {
                let half = self.of(4);
                let square = area(at.x - half, at.y - half, 2 * half + 1, 2 * half + 1);
                canvas.round(square, self.of(1), ACCENT);
                canvas.round(grown(square, -self.of(1)), self.of(1), 0xFFFFFF);
            }
        }
        if let Some(Typing { field, mark }) = &self.typing {
            let mut place = RECT::default();
            unsafe { GetClientRect(*field, &mut place) };
            let from = mark.points[0];
            let place = area(from.x, from.y, width(place), height(place));
            canvas.outline(grown(place, 2), mark.color, 1);
            canvas.outline(grown(place, 1), 0xFFFFFF, 1);
        }
        let scale = self.scale();
        label(canvas, self.layout.size, &self.measure(), scale);
        self.draw_bar(canvas);
        for (place, words) in self.message().into_iter().chain(self.tip()) {
            label(canvas, place, words, scale);
        }
    }

    fn shape(&self) -> PCWSTR {
        if !self.chosen {
            return IDC_CROSS;
        }
        if self.work.is_some() {
            return IDC_WAIT;
        }
        if self.over.is_some() {
            return IDC_HAND;
        }
        if within(self.layout.bar, self.at) && self.grip.is_none() && !self.drawing {
            return IDC_ARROW;
        }
        match self.kind {
            Some(Kind::Words) if within(self.part, self.at) => return IDC_IBEAM,
            Some(_) => return IDC_CROSS,
            None => {}
        }
        let grip = self.grip.map(|(grip, ..)| grip);
        match grip.or_else(|| self.grip_at(self.at)) {
            Some((0, 0)) => IDC_SIZEALL,
            Some((_, 0)) => IDC_SIZEWE,
            Some((0, _)) => IDC_SIZENS,
            Some((across, down)) if across == down => IDC_SIZENWSE,
            Some(_) => IDC_SIZENESW,
            None => IDC_CROSS,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shot::example;

    fn at(x: i32, y: i32) -> POINT {
        POINT { x, y }
    }

    fn place(part: RECT) -> [i32; 4] {
        [part.left, part.top, width(part), height(part)]
    }

    /// Two screens side by side, the second at 125 %, with a window on each and one that is behind the first.
    fn screens() -> Shot {
        let mut shot = example(&[
            (area(0, 0, 1200, 700), 1.0),
            (area(1200, 0, 1000, 800), 1.25),
        ]);
        shot.image.fill(shot.image.whole(), 0x3B6EA5);
        for (window, color) in windows()
            .into_iter()
            .zip([0xFFFFFF, 0xEEF2F7, 0xFFFFFF])
            .rev()
        {
            shot.image.fill(window, color);
        }
        let font = Font(Face::Plain, 18);
        let line = area(140, 130, 500, 40);
        shot.image
            .text(line, "客户电话 13800000000", font, TEXT, LEFT);
        shot
    }

    fn windows() -> Vec<RECT> {
        vec![
            area(100, 100, 600, 400),
            area(300, 200, 700, 450),
            area(1300, 100, 500, 400),
        ]
    }

    struct Hand {
        capture: Capture,
        shot: Shot,
        canvas: Canvas,
    }

    impl Hand {
        fn new() -> Self {
            let shot = screens();
            let mut capture = Capture {
                windows: windows(),
                ..Default::default()
            };
            capture.begin(&shot);
            let canvas = Canvas::new(shot.image.width, shot.image.height).unwrap();
            let mut hand = Self {
                capture,
                shot,
                canvas,
            };
            hand.step(50, 50, Input::Move);
            hand.canvas.clip(hand.shot.image.whole());
            hand.capture.draw(&mut hand.canvas, &hand.shot);
            hand
        }

        /// Draws again only what the tool says has changed, as the overlay does.
        fn step(&mut self, x: i32, y: i32, input: Input) -> Next {
            let mut areas = self.capture.areas(&self.shot);
            let next = self.capture.input(at(x, y), input, &self.shot, null_mut());
            areas.extend(self.capture.areas(&self.shot));
            for part in areas {
                self.canvas.clip(shared(part, self.shot.image.whole()));
                self.capture.draw(&mut self.canvas, &self.shot);
            }
            next
        }

        fn drag(&mut self, from: POINT, to: POINT) -> Next {
            self.step(from.x, from.y, Input::Move);
            self.step(from.x, from.y, Input::Press);
            self.step((from.x + to.x) / 2, (from.y + to.y) / 2, Input::Move);
            self.step(to.x, to.y, Input::Move);
            self.step(to.x, to.y, Input::Release)
        }

        fn click(&mut self, job: Job) -> Next {
            let index = jobs().position(|(other, ..)| *other == job).unwrap();
            let button = self.capture.layout.buttons[index];
            let (x, y) = (button.left + 5, button.top + 5);
            self.step(x, y, Input::Move);
            self.step(x, y, Input::Press);
            self.step(x, y, Input::Release)
        }

        /// What is on the screen has to be the same as if all of it had been drawn again.
        fn look(&mut self, name: &str) {
            save(&self.canvas, name);
            let mut whole = Canvas::new(self.canvas.width, self.canvas.height).unwrap();
            self.capture.draw(&mut whole, &self.shot);
            let points = whole.points().iter().zip(self.canvas.points());
            let wrong = points.into_iter().position(|(one, other)| one != other);
            let wrong = wrong.map(|index| (index as i32 % whole.width, index as i32 / whole.width));
            assert_eq!(wrong, None, "{name}");
        }
    }

    #[test]
    fn a_click_takes_the_window_under_the_cursor() {
        let mut hand = Hand::new();
        assert_eq!(place(hand.capture.part), [0, 0, 1200, 700]);
        hand.step(500, 300, Input::Move);
        assert_eq!(place(hand.capture.part), [100, 100, 600, 400]);
        hand.look("capture-window");
        hand.step(900, 600, Input::Move);
        assert_eq!(place(hand.capture.part), [300, 200, 700, 450]);
        hand.step(900, 600, Input::Press);
        hand.step(902, 601, Input::Move);
        assert!(!hand.capture.chosen);
        assert_eq!(hand.step(902, 601, Input::Release), Next::Stay);
        assert!(hand.capture.chosen);
        assert_eq!(place(hand.capture.part), [300, 200, 700, 450]);
        hand.look("capture-chosen");
        // The second click of a double click, however slow this test is.
        hand.capture.clicked = Some((Instant::now(), at(902, 601)));
        hand.step(902, 601, Input::Press);
        assert_eq!(hand.step(902, 601, Input::Release), Next::Done);
        assert_eq!(system::COPIED.take(), "700 × 450");
    }

    #[test]
    fn a_title_bar_belongs_to_its_window() {
        let window = area(555, 105, 1320, 808);
        assert!(piece(area(555, 105, 1320, 28), window));
        // A question in front of it, a shadow around it, and a window that reaches out of it stand for themselves.
        for other in [
            area(900, 300, 400, 200),
            area(537, 87, 1356, 844),
            area(555, 800, 1320, 200),
        ] {
            assert!(!piece(other, window));
        }
    }

    #[test]
    fn a_box_is_drawn_moved_and_pulled() {
        let mut hand = Hand::new();
        hand.drag(at(700, 400), at(301, 151));
        assert_eq!(place(hand.capture.part), [301, 151, 400, 250]);
        hand.drag(at(500, 300), at(520, 290));
        assert_eq!(place(hand.capture.part), [321, 141, 400, 250]);
        // By a corner, over the opposite side, and by one side only.
        hand.drag(at(321, 141), at(300, 100));
        assert_eq!(place(hand.capture.part), [300, 100, 421, 291]);
        hand.drag(at(720, 250), at(200, 400));
        assert_eq!(place(hand.capture.part), [200, 100, 101, 291]);
        hand.look("capture-pulled");
        // Not out of the picture.
        hand.drag(at(250, 200), at(-500, -500));
        assert_eq!(place(hand.capture.part), [0, 0, 101, 291]);
        hand.look("capture-corner");
        // Beside it a new one begins.
        hand.drag(at(1300, 300), at(1500, 350));
        assert_eq!(place(hand.capture.part), [1300, 300, 201, 51]);
        hand.look("capture-second-screen");
    }

    #[test]
    fn marks_are_in_the_picture_and_can_be_taken_back() {
        let mut hand = Hand::new();
        hand.drag(at(120, 110), at(680, 420));
        hand.click(Job::Draw(Kind::Squares));
        hand.drag(at(216, 135), at(330, 165));
        hand.click(Job::Draw(Kind::Box));
        hand.click(Job::Color(1));
        hand.drag(at(200, 220), at(400, 320));
        hand.click(Job::Draw(Kind::Arrow));
        // Only as far as the part goes.
        hand.drag(at(420, 250), at(900, 250));
        hand.click(Job::Draw(Kind::Pen));
        hand.drag(at(150, 350), at(180, 390));
        assert_eq!(hand.capture.marks.len(), 4);
        hand.step(500, 380, Input::Press);
        hand.step(500, 380, Input::Release);
        assert_eq!(hand.capture.marks.len(), 4);
        hand.look("capture-marks");
        let picture = hand.capture.finished(&hand.shot).unwrap();
        save(&picture, "capture-finished");
        assert_eq!((picture.width, picture.height), (561, 311));
        assert_eq!(picture.color(at(200 - 120 + 1, 270 - 110)), COLORS[1]);
        // The number cannot be read any more, and nothing of the frame or the buttons is in it.
        let number = area(216 - 120, 135 - 110, 114, 30);
        for y in number.top..number.bottom {
            for x in number.left..number.right {
                assert!(picture.color(at(x, y)) & 0xFF > 0x60, "{x}, {y}");
            }
        }
        assert_eq!(picture.color(at(0, 0)), 0xFFFFFF);
        for left in (0..4).rev() {
            hand.click(Job::Undo);
            assert_eq!(hand.capture.marks.len(), left);
        }
        hand.look("capture-undone");
        // A second click on the button lets the part be moved again.
        hand.click(Job::Draw(Kind::Pen));
        assert_eq!(hand.capture.kind, None);
        assert_eq!(hand.click(Job::Copy), Next::Done);
        assert_eq!(system::COPIED.take(), "561 × 311");
        assert!(matches!(
            hand.capture.taken,
            Some(Taken {
                what: What::Copied(_),
                ..
            })
        ));
    }

    #[test]
    fn the_right_button_goes_back_step_by_step() {
        let mut hand = Hand::new();
        hand.drag(at(120, 110), at(680, 420));
        hand.click(Job::Draw(Kind::Box));
        let mut back = |escape| hand.capture.back(escape, &hand.shot, null_mut());
        assert_eq!(back(false), Next::Stay);
        assert_eq!(back(false), Next::Stay);
        assert_eq!(back(false), Next::Leave);
        assert_eq!(back(true), Next::Leave);
        assert!(!hand.capture.chosen && hand.capture.kind.is_none());
    }

    #[test]
    fn the_buttons_stay_on_the_screen_and_say_what_they_do() {
        let mut hand = Hand::new();
        for (from, to, name) in [
            (at(5, 5), at(40, 30), "small"),
            (at(1195, 640), at(700, 695), "low"),
            (at(0, 0), at(1199, 699), "whole"),
            (at(1210, 10), at(2190, 790), "large"),
            (at(1900, 200), at(2199, 500), "right"),
        ] {
            hand.capture.restart();
            hand.drag(from, to);
            let layout = &hand.capture.layout;
            let screen = layout.screen.unwrap().area;
            for part in [layout.bar, layout.size] {
                assert_eq!(place(shared(part, screen)), place(part), "{name}");
            }
            let over = shared(layout.bar, layout.size);
            assert_eq!(width(over) * height(over), 0, "{name}");
            for index in [0, 4, 10, 13] {
                let button = hand.capture.layout.buttons[index];
                hand.step(button.left + 3, button.top + 3, Input::Move);
                let (tip, _) = hand.capture.tip().unwrap();
                assert_eq!(place(shared(tip, screen)), place(tip), "{name} {index}");
                assert_eq!(hand.capture.shape(), IDC_HAND);
            }
            hand.look(&format!("capture-{name}"));
        }
    }
}
