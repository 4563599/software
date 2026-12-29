//! What is drawn on a part of the screen before it is copied: boxes, arrows, lines, words, and squares that make
//! something unreadable.

use windows_sys::Win32::{Foundation::*, Graphics::Gdi::*};

use crate::canvas::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Box,
    Arrow,
    Pen,
    Words,
    Squares,
}

pub struct Mark {
    pub kind: Kind,
    pub color: Color,
    /// 1.25 on a screen that Windows shows at 125 %.
    pub scale: f32,
    /// The two ends, every place a pen has passed, or where words begin and, across, how far they may go.
    pub points: Vec<POINT>,
    pub words: String,
}

/// The font of words on the picture, on a screen of this scale.
pub fn letters(scale: f32) -> Font {
    Font(Face::Strong, scaled(18, scale))
}

const WORDS: u32 = DT_WORDBREAK | DT_EDITCONTROL;

impl Mark {
    pub fn new(kind: Kind, color: Color, scale: f32, at: POINT) -> Self {
        Self {
            kind,
            color,
            scale,
            points: vec![at, at],
            words: String::new(),
        }
    }

    fn ends(&self) -> (POINT, POINT) {
        (self.points[0], self.points[self.points.len() - 1])
    }

    fn thick(&self) -> i32 {
        scaled(3, self.scale).max(2)
    }

    /// The cursor has gone on to here.
    pub fn to(&mut self, at: POINT) {
        let last = self.points.len() - 1;
        if self.kind != Kind::Pen {
            self.points[last] = at;
        } else if (self.points[last].x, self.points[last].y) != (at.x, at.y) {
            self.points.push(at);
        }
    }

    /// Whether there is nothing of it: a click where something was to be drawn.
    pub fn empty(&self) -> bool {
        let (from, to) = self.ends();
        let far = (from.x - to.x).abs().max((from.y - to.y).abs());
        match self.kind {
            Kind::Words => self.words.trim().is_empty(),
            Kind::Pen => self.points.len() < 3,
            _ => far < 4,
        }
    }

    /// All that it covers.
    pub fn area(&self) -> RECT {
        let first = between(self.points[0], self.points[0]);
        let whole = self.points.iter().fold(first, |whole, &at| RECT {
            left: whole.left.min(at.x),
            top: whole.top.min(at.y),
            right: whole.right.max(at.x + 1),
            bottom: whole.bottom.max(at.y + 1),
        });
        match self.kind {
            Kind::Squares => whole,
            // The head of an arrow is wider than its line.
            Kind::Arrow => grown(whole, self.thick() * 4),
            _ => grown(whole, self.thick() + 1),
        }
    }

    /// Draws it, as far as the canvas is not clipped. `image` is the picture without any marks.
    pub fn draw(&self, canvas: &mut Canvas, image: &Canvas) {
        let (from, to) = self.ends();
        let thick = self.thick();
        match self.kind {
            Kind::Box => canvas.ring(between(from, to), 0, thick as f32, self.color),
            Kind::Arrow => canvas.arrow(from, to, thick as f32, self.color),
            Kind::Pen => {
                for step in self.points.windows(2) {
                    canvas.stroke(step[0], step[1], thick as f32, self.color);
                }
            }
            Kind::Words => {
                let room = RECT {
                    left: from.x,
                    top: from.y,
                    right: to.x,
                    bottom: to.y,
                };
                canvas.text(room, &self.words, letters(self.scale), self.color, WORDS);
            }
            Kind::Squares => canvas.squares(image, between(from, to), scaled(12, self.scale)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Color = 0xE5352B;

    fn at(x: i32, y: i32) -> POINT {
        POINT { x, y }
    }

    /// Black and white columns, two points wide, so that anything drawn or evened out shows.
    fn stripes() -> Canvas {
        let mut image = Canvas::new(300, 200).unwrap();
        image.fill(image.whole(), 0xFFFFFF);
        for x in (0..300).step_by(4) {
            image.fill(area(x, 0, 2, 200), 0);
        }
        image
    }

    fn drawn(kind: Kind, points: &[POINT]) -> (Mark, Canvas) {
        let image = stripes();
        let mut mark = Mark::new(kind, RED, 1.0, points[0]);
        for &point in &points[1..] {
            mark.to(point);
        }
        mark.words = "这里点两下".into();
        let mut canvas = stripes();
        mark.draw(&mut canvas, &image);
        (mark, canvas)
    }

    #[test]
    fn every_mark_stays_in_its_area() {
        let image = stripes();
        for (kind, points) in [
            (Kind::Box, vec![at(180, 150), at(60, 40)]),
            (Kind::Arrow, vec![at(60, 150), at(180, 40)]),
            (Kind::Arrow, vec![at(100, 100), at(105, 100)]),
            (Kind::Pen, vec![at(60, 60), at(90, 140), at(180, 50)]),
            (Kind::Words, vec![at(60, 60), at(200, 100)]),
            (Kind::Squares, vec![at(60, 40), at(181, 151)]),
        ] {
            let (mark, canvas) = drawn(kind, &points);
            assert!(!mark.empty(), "{kind:?}");
            save(&canvas, &format!("mark-{kind:?}-{}", points[1].x));
            let area = mark.area();
            let mut changed = 0;
            for y in 0..200 {
                for x in 0..300 {
                    if canvas.color(at(x, y)) != image.color(at(x, y)) {
                        assert!(within(area, at(x, y)), "{kind:?} at {x}, {y}");
                        changed += 1;
                    }
                }
            }
            assert!(changed > 20, "{kind:?}: {changed}");
        }
    }

    #[test]
    fn marks_look_as_meant() {
        let (_, canvas) = drawn(Kind::Box, &[at(60, 40), at(180, 150)]);
        assert_eq!(canvas.color(at(61, 90)), RED);
        assert_eq!(canvas.color(at(120, 90)), 0);
        // An arrow is widest near its point and ends there.
        let (_, canvas) = drawn(Kind::Arrow, &[at(60, 100), at(200, 100)]);
        let high = |x| (0..200).filter(|&y| canvas.color(at(x, y)) == RED).count();
        assert!((2..=4).contains(&high(100)), "{}", high(100));
        assert!(high(188) > 7 && high(188) > high(196), "{}", high(188));
        assert_eq!(high(203), 0);
        // Nothing of the stripes can be told from the squares.
        let (_, canvas) = drawn(Kind::Squares, &[at(60, 40), at(180, 150)]);
        let grey = canvas.color(at(70, 50)) & 255;
        assert!((0x60..0xA0).contains(&grey), "{grey:x}");
        assert_eq!(canvas.color(at(66, 45)), canvas.color(at(67, 45)));
        assert_eq!(canvas.color(at(59, 45)), 0xFFFFFF);
    }

    #[test]
    fn a_click_leaves_no_mark() {
        for kind in [
            Kind::Box,
            Kind::Arrow,
            Kind::Squares,
            Kind::Pen,
            Kind::Words,
        ] {
            let mut mark = Mark::new(kind, RED, 1.0, at(50, 50));
            mark.to(at(50, 50));
            assert!(mark.empty(), "{kind:?}");
        }
    }
}
