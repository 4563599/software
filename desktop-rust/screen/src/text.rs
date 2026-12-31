//! 提取文字: the text in a part of the screen, around which a box is drawn.

use std::{
    sync::mpsc::{channel, Receiver},
    thread,
};
use windows_sys::Win32::{Foundation::*, UI::WindowsAndMessaging::PostMessageW};

use crate::{
    canvas::*,
    card::{Card, COPIED, NOT_COPIED},
    hint::{label, label_place, label_size, Hint},
    ocr,
    overlay::{Input, Next, Tool, WAKE},
    shot::Shot,
    system, words,
};

const HINT: Hint = Hint("按住拖出一个框，松开就认出里面的文字并复制　Esc 退出");
pub const NOTHING: &str = "没有认出文字，再框一次试试";
const MISSING: &str =
    "Windows 没有装文字识别，在“设置 → 时间和语言 → 语言”里给中文装上“光学字符识别”";

pub type Answer = Result<String, &'static str>;

#[derive(Default)]
pub struct Reader {
    at: POINT,
    from: Option<POINT>,
    part: Option<RECT>,
    /// The answer of the thread that reads.
    work: Option<Receiver<Answer>>,
    problem: &'static str,
    pub found: Option<Found>,
}

pub struct Found {
    text: String,
    /// The box on the screens, by its lower left corner.
    pub at: POINT,
    copied: bool,
}

impl Found {
    /// Copies the text at once.
    pub fn new(owner: HWND, text: String, at: POINT) -> Self {
        Self {
            copied: system::copy(owner, &text),
            text,
            at,
        }
    }

    pub fn card(self) -> Card {
        let count = self.text.chars().filter(|letter| !letter.is_whitespace());
        Card {
            title: if self.copied {
                format!("{COPIED} {} 个字", count.count())
            } else {
                NOT_COPIED.into()
            },
            body: self.text,
            again: "再取一段",
            problem: !self.copied,
            ..Default::default()
        }
    }
}

/// Reads a part of a picture on a thread of its own, which wakes the window when the answer is there.
pub fn begin(image: &Canvas, part: RECT, window: HWND) -> Receiver<Answer> {
    let (picture, wide, high) = prepare(image, part);
    let (send, receive) = channel();
    // A window's handle may go to other threads; only Rust does not know.
    let window = window as usize;
    thread::spawn(move || {
        let _ = send.send(read(&picture, wide, high));
        unsafe { PostMessageW(window as HWND, WAKE, 0, 0) };
    });
    receive
}

impl Reader {
    fn message(&self) -> &str {
        if self.work.is_some() {
            "正在识别…"
        } else {
            self.problem
        }
    }

    fn label(&self, shot: &Shot) -> Option<(RECT, f32)> {
        let part = self.part.filter(|_| !self.message().is_empty())?;
        let screen = shot.screen(POINT {
            x: part.left,
            y: part.bottom - 1,
        });
        let size = label_size(self.message(), screen.scale);
        let place = label_place(part, size, screen, RECT::default());
        Some((place, screen.scale))
    }
}

impl Tool for Reader {
    fn input(&mut self, at: POINT, input: Input, shot: &Shot, window: HWND) -> Next {
        self.at = at;
        if self.work.is_some() && !matches!(input, Input::Wake) {
            return Next::Stay;
        }
        match input {
            Input::Press => self.from = Some(at),
            Input::Enter if self.from.is_none() => self.from = Some(at),
            Input::Release | Input::Enter => {
                if let Some(from) = self.from.take() {
                    let part = between(from, at);
                    self.part = Some(part).filter(|&part| width(part) > 4 && height(part) > 4);
                    self.work = self.part.map(|part| begin(&shot.image, part, window));
                }
            }
            Input::Wake => {
                let answer = self.work.take().and_then(|work| work.recv().ok());
                match answer {
                    Some(Ok(text)) => {
                        let part = self.part.unwrap_or_default();
                        let at = shot.outside(POINT {
                            x: part.left,
                            y: part.bottom,
                        });
                        self.found = Some(Found::new(window, text, at));
                        return Next::Done;
                    }
                    Some(Err(problem)) => self.problem = problem,
                    None => self.problem = NOTHING,
                }
            }
            _ => {}
        }
        if let Some(from) = self.from {
            self.problem = "";
            self.part = Some(between(from, at));
        }
        Next::Stay
    }

    fn areas(&self, shot: &Shot) -> Vec<RECT> {
        let mut areas = vec![HINT.area(self.at, shot)];
        areas.extend(self.part.map(|part| grown(part, 2)));
        areas.extend(self.label(shot).map(|(place, _)| place));
        areas
    }

    fn draw(&self, canvas: &mut Canvas, shot: &Shot) {
        let clip = canvas.clipped();
        canvas.copy(&shot.image, clip);
        // Darker all around the box.
        let part = shared(self.part.unwrap_or_default(), clip);
        for around in [
            RECT {
                bottom: part.top,
                ..clip
            },
            RECT {
                top: part.bottom,
                ..clip
            },
            RECT {
                left: clip.left,
                right: part.left,
                ..part
            },
            RECT {
                left: part.right,
                right: clip.right,
                ..part
            },
        ] {
            canvas.tint(around, 0, 0.4);
        }
        if let Some(part) = self.part {
            canvas.outline(grown(part, 2), ACCENT, 2);
        }
        if self.from.is_none() {
            HINT.draw(canvas, shot, self.at);
        }
        if let Some((place, scale)) = self.label(shot) {
            label(canvas, place, self.message(), scale);
        }
    }
}

/// Around the part, or the letters at its edge are not read.
const ROOM: i32 = 24;
/// The recognition takes no larger pictures.
const MOST: i32 = 10_000;

/// The part twice as large, which the recognition reads better: letters of a screen are small.
fn prepare(image: &Canvas, part: RECT) -> (Vec<u32>, i32, i32) {
    let longest = width(part).max(height(part));
    let times = if longest * 2 + 2 * ROOM > MOST { 1 } else { 2 };
    let points = image.points();
    let at = |x: i32, y: i32| {
        let x = x.clamp(part.left, part.right - 1);
        let y = y.clamp(part.top, part.bottom - 1);
        points[(y * image.width + x) as usize]
    };
    let (wide, high) = (
        width(part) * times + 2 * ROOM,
        height(part) * times + 2 * ROOM,
    );
    let mut picture = Vec::with_capacity((wide * high) as usize);
    let place = |at: i32, from: i32| {
        // The middle of a point, on the scale of the points it is made of.
        let place = ((at - ROOM) as f32 + 0.5) / times as f32 - 0.5;
        let whole = place.floor();
        (from + whole as i32, ((place - whole) * 256.0) as u32)
    };
    for y in 0..high {
        let (row, down) = place(y, part.top);
        for x in 0..wide {
            let (column, along) = place(x, part.left);
            let corners = [
                (at(column, row), (256 - along) * (256 - down)),
                (at(column + 1, row), along * (256 - down)),
                (at(column, row + 1), (256 - along) * down),
                (at(column + 1, row + 1), along * down),
            ];
            let part = |shift: u32| {
                let sum: u32 = corners
                    .iter()
                    .map(|(point, share)| (point >> shift & 255) * share)
                    .sum();
                (sum >> 16) << shift
            };
            picture.push(0xFF00_0000 | part(16) | part(8) | part(0));
        }
    }
    (picture, wide, high)
}

fn read(picture: &[u32], wide: i32, high: i32) -> Answer {
    let lines = |language| ocr::lines(picture, wide, high, language);
    let (own, english) = thread::scope(|scope| {
        let english = scope.spawn(|| lines(Some("en")));
        (lines(None), english.join().unwrap_or(Err(0)))
    });
    if own.is_err() && english.is_err() {
        return Err(MISSING);
    }
    let text = words::text(own.unwrap_or_default(), english.unwrap_or_default());
    if text.is_empty() {
        return Err(NOTHING);
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shot::example;

    const LINES_ON_SCREEN: [&str; 12] = [
        "打开 Android Studio，点击“构建”按钮",
        "这是一段普通的中文文字，没有空格。",
        "val color = Color(0xFFFF6B35)",
        "D:\\tools\\codex\\software\\desktop-rust",
        "https://developer.android.com/studio",
        "127.0.0.1 localhost",
        "The quick brown fox jumps over the lazy dog",
        "fun onCreate(savedInstanceState: Bundle?) {",
        "错误：找不到符号 R.string.app_name（第 42 行）",
        "温度 23.5℃，湿度 60%，电压 220V",
        "Caused by: java.lang.NullPointerException",
        "2026-12-25 15:59:07",
    ];

    fn page(face: Face, size: i32, ground: Color, ink: Color) -> Canvas {
        let row = size * 2;
        let mut canvas = Canvas::new(size * 40, row * LINES_ON_SCREEN.len() as i32).unwrap();
        canvas.fill(canvas.whole(), ground);
        for (index, words) in LINES_ON_SCREEN.iter().enumerate() {
            let place = area(6, index as i32 * row, canvas.width - 12, row);
            canvas.text(place, words, Font(face, size), ink, LEFT);
        }
        canvas
    }

    #[test]
    fn the_text_on_a_screen_is_read() {
        if ocr::lines(&[0; 6400], 80, 80, None).is_err()
            || ocr::lines(&[0; 6400], 80, 80, Some("en")).is_err()
        {
            println!("Windows has no text recognition for Chinese and English here.");
            return;
        }
        for (face, ground, ink) in [
            (Face::Plain, 0xFFFFFF, TEXT),
            (Face::Code, 0x1E1F22, 0xBCBEC4),
        ] {
            let canvas = page(face, if face == Face::Code { 13 } else { 16 }, ground, ink);
            let (picture, wide, high) = prepare(&canvas, canvas.whole());
            let text = read(&picture, wide, high).unwrap();
            let right = text
                .lines()
                .filter(|line| LINES_ON_SCREEN.contains(line))
                .count();
            assert!(right >= 8, "{right}\n{text}");
        }
        let empty = Canvas::new(200, 60).unwrap();
        let (picture, wide, high) = prepare(&empty, empty.whole());
        assert_eq!(read(&picture, wide, high), Err(NOTHING));
    }

    #[test]
    fn a_box_is_drawn_and_read_and_the_text_is_copied() {
        let mut shot = example(&[(area(0, 0, 900, 500), 1.0)]);
        shot.image.fill(area(0, 0, 900, 500), 0xFFFFFF);
        let font = Font(Face::Plain, 18);
        shot.image
            .text(area(120, 100, 600, 40), "量尺寸和取颜色", font, TEXT, LEFT);
        let mut reader = Reader::default();
        let mut step =
            |x, y, input| reader.input(POINT { x, y }, input, &shot, std::ptr::null_mut());
        step(100, 90, Input::Press);
        step(300, 150, Input::Move);
        let mut canvas = Canvas::new(900, 500).unwrap();
        reader.draw(&mut canvas, &shot);
        save(&canvas, "text-box");
        assert_eq!(
            reader.input(
                POINT { x: 300, y: 150 },
                Input::Release,
                &shot,
                std::ptr::null_mut()
            ),
            Next::Stay
        );
        assert!(reader.work.is_some());
        reader.draw(&mut canvas, &shot);
        save(&canvas, "text-reading");
        // The answer of the thread, whatever this computer can read.
        let next = reader.input(
            POINT { x: 300, y: 150 },
            Input::Wake,
            &shot,
            std::ptr::null_mut(),
        );
        if next == Next::Done {
            let found = reader.found.unwrap();
            assert_eq!((found.at.x, found.at.y), (100, 151));
            assert_eq!(found.card().title, "已复制 7 个字");
            assert_eq!(system::COPIED.take(), "量尺寸和取颜色");
        }
        // Nothing there: the message stays until the next box is begun.
        let mut reader = Reader::default();
        let mut step =
            |x, y, input| reader.input(POINT { x, y }, input, &shot, std::ptr::null_mut());
        step(500, 300, Input::Press);
        step(700, 400, Input::Release);
        assert_eq!(step(700, 400, Input::Wake), Next::Stay);
        assert!(!reader.problem.is_empty());
        reader.draw(&mut canvas, &shot);
        save(&canvas, "text-nothing");
        // A click is no box.
        let mut step =
            |x, y, input| reader.input(POINT { x, y }, input, &shot, std::ptr::null_mut());
        step(10, 10, Input::Press);
        step(10, 10, Input::Release);
        assert!(reader.part.is_none() && reader.work.is_none());
    }
}
