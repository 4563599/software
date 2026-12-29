//! A picture in memory and what is drawn on it. Shapes are drawn here point by point, with smooth edges; words by
//! Windows (GDI).

use std::{cell::RefCell, collections::HashMap, mem::size_of, path::Path, ptr::null_mut, slice};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::WindowsAndMessaging::{LoadImageW, IMAGE_BITMAP, LR_CREATEDIBSECTION, LR_LOADFROMFILE},
};

use crate::system::{text, wide};

/// 0xRRGGBB
pub type Color = u32;

// The colours of the dev tools: blue on light grey, red only for problems.
pub const PAGE: Color = 0xF4F6FA;
pub const CARD: Color = 0xFFFFFF;
pub const BORDER: Color = 0xDEE3EB;
pub const ACCENT: Color = 0x2563EB;
pub const DARK: Color = 0x1D4ED8;
pub const SOFT: Color = 0xEAF1FE;
pub const PRESS: Color = 0xDBEAFE;
pub const TEXT: Color = 0x1F2937;
pub const MUTED: Color = 0x6B7280;
pub const OFF: Color = 0xA5ACB6;
pub const PROBLEM: Color = 0xDC2626;

pub const LEFT: DRAW_TEXT_FORMAT = DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS;
pub const CENTER: DRAW_TEXT_FORMAT = DT_SINGLELINE | DT_VCENTER | DT_CENTER;
pub const LINES: DRAW_TEXT_FORMAT = DT_WORDBREAK | DT_EDITCONTROL | DT_END_ELLIPSIS;

pub fn area(x: i32, y: i32, width: i32, height: i32) -> RECT {
    RECT {
        left: x,
        top: y,
        right: x + width,
        bottom: y + height,
    }
}

pub fn width(area: RECT) -> i32 {
    area.right - area.left
}

pub fn height(area: RECT) -> i32 {
    area.bottom - area.top
}

pub fn grown(area: RECT, by: i32) -> RECT {
    RECT {
        left: area.left - by,
        top: area.top - by,
        right: area.right + by,
        bottom: area.bottom + by,
    }
}

pub fn same(a: RECT, b: RECT) -> bool {
    (a.left, a.top, a.right, a.bottom) == (b.left, b.top, b.right, b.bottom)
}

pub fn within(area: RECT, at: POINT) -> bool {
    (area.left..area.right).contains(&at.x) && (area.top..area.bottom).contains(&at.y)
}

/// What two areas share; empty when that is nothing.
pub fn shared(a: RECT, b: RECT) -> RECT {
    let left = a.left.max(b.left);
    let top = a.top.max(b.top);
    RECT {
        left,
        top,
        right: a.right.min(b.right).max(left),
        bottom: a.bottom.min(b.bottom).max(top),
    }
}

/// The box between two points, both of them in it.
pub fn between(a: POINT, b: POINT) -> RECT {
    RECT {
        left: a.x.min(b.x),
        top: a.y.min(b.y),
        right: a.x.max(b.x) + 1,
        bottom: a.y.max(b.y) + 1,
    }
}

/// A length at 100 % on a screen that is scaled.
pub fn scaled(length: i32, scale: f32) -> i32 {
    (length as f32 * scale).round() as i32
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Face {
    Plain,
    Strong,
    Code,
    Icon,
}

/// A face and its height in points of the screen.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Font(pub Face, pub i32);

thread_local!(static FONTS: RefCell<HashMap<Font, HFONT>> = RefCell::default());

unsafe fn create(name: &str, height: i32, weight: i32) -> HFONT {
    CreateFontW(
        -height,
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        DEFAULT_CHARSET as u32,
        0,
        0,
        CLEARTYPE_QUALITY as u32,
        0,
        wide(name).as_ptr(),
    )
}

/// The font, when it is installed: Windows silently takes another one otherwise.
unsafe fn installed(name: &str, height: i32) -> Option<HFONT> {
    let font = create(name, height, 400);
    let dc = CreateCompatibleDC(null_mut());
    let before = SelectObject(dc, font);
    let mut found = [0u16; 64];
    GetTextFaceW(dc, found.len() as i32, found.as_mut_ptr());
    SelectObject(dc, before);
    DeleteDC(dc);
    if text(&found).eq_ignore_ascii_case(name) {
        return Some(font);
    }
    DeleteObject(font);
    None
}

/// The same fonts as the dev tools: Source Han Sans when it is installed, otherwise YaHei.
pub fn handle(font: Font) -> HFONT {
    FONTS.with_borrow_mut(|fonts| {
        *fonts.entry(font).or_insert_with(|| unsafe {
            let Font(face, height) = font;
            match face {
                Face::Plain => installed("Noto Sans SC", height)
                    .unwrap_or_else(|| create("Microsoft YaHei UI", height, 400)),
                Face::Strong => installed("Noto Sans SC Medium", height)
                    .unwrap_or_else(|| create("Microsoft YaHei UI", height, 700)),
                Face::Code => create("Consolas", height, 400),
                Face::Icon => create("Segoe MDL2 Assets", height, 400),
            }
        })
    })
}

/// How far a point is outside a box with round corners; negative within it.
fn distance(x: f32, y: f32, area: RECT, radius: f32) -> f32 {
    let half = (width(area) as f32 / 2.0, height(area) as f32 / 2.0);
    let x = (x - area.left as f32 - half.0).abs() - half.0 + radius;
    let y = (y - area.top as f32 - half.1).abs() - half.1 + radius;
    x.max(0.0).hypot(y.max(0.0)) + x.max(y).min(0.0) - radius
}

/// A colour over a point of a picture, `cover` from 0 (nothing of it) to 1.
fn over(under: u32, color: Color, cover: f32) -> u32 {
    let share = (cover.clamp(0.0, 1.0) * 255.0).round() as u32;
    let part = |shift: u32| {
        let value = (0xFF00_0000 | color) >> shift & 255;
        let below = under >> shift & 255;
        ((value * share + below * (255 - share) + 127) / 255) << shift
    };
    part(24) | part(16) | part(8) | part(0)
}

/// A colour as Windows takes it, with red and blue the other way round.
pub fn reference(color: Color) -> COLORREF {
    color >> 16 & 0xFF | color & 0xFF00 | (color & 0xFF) << 16
}

pub struct Canvas {
    pub dc: HDC,
    pub width: i32,
    pub height: i32,
    bitmap: HBITMAP,
    before: HGDIOBJ,
    points: *mut u32,
    clip: RECT,
}

impl Canvas {
    pub fn new(width: i32, height: i32) -> Option<Self> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            let mut points = null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut points, null_mut(), 0);
            if bitmap.is_null() {
                DeleteDC(dc);
                return None;
            }
            let before = SelectObject(dc, bitmap);
            SetBkMode(dc, TRANSPARENT as i32);
            Some(Self {
                dc,
                width,
                height,
                bitmap,
                before,
                points: points.cast(),
                clip: area(0, 0, width, height),
            })
        }
    }

    /// For Windows to draw, as long as the canvas is there.
    pub fn bitmap(&self) -> HBITMAP {
        self.bitmap
    }

    pub fn whole(&self) -> RECT {
        area(0, 0, self.width, self.height)
    }

    /// 0xAARRGGBB, row by row from the top.
    pub fn points(&self) -> &[u32] {
        unsafe {
            GdiFlush();
            slice::from_raw_parts(self.points, (self.width * self.height) as usize)
        }
    }

    pub fn points_mut(&mut self) -> &mut [u32] {
        unsafe {
            GdiFlush();
            slice::from_raw_parts_mut(self.points, (self.width * self.height) as usize)
        }
    }

    pub fn color(&self, at: POINT) -> Color {
        self.points()[(at.y * self.width + at.x) as usize] & 0xFFFFFF
    }

    /// Fills it with the picture of a file.
    pub fn load(&self, path: &Path) -> bool {
        unsafe {
            let path = wide(&path.to_string_lossy());
            let how = LR_LOADFROMFILE | LR_CREATEDIBSECTION;
            let picture = LoadImageW(null_mut(), path.as_ptr(), IMAGE_BITMAP, 0, 0, how);
            let dc = CreateCompatibleDC(null_mut());
            let before = SelectObject(dc, picture);
            BitBlt(self.dc, 0, 0, self.width, self.height, dc, 0, 0, SRCCOPY);
            SelectObject(dc, before);
            DeleteObject(picture);
            DeleteDC(dc);
            !picture.is_null()
        }
    }

    /// From now on only this part is drawn on.
    pub fn clip(&mut self, part: RECT) {
        self.clip = shared(part, self.whole());
        let RECT {
            left,
            top,
            right,
            bottom,
        } = self.clip;
        unsafe {
            let region = CreateRectRgn(left, top, right, bottom);
            SelectClipRgn(self.dc, region);
            DeleteObject(region);
        }
    }

    pub fn clipped(&self) -> RECT {
        self.clip
    }

    /// Each point of an area with the colour `paint` makes of it.
    fn change(&mut self, part: RECT, mut paint: impl FnMut(i32, i32, u32) -> u32) {
        let part = shared(part, self.clip);
        if part.left >= part.right {
            return;
        }
        let row = self.width as usize;
        let points = self.points_mut();
        for y in part.top..part.bottom {
            let start = y as usize * row;
            let line = &mut points[start + part.left as usize..start + part.right as usize];
            for (x, point) in (part.left..).zip(line) {
                *point = paint(x, y, *point);
            }
        }
    }

    /// The same without the middle, where there is nothing to work out for each point.
    fn change_around(
        &mut self,
        part: RECT,
        middle: RECT,
        mut paint: impl FnMut(i32, i32, u32) -> u32,
    ) {
        if middle.left >= middle.right || middle.top >= middle.bottom {
            return self.change(part, paint);
        }
        let beside = RECT {
            top: middle.top,
            bottom: middle.bottom,
            ..part
        };
        for side in [
            RECT {
                bottom: middle.top,
                ..part
            },
            RECT {
                top: middle.bottom,
                ..part
            },
            RECT {
                right: middle.left,
                ..beside
            },
            RECT {
                left: middle.right,
                ..beside
            },
        ] {
            self.change(side, &mut paint);
        }
    }

    pub fn fill(&mut self, part: RECT, color: Color) {
        self.change(part, |_, _, _| 0xFF00_0000 | color);
    }

    /// A colour laid over an area, `cover` from 0 to 1.
    pub fn tint(&mut self, part: RECT, color: Color, cover: f32) {
        self.change(part, |_, _, point| over(point, color, cover));
    }

    /// A one-point frame just inside an area.
    pub fn outline(&mut self, part: RECT, color: Color, thick: i32) {
        let RECT {
            left,
            top,
            right,
            bottom,
        } = part;
        for (x, y, width, height) in [
            (left, top, right - left, thick),
            (left, bottom - thick, right - left, thick),
            (left, top, thick, bottom - top),
            (right - thick, top, thick, bottom - top),
        ] {
            self.fill(area(x, y, width, height), color);
        }
    }

    /// A filled box with round corners.
    pub fn round(&mut self, part: RECT, radius: i32, color: Color) {
        let middle = grown(part, -radius - 1);
        self.change(middle, |_, _, _| 0xFF00_0000 | color);
        self.change_around(part, middle, |x, y, point| {
            let away = distance(x as f32 + 0.5, y as f32 + 0.5, part, radius as f32);
            over(point, color, 0.5 - away)
        });
    }

    /// The edge of a box with round corners.
    pub fn ring(&mut self, part: RECT, radius: i32, thick: f32, color: Color) {
        let middle = grown(part, -radius - thick.ceil() as i32 - 1);
        self.change_around(part, middle, |x, y, point| {
            let away = distance(x as f32 + 0.5, y as f32 + 0.5, part, radius as f32);
            let cover = (0.5 - away).clamp(0.0, 1.0) - (0.5 - away - thick).clamp(0.0, 1.0);
            over(point, color, cover)
        });
    }

    /// A line with round ends.
    pub fn stroke(&mut self, from: POINT, to: POINT, thick: f32, color: Color) {
        let (x, y) = ((to.x - from.x) as f32, (to.y - from.y) as f32);
        let long = (x * x + y * y).max(1.0);
        let room = grown(between(from, to), (thick / 2.0) as i32 + 1);
        self.change(room, |at_x, at_y, point| {
            let (at_x, at_y) = ((at_x - from.x) as f32, (at_y - from.y) as f32);
            let along = ((at_x * x + at_y * y) / long).clamp(0.0, 1.0);
            let away = (at_x - along * x).hypot(at_y - along * y) - thick / 2.0;
            over(point, color, 0.5 - away)
        });
    }

    /// A line with a point at its second end.
    pub fn arrow(&mut self, from: POINT, to: POINT, thick: f32, color: Color) {
        let (x, y) = ((to.x - from.x) as f32, (to.y - from.y) as f32);
        let long = x.hypot(y).max(1.0);
        let (x, y) = (x / long, y / long);
        let head = (thick * 5.0).min(long);
        let half = head * 0.45;
        let neck = POINT {
            x: to.x - (x * head * 0.8).round() as i32,
            y: to.y - (y * head * 0.8).round() as i32,
        };
        self.stroke(from, neck, thick, color);
        // How far a point is outside the three sides of the head.
        let side = head.hypot(half);
        self.change(
            grown(between(from, to), half as i32 + 2),
            |at_x, at_y, point| {
                let (at_x, at_y) = ((at_x - to.x) as f32, (at_y - to.y) as f32);
                let back = -(at_x * x + at_y * y);
                let beside = (at_x * y - at_y * x).abs();
                let away = ((beside * head - back * half) / side).max(back - head);
                over(point, color, 0.5 - away)
            },
        );
    }

    /// An area of another picture of the same size in squares of one colour each, so that nothing can be read there.
    pub fn squares(&mut self, from: &Canvas, part: RECT, size: i32) {
        let part = shared(part, self.whole());
        let seen = shared(part, self.clip);
        let points = from.points();
        for top in (part.top..part.bottom).step_by(size as usize) {
            for left in (part.left..part.right).step_by(size as usize) {
                let square = shared(area(left, top, size, size), part);
                let both = shared(square, seen);
                if width(both) * height(both) == 0 {
                    continue;
                }
                let mut sum = [0u32; 3];
                for y in square.top..square.bottom {
                    let row = (y * from.width) as usize;
                    for point in &points[row + square.left as usize..row + square.right as usize] {
                        for (sum, shift) in sum.iter_mut().zip([16, 8, 0]) {
                            *sum += point >> shift & 255;
                        }
                    }
                }
                let count = (width(square) * height(square)) as u32;
                let [red, green, blue] = sum.map(|sum| sum / count);
                self.fill(square, red << 16 | green << 8 | blue);
            }
        }
    }

    /// A part of it as a picture of its own.
    pub fn cut(&self, part: RECT) -> Option<Self> {
        let cut = Self::new(width(part), height(part))?;
        unsafe {
            BitBlt(
                cut.dc, 0, 0, cut.width, cut.height, self.dc, part.left, part.top, SRCCOPY,
            );
        }
        Some(cut)
    }

    /// What a box casts on the picture around it.
    pub fn shadow(&mut self, part: RECT, radius: i32, wide: i32) {
        let middle = grown(part, -radius - 2);
        self.change_around(grown(part, wide), middle, |x, y, point| {
            let away = distance(x as f32 + 0.5, y as f32 + 0.5, part, radius as f32);
            if away < -1.0 {
                return point;
            }
            let near = 1.0 - (away.max(0.0) / wide as f32).min(1.0);
            over(point, 0x0F172A, 0.2 * near * near)
        });
    }

    /// A box with a shadow, as all the small panels have.
    pub fn panel(&mut self, part: RECT, scale: f32) {
        let radius = scaled(8, scale);
        self.shadow(part, radius, scaled(14, scale));
        self.round(part, radius, CARD);
        self.ring(part, radius, 1.0, BORDER);
    }

    /// Words drawn by Windows leave a picture with transparency see-through; this makes the inside of a box whole again.
    pub fn solid(&mut self, part: RECT, radius: i32) {
        let middle = grown(part, -radius - 2);
        self.change(middle, |_, _, point| point | 0xFF00_0000);
        self.change_around(part, middle, |x, y, point| {
            let away = distance(x as f32 + 0.5, y as f32 + 0.5, part, radius as f32);
            if away < -1.0 {
                point | 0xFF00_0000
            } else {
                point
            }
        });
    }

    pub fn text(&mut self, part: RECT, words: &str, font: Font, color: Color, how: u32) {
        let words = wide(words);
        let mut part = part;
        unsafe {
            SelectObject(self.dc, handle(font));
            SetTextColor(self.dc, reference(color));
            DrawTextW(
                self.dc,
                words.as_ptr(),
                words.len() as i32 - 1,
                &mut part,
                how | DT_NOPREFIX,
            );
        }
    }

    /// A part of another picture of the same size, in the same place.
    pub fn copy(&mut self, from: &Canvas, part: RECT) {
        let part = shared(part, self.clip);
        unsafe {
            BitBlt(
                self.dc,
                part.left,
                part.top,
                width(part),
                height(part),
                from.dc,
                part.left,
                part.top,
                SRCCOPY,
            );
        }
    }

    /// Shows a part in a window, in the same place.
    pub fn show(&self, window: HDC, part: RECT) {
        unsafe {
            BitBlt(
                window,
                part.left,
                part.top,
                width(part),
                height(part),
                self.dc,
                part.left,
                part.top,
                SRCCOPY,
            );
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.before);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

/// How large words are, on one line or, with a width to stay in, on several.
pub fn measure(words: &str, font: Font, room: Option<i32>) -> SIZE {
    let words = wide(words);
    let mut part = area(0, 0, room.unwrap_or(0), 0);
    let how = if room.is_some() { LINES } else { DT_SINGLELINE };
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        let before = SelectObject(dc, handle(font));
        DrawTextW(
            dc,
            words.as_ptr(),
            words.len() as i32 - 1,
            &mut part,
            how | DT_CALCRECT | DT_NOPREFIX,
        );
        SelectObject(dc, before);
        DeleteDC(dc);
    }
    SIZE {
        cx: width(part),
        cy: height(part),
    }
}

/// Writes a picture to a file, for a test to be looked at.
#[cfg(test)]
pub fn save(canvas: &Canvas, name: &str) {
    let Some(folder) = std::env::var_os("DESKTOP_SCREEN_PICTURES") else {
        return;
    };
    let points = canvas.points();
    let mut file = b"BM".to_vec();
    let size = points.len() as u32 * 4;
    for value in [54 + size, 0, 54, 40, canvas.width as u32] {
        file.extend(value.to_le_bytes());
    }
    file.extend((-canvas.height).to_le_bytes());
    file.extend([1, 0, 32, 0]);
    file.extend([0u8; 24]);
    for point in points {
        file.extend(point.to_le_bytes());
    }
    let folder = std::path::PathBuf::from(folder);
    std::fs::write(folder.join(name).with_extension("bmp"), file).unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_stay_in_place_with_smooth_corners() {
        let mut canvas = Canvas::new(40, 30).unwrap();
        canvas.fill(canvas.whole(), 0xFFFFFF);
        canvas.round(area(10, 5, 20, 20), 6, 0x112233);
        let at = |canvas: &Canvas, x, y| canvas.color(POINT { x, y });
        assert_eq!(at(&canvas, 20, 15), 0x112233);
        assert_eq!(at(&canvas, 9, 15), 0xFFFFFF);
        assert_eq!(at(&canvas, 30, 15), 0xFFFFFF);
        assert_eq!(at(&canvas, 10, 5), 0xFFFFFF);
        // The straight edge is full at its first point.
        assert_eq!(at(&canvas, 10, 15), 0x112233);
        let corner = at(&canvas, 12, 6) & 255;
        assert!((0x34..0xFF).contains(&corner), "{corner:x}");
        // Nothing is drawn outside the part that was chosen.
        canvas.clip(area(0, 0, 5, 5));
        canvas.fill(area(0, 0, 40, 30), 0);
        assert_eq!(at(&canvas, 4, 4), 0);
        assert_eq!(at(&canvas, 5, 5), 0xFFFFFF);
        canvas.text(
            area(0, 0, 40, 30),
            "国国国",
            Font(Face::Strong, 20),
            0xFF0000,
            LEFT,
        );
        assert_eq!(at(&canvas, 20, 15), 0x112233);
    }

    #[test]
    fn a_colour_is_mixed_with_what_is_below() {
        assert_eq!(over(0xFF000000, 0xFFFFFF, 0.0), 0xFF000000);
        assert_eq!(over(0xFF000000, 0xFFFFFF, 1.0), 0xFFFFFFFF);
        assert_eq!(over(0xFF000000, 0xFF8000, 0.5), 0xFF804000);
        // On nothing, the colour is stored with its share already in it, as layered windows want it.
        assert_eq!(over(0, 0xFFFFFF, 0.5), 0x80808080);
    }

    #[test]
    fn words_are_measured_and_broken_into_lines() {
        let font = Font(Face::Plain, 14);
        let one = measure("取颜色", font, None);
        assert!(one.cx >= 36 && one.cy >= 14);
        let many = measure(&"取颜色".repeat(10), font, Some(100));
        assert!(many.cx <= 100 && many.cy >= 4 * one.cy, "{}", many.cy);
    }
}
