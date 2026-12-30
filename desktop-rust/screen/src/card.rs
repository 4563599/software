//! What a tool has done, shown for a moment beside the place. It never takes the keyboard, so work goes on at once.

use std::{
    cell::RefCell,
    collections::VecDeque,
    mem::size_of,
    ptr::{null, null_mut},
    thread,
    time::{Duration, Instant},
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{Controls::WM_MOUSELEAVE, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

use crate::{
    canvas::*,
    lens::beside,
    shot::{nearest, screens},
    system,
};

const CLASS: *const u16 = w!("DesktopTools.Card");
const WIDE: i32 = 330;
const ROW: i32 = 28;

#[derive(Default)]
pub struct Card {
    pub title: String,
    /// The value that was copied, in large letters.
    pub value: String,
    pub swatch: Option<Color>,
    /// Several lines, such as the text that was read.
    pub body: String,
    /// Other values, each copied by a click on it.
    pub rows: Vec<(&'static str, String)>,
    /// The button that starts over.
    pub again: &'static str,
    pub problem: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Part {
    Row(usize),
    Again,
    Close,
}

/// Places inside the card, counted from its own corner.
struct Layout {
    size: SIZE,
    swatch: RECT,
    title: RECT,
    value: RECT,
    again: RECT,
    close: RECT,
    body: RECT,
    rows: Vec<RECT>,
}

impl Layout {
    fn part(&self, at: POINT) -> Option<Part> {
        if within(self.close, at) {
            return Some(Part::Close);
        }
        if within(self.again, at) {
            return Some(Part::Again);
        }
        let row = self.rows.iter().position(|&row| within(row, at));
        row.map(Part::Row)
    }
}

impl Card {
    fn layout(&self, scale: f32) -> Layout {
        let of = |length| scaled(length, scale);
        let wide = of(WIDE);
        let edge = of(14);
        let close = area(wide - of(32), of(4), of(28), of(26));
        let room = |width| {
            if self.again.is_empty() {
                area(close.left, of(6), 0, 0)
            } else {
                area(close.left - width, of(6), width, of(22))
            }
        };
        let again = room(measure(self.again, Font(Face::Plain, of(12)), None).cx + of(16));
        let mut left = edge;
        let mut top = of(10);
        let mut swatch = area(edge, top + of(2), 0, 0);
        if self.swatch.is_some() {
            swatch = area(edge, of(13), of(40), of(40));
            left = swatch.right + of(12);
        }
        let title = area(left, top, again.left - left - of(4), of(20));
        top = title.bottom;
        let mut value = area(left, top, wide - left - edge, 0);
        if !self.value.is_empty() {
            value.bottom += of(26);
            top = value.bottom + of(4);
        }
        let mut body = area(edge, top + of(2), wide - 2 * edge, 0);
        if !self.body.is_empty() {
            let font = Font(Face::Plain, of(13));
            let most = 6 * measure("国", font, None).cy;
            body.bottom += measure(&self.body, font, Some(width(body))).cy.min(most);
            top = body.bottom + of(4);
        }
        let mut rows = Vec::new();
        if !self.rows.is_empty() {
            top = top.max(swatch.bottom) + of(8);
            for _ in &self.rows {
                rows.push(area(of(6), top, wide - of(12), of(ROW)));
                top += of(ROW);
            }
            top -= of(4);
        }
        Layout {
            size: SIZE {
                cx: wide,
                cy: top + of(10),
            },
            swatch,
            title,
            value,
            again,
            close,
            body,
            rows,
        }
    }

    /// The card with room for its shadow around it.
    fn picture(&self, layout: &Layout, hover: Option<Part>, scale: f32) -> Option<Canvas> {
        let of = |length| scaled(length, scale);
        let edge = of(16);
        let size = layout.size;
        let mut canvas = Canvas::new(size.cx + 2 * edge, size.cy + 2 * edge)?;
        let place = |part: RECT| area(part.left + edge, part.top + edge, width(part), height(part));
        let card = place(area(0, 0, size.cx, size.cy));
        canvas.panel(card, scale);
        if let Some(color) = self.swatch {
            canvas.round(place(layout.swatch), of(6), color);
            canvas.ring(place(layout.swatch), of(6), 1.0, OFF);
        }
        let plain = Font(Face::Plain, of(12));
        let (font, color) = match (self.problem, self.value.is_empty()) {
            (true, _) => (Font(Face::Strong, of(13)), PROBLEM),
            (false, true) => (Font(Face::Strong, of(13)), TEXT),
            (false, false) => (plain, MUTED),
        };
        canvas.text(place(layout.title), &self.title, font, color, LEFT);
        let large = Font(Face::Code, of(19));
        canvas.text(place(layout.value), &self.value, large, ACCENT, LEFT);
        let body = Font(Face::Plain, of(13));
        canvas.text(place(layout.body), &self.body, body, TEXT, LINES);
        for (index, ((label, value), &row)) in self.rows.iter().zip(&layout.rows).enumerate() {
            let row = place(row);
            let over = hover == Some(Part::Row(index));
            if over {
                canvas.round(row, of(5), SOFT);
            }
            let label_room = area(row.left + of(8), row.top, of(66), height(row));
            canvas.text(label_room, label, plain, MUTED, LEFT);
            let room = RECT {
                left: label_room.right,
                right: row.right - of(30),
                ..row
            };
            canvas.text(room, value, Font(Face::Code, of(14)), TEXT, LEFT);
            let icon = RECT {
                left: row.right - of(30),
                ..row
            };
            let color = if over { ACCENT } else { OFF };
            canvas.text(icon, "\u{E8C8}", Font(Face::Icon, of(12)), color, CENTER);
        }
        if !self.again.is_empty() {
            if hover == Some(Part::Again) {
                canvas.round(place(layout.again), of(5), SOFT);
            }
            canvas.text(place(layout.again), self.again, plain, ACCENT, CENTER);
        }
        if hover == Some(Part::Close) {
            canvas.round(place(layout.close), of(5), SOFT);
        }
        let cross = Font(Face::Icon, of(10));
        canvas.text(place(layout.close), "\u{E711}", cross, MUTED, CENTER);
        canvas.solid(card, of(8));
        Some(canvas)
    }

    /// Shows it beside a place on the screens. True when the user wants to start over.
    pub fn show(mut self, at: POINT) -> bool {
        close_others();
        let screen = nearest(&screens(), at);
        let mut layout = self.layout(screen.scale);
        let place = beside(at, layout.size, scaled(16, screen.scale), screen.work);
        let life = match (self.problem, self.rows.is_empty(), self.body.is_empty()) {
            (true, ..) => 7000,
            (false, false, _) => 8000,
            (false, true, false) => 5000,
            _ => 3000,
        };
        let mut until = Instant::now() + Duration::from_millis(life);
        let mut hover = None;
        // Whether the cursor is on the card, which then stays.
        let mut over = false;
        unsafe {
            system::class(CLASS, Some(procedure), IDC_ARROW);
            let window = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                CLASS,
                w!("桌面小工具"),
                WS_POPUP,
                place.left,
                place.top,
                0,
                0,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            if window.is_null() {
                return false;
            }
            let edge = scaled(16, screen.scale);
            let paint = |card: &Card, layout: &Layout, hover| {
                if let Some(canvas) = card.picture(layout, hover, screen.scale) {
                    let corner = POINT {
                        x: place.left - edge,
                        y: place.top - edge,
                    };
                    present(window, &canvas, corner);
                }
            };
            paint(&self, &layout, hover);
            ShowWindow(window, SW_SHOWNOACTIVATE);
            SetTimer(window, 1, 100, None);
            let mut again = false;
            'shown: loop {
                let mut message = MSG::default();
                if GetMessageW(&mut message, null_mut(), 0, 0) <= 0 {
                    break;
                }
                DispatchMessageW(&message);
                while let Some((message, l)) = EVENTS.with_borrow_mut(|events| events.pop_front()) {
                    let part = layout.part(POINT {
                        x: l as i16 as i32 - edge,
                        y: (l >> 16) as i16 as i32 - edge,
                    });
                    let mut now = hover;
                    match message {
                        WM_TIMER => {
                            if over {
                                until = until.max(Instant::now() + Duration::from_millis(1500));
                            } else if Instant::now() >= until {
                                break 'shown;
                            }
                        }
                        WM_MOUSEMOVE => {
                            now = part;
                            over = true;
                            let mut leave = TRACKMOUSEEVENT {
                                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                                dwFlags: TME_LEAVE,
                                hwndTrack: window,
                                dwHoverTime: 0,
                            };
                            TrackMouseEvent(&mut leave);
                            let shape = if part.is_some() { IDC_HAND } else { IDC_ARROW };
                            SetCursor(LoadCursorW(null_mut(), shape));
                        }
                        WM_MOUSELEAVE => {
                            now = None;
                            over = false;
                        }
                        WM_LBUTTONUP => match part {
                            Some(Part::Close) => break 'shown,
                            Some(Part::Again) => {
                                again = true;
                                break 'shown;
                            }
                            Some(Part::Row(row)) => {
                                self.choose(window, row);
                                layout = self.layout(screen.scale);
                                until = Instant::now() + Duration::from_millis(2500);
                                paint(&self, &layout, now);
                            }
                            None => {}
                        },
                        _ => break 'shown,
                    }
                    if now != hover {
                        hover = now;
                        paint(&self, &layout, hover);
                    }
                }
            }
            DestroyWindow(window);
            EVENTS.take();
            if again {
                system::settle();
            }
            again
        }
    }

    fn choose(&mut self, window: HWND, row: usize) {
        let value = self.rows[row].1.clone();
        self.problem = !system::copy(window, &value);
        self.title = if self.problem {
            NOT_COPIED.into()
        } else {
            self.value = value;
            COPIED.into()
        };
    }
}

pub const COPIED: &str = "已复制";
pub const NOT_COPIED: &str = "没有复制成功，请再点一次";

thread_local!(static EVENTS: RefCell<VecDeque<(u32, LPARAM)>> = RefCell::default());

unsafe extern "system" fn procedure(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
        WM_SETCURSOR => return 1,
        WM_TIMER | WM_MOUSEMOVE | WM_MOUSELEAVE | WM_LBUTTONUP | WM_RBUTTONUP | WM_CLOSE => {}
        _ => return DefWindowProcW(window, message, w, l),
    }
    EVENTS.with_borrow_mut(|events| events.push_back((message, l)));
    0
}

/// Shows a picture with transparency as a window.
pub unsafe fn present(window: HWND, canvas: &Canvas, corner: POINT) {
    let size = SIZE {
        cx: canvas.width,
        cy: canvas.height,
    };
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    canvas.points();
    UpdateLayeredWindow(
        window,
        null_mut(),
        &corner,
        &size,
        canvas.dc,
        &POINT::default(),
        0,
        &blend,
        ULW_ALPHA,
    );
}

/// A card that is still there, from this program started earlier, makes room.
pub fn close_others() {
    for turn in 0..20 {
        unsafe {
            let window = FindWindowW(CLASS, null());
            if window.is_null() {
                if turn > 0 {
                    system::settle();
                }
                return;
            }
            PostMessageW(window, WM_CLOSE, 0, 0);
        }
        thread::sleep(Duration::from_millis(15));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn color() -> Card {
        Card {
            title: COPIED.into(),
            value: "#FF6B35".into(),
            swatch: Some(0xFF6B35),
            rows: crate::color::others(0xFF6B35),
            again: "再取一个",
            ..Default::default()
        }
    }

    #[test]
    fn its_parts_do_not_cover_each_other() {
        for scale in [1.0, 1.25, 2.0] {
            let layout = color().layout(scale);
            let mut all = vec![layout.swatch, layout.value, layout.again, layout.close];
            all.push(layout.title);
            all.extend(&layout.rows);
            for (index, &one) in all.iter().enumerate() {
                for &other in &all[index + 1..] {
                    let both = shared(one, other);
                    assert_eq!(width(both) * height(both), 0, "{scale}");
                }
                assert!(one.right <= layout.size.cx && one.bottom <= layout.size.cy);
            }
            let row = layout.rows[2];
            let at = POINT {
                x: row.left + 5,
                y: row.top + 5,
            };
            assert_eq!(layout.part(at), Some(Part::Row(2)));
        }
    }

    #[test]
    fn long_text_is_cut_and_a_message_is_small() {
        let long = Card {
            title: "已复制 1200 个字".into(),
            body: "第一行\n".repeat(60),
            ..Default::default()
        };
        let short = Card {
            title: "已复制".into(),
            body: "MainActivity.kt".into(),
            ..Default::default()
        };
        assert!(long.layout(1.0).size.cy < 180);
        assert!(short.layout(1.0).size.cy < 80);
        let failed = Card {
            title: "没有认出文字".into(),
            body: "没有截到屏幕的画面，请再点一次提取文字。".into(),
            problem: true,
            ..Default::default()
        };
        for (name, card, scale, hover) in [
            ("card-color", color(), 1.0, Some(Part::Row(1))),
            ("card-color-125", color(), 1.25, Some(Part::Again)),
            ("card-text", long, 1.0, None),
            ("card-short", short, 1.0, Some(Part::Close)),
            ("card-problem", failed, 1.0, None),
        ] {
            let canvas = card.picture(&card.layout(scale), hover, scale).unwrap();
            // See-through outside, whole inside.
            assert_eq!(canvas.points()[0] >> 24, 0);
            let middle = (canvas.height / 2 * canvas.width + canvas.width / 2) as usize;
            assert_eq!(canvas.points()[middle] >> 24, 255);
            save(&canvas, name);
        }
    }
}
