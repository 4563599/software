//! A line at the top of the screen that says what can be done. It makes room when the cursor comes near.

use windows_sys::Win32::Foundation::*;

use crate::{
    canvas::*,
    shot::{Screen, Shot},
};

pub struct Hint(pub &'static str);

impl Hint {
    fn place(&self, shot: &Shot, at: POINT) -> (RECT, f32) {
        let screen = shot.screen(at);
        let scale = screen.scale;
        let words = measure(self.0, Font(Face::Plain, scaled(13, scale)), None);
        let wide = words.cx + scaled(36, scale);
        let left = (screen.area.left + screen.area.right - wide) / 2;
        let top = screen.area.top + scaled(18, scale);
        (area(left, top, wide, scaled(34, scale)), scale)
    }

    pub fn area(&self, at: POINT, shot: &Shot) -> RECT {
        self.place(shot, at).0
    }

    pub fn draw(&self, canvas: &mut Canvas, shot: &Shot, at: POINT) {
        let (place, scale) = self.place(shot, at);
        if within(grown(place, scaled(30, scale)), at) {
            return;
        }
        canvas.round(place, height(place) / 2, TEXT);
        canvas.text(
            place,
            self.0,
            Font(Face::Plain, scaled(13, scale)),
            0xFFFFFF,
            CENTER,
        );
    }
}

/// A few words in a dark box, such as a measure beside the cursor.
pub fn label_size(words: &str, scale: f32) -> SIZE {
    SIZE {
        cx: measure(words, Font(Face::Strong, scaled(15, scale)), None).cx + scaled(22, scale),
        cy: scaled(30, scale),
    }
}

pub fn label(canvas: &mut Canvas, place: RECT, words: &str, scale: f32) {
    canvas.round(place, scaled(6, scale), TEXT);
    let font = Font(Face::Strong, scaled(15, scale));
    canvas.text(place, words, font, 0xFFFFFF, CENTER);
}

/// Under a box or over it, where neither the screen ends nor something else is.
pub fn label_place(part: RECT, size: SIZE, screen: Screen, taken: RECT) -> RECT {
    let away = scaled(14, screen.scale);
    let left = part
        .left
        .min(screen.area.right - size.cx)
        .max(screen.area.left);
    let places = [
        part.bottom + away,
        part.top - away - size.cy,
        part.top + away,
    ]
    .map(|top| area(left, top, size.cx, size.cy));
    let free = |place: &&RECT| {
        let (seen, hidden) = (shared(**place, screen.area), shared(**place, taken));
        height(seen) == size.cy && width(hidden) * height(hidden) == 0
    };
    *places.iter().find(free).unwrap_or(&places[2])
}
