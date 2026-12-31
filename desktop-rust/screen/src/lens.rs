//! The magnifier beside the cursor: the points around it, large, and a line about them.

use windows_sys::Win32::Foundation::*;

use crate::{
    canvas::*,
    shot::{Screen, Shot},
};

/// How many points across are shown, and how large each of them is.
const LEVELS: [(i32, i32); 5] = [(31, 5), (21, 7), (15, 10), (11, 14), (7, 21)];

pub struct Lens {
    level: usize,
}

/// What stands under the magnified points.
pub enum Line<'a> {
    Color,
    Words(&'a str),
}

struct Layout {
    panel: RECT,
    points: RECT,
    line: RECT,
    count: i32,
    size: i32,
}

/// Beside a place, on whichever side the screen has room.
pub fn beside(at: POINT, size: SIZE, away: i32, screen: RECT) -> RECT {
    let place = |at: i32, size: i32, from: i32, to: i32| {
        if at + away + size <= to {
            at + away
        } else {
            (at - away - size).max(from)
        }
    };
    area(
        place(at.x, size.cx, screen.left, screen.right),
        place(at.y, size.cy, screen.top, screen.bottom),
        size.cx,
        size.cy,
    )
}

impl Default for Lens {
    fn default() -> Self {
        Self { level: 2 }
    }
}

impl Lens {
    pub fn zoom(&mut self, closer: bool) {
        self.level = if closer {
            (self.level + 1).min(LEVELS.len() - 1)
        } else {
            self.level.saturating_sub(1)
        };
    }

    fn layout(&self, at: POINT, screen: Screen) -> Layout {
        let (count, size) = LEVELS[self.level];
        let size = scaled(size, screen.scale);
        let edge = scaled(6, screen.scale);
        let line = scaled(40, screen.scale);
        let across = count * size;
        let whole = SIZE {
            cx: across + 2 * edge,
            cy: across + edge + line,
        };
        let panel = beside(at, whole, scaled(22, screen.scale), screen.area);
        Layout {
            panel,
            points: area(panel.left + edge, panel.top + edge, across, across),
            line: area(panel.left + edge, panel.bottom - line, across, line),
            count,
            size,
        }
    }

    pub fn area(&self, at: POINT, shot: &Shot) -> RECT {
        let screen = shot.screen(at);
        grown(self.layout(at, screen).panel, scaled(14, screen.scale))
    }

    pub fn draw(&self, canvas: &mut Canvas, shot: &Shot, at: POINT, line: Line) {
        let screen = shot.screen(at);
        let scale = screen.scale;
        let Layout {
            panel,
            points,
            line: room,
            count,
            size,
        } = self.layout(at, screen);
        canvas.panel(panel, scale);
        let image = shot.image.whole();
        for row in 0..count {
            for column in 0..count {
                let from = POINT {
                    x: at.x + column - count / 2,
                    y: at.y + row - count / 2,
                };
                let color = if within(image, from) {
                    shot.image.color(from)
                } else {
                    BORDER
                };
                let place = area(
                    points.left + column * size,
                    points.top + row * size,
                    size,
                    size,
                );
                canvas.fill(place, color);
            }
        }
        for step in 1..count {
            let (x, y) = (points.left + step * size, points.top + step * size);
            canvas.tint(area(x, points.top, 1, height(points)), 0x808080, 0.18);
            canvas.tint(area(points.left, y, width(points), 1), 0x808080, 0.18);
        }
        let middle = area(
            points.left + count / 2 * size,
            points.top + count / 2 * size,
            size,
            size,
        );
        canvas.outline(grown(middle, 2), 0, 1);
        canvas.outline(grown(middle, 1), 0xFFFFFF, 1);
        let words = Font(Face::Code, scaled(16, scale));
        match line {
            Line::Color => {
                let color = shot.image.color(at);
                let side = scaled(22, scale);
                let swatch = area(room.left, room.top + (height(room) - side) / 2, side, side);
                canvas.round(swatch, scaled(4, scale), color);
                canvas.ring(swatch, scaled(4, scale), 1.0, OFF);
                let room = RECT {
                    left: swatch.right + scaled(8, scale),
                    ..room
                };
                canvas.text(room, &format!("#{color:06X}"), words, TEXT, LEFT);
            }
            Line::Words(text) => canvas.text(room, text, words, TEXT, CENTER),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shot::example;

    #[test]
    fn it_stays_on_the_screen_of_the_cursor() {
        let shot = example(&[(area(0, 0, 800, 600), 1.0), (area(800, 0, 800, 600), 1.25)]);
        let lens = Lens::default();
        for (x, y) in [(0, 0), (799, 599), (400, 300), (800, 0), (1599, 599)] {
            let at = POINT { x, y };
            let screen = shot.screen(at);
            let panel = lens.layout(at, screen).panel;
            let inside = shared(panel, screen.area);
            assert_eq!(
                (width(inside), height(inside)),
                (width(panel), height(panel)),
                "{x},{y}"
            );
            assert!(!within(panel, at));
        }
    }

    #[test]
    fn it_shows_the_points_around_the_cursor() {
        let mut shot = example(&[(area(0, 0, 400, 300), 1.0)]);
        shot.image.fill(area(0, 0, 400, 300), 0x204060);
        shot.image.fill(area(100, 100, 1, 1), 0xFF8800);
        let lens = Lens::default();
        let at = POINT { x: 100, y: 100 };
        let mut canvas = Canvas::new(400, 300).unwrap();
        lens.draw(&mut canvas, &shot, at, Line::Color);
        save(&canvas, "lens");
        let points = lens.layout(at, shot.screen(at)).points;
        let middle = POINT {
            x: (points.left + points.right) / 2,
            y: (points.top + points.bottom) / 2,
        };
        assert_eq!(canvas.color(middle), 0xFF8800);
        assert_eq!(
            canvas.color(POINT {
                x: points.left + 5,
                y: points.top + 5
            }),
            0x204060
        );
    }

    #[test]
    fn the_wheel_stops_at_both_ends() {
        let mut lens = Lens::default();
        for _ in 0..9 {
            lens.zoom(true);
        }
        assert_eq!(lens.level, LEVELS.len() - 1);
        for _ in 0..9 {
            lens.zoom(false);
        }
        assert_eq!(lens.level, 0);
        assert!(LEVELS.iter().all(|(count, _)| count % 2 == 1));
    }
}
