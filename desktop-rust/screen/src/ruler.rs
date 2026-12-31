//! 量尺寸: how far the same colour reaches around the cursor, or the size of a box that is drawn.

use windows_sys::Win32::Foundation::*;

use crate::{
    canvas::*,
    hint::{label, label_place, label_size},
    lens::{beside, Lens, Line},
    overlay::{Input, Next, Tool},
    shot::{Screen, Shot},
    system,
};

/// Easy to see on nearly every picture.
const MARK: Color = 0xFF3D00;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Way {
    Both,
    Across,
    Down,
    Box,
}

const WAYS: [(Way, &str, &str); 4] = [
    (Way::Both, "\u{E759}", "间距"),
    (Way::Across, "\u{E8AB}", "横向"),
    (Way::Down, "\u{E8CB}", "纵向"),
    (Way::Box, "\u{EF20}", "框选"),
];
const CLOSE: usize = WAYS.len();

pub struct Ruler {
    at: POINT,
    way: Way,
    /// How different the next point may be and still count as the same.
    tolerance: u32,
    /// Around the cursor, both ends included.
    reach: RECT,
    /// Where the box was begun, while it is drawn.
    from: Option<POINT>,
    boxed: Option<RECT>,
    /// What was copied last, as long as it is still the measure that is shown.
    copied: Option<String>,
    over: Option<usize>,
    pressed: Option<usize>,
    lens: Lens,
}

impl Default for Ruler {
    fn default() -> Self {
        Self {
            at: POINT::default(),
            way: Way::Both,
            tolerance: 30,
            reach: RECT::default(),
            from: None,
            boxed: None,
            copied: None,
            over: None,
            pressed: None,
            lens: Lens::default(),
        }
    }
}

/// How different two colours are, all three parts together.
fn difference(one: u32, other: u32) -> u32 {
    let part = |shift: u32| (one >> shift & 255).abs_diff(other >> shift & 255);
    part(16) + part(8) + part(0)
}

/// From a point as far as its colour goes, left, up, right and down, within a part of the picture.
fn reach(image: &Canvas, at: POINT, part: RECT, tolerance: u32) -> RECT {
    let points = image.points();
    let color = |x: i32, y: i32| points[(y * image.width + x) as usize];
    let own = color(at.x, at.y);
    let same = |x, y| difference(own, color(x, y)) <= tolerance;
    let mut found = area(at.x, at.y, 0, 0);
    while found.left > part.left && same(found.left - 1, at.y) {
        found.left -= 1;
    }
    while found.right < part.right - 1 && same(found.right + 1, at.y) {
        found.right += 1;
    }
    while found.top > part.top && same(at.x, found.top - 1) {
        found.top -= 1;
    }
    while found.bottom < part.bottom - 1 && same(at.x, found.bottom + 1) {
        found.bottom += 1;
    }
    found
}

struct Bar {
    whole: RECT,
    buttons: Vec<RECT>,
    note: RECT,
    help: RECT,
    scale: f32,
}

fn bar(screen: Screen) -> Bar {
    let scale = screen.scale;
    let of = |length| scaled(length, scale);
    let button = SIZE {
        cx: of(76),
        cy: of(32),
    };
    let (edge, note, close) = (of(6), of(84), of(36));
    let wide = edge * 2 + button.cx * WAYS.len() as i32 + note + close;
    let left = (screen.area.left + screen.area.right - wide) / 2;
    let top = screen.area.top + of(14);
    let mut buttons: Vec<RECT> = (0..WAYS.len() as i32)
        .map(|index| {
            area(
                left + edge + index * button.cx,
                top + edge,
                button.cx,
                button.cy,
            )
        })
        .collect();
    let end = buttons[WAYS.len() - 1].right;
    buttons.push(area(end + note, top + edge, close, button.cy));
    let whole = area(left, top, wide, button.cy + of(24) + edge);
    Bar {
        whole,
        buttons,
        note: area(end, top + edge, note, button.cy),
        help: area(left, whole.bottom - of(24), wide, of(20)),
        scale,
    }
}

impl Ruler {
    fn measure(&self) -> Option<String> {
        let RECT {
            left,
            top,
            right,
            bottom,
        } = self.reach;
        match self.way {
            Way::Both => Some(format!("{} × {}", right - left + 1, bottom - top + 1)),
            Way::Across => Some(format!("{}", right - left + 1)),
            Way::Down => Some(format!("{}", bottom - top + 1)),
            Way::Box => {
                let part = self.boxed?;
                Some(format!("{} × {}", width(part), height(part)))
            }
        }
    }

    fn copy(&mut self, window: HWND) {
        if let Some(words) = self.measure() {
            if system::copy(window, &words) {
                self.copied = Some(words);
            }
        }
    }

    fn choose(&mut self, way: Way) {
        self.way = way;
        self.boxed = None;
        self.from = None;
        self.copied = None;
    }

    /// The lines that show the measure, each with a short one across both ends.
    fn lines(&self, scale: f32) -> Vec<RECT> {
        let thick = scaled(1, scale).max(1);
        let end = scaled(5, scale);
        let (at, reach) = (self.at, self.reach);
        let mut lines = Vec::new();
        if matches!(self.way, Way::Both | Way::Across) {
            lines.push(area(reach.left, at.y, reach.right - reach.left + 1, thick));
            for x in [reach.left, reach.right + 1 - thick] {
                lines.push(area(x, at.y - end, thick, 2 * end + thick));
            }
        }
        if matches!(self.way, Way::Both | Way::Down) {
            lines.push(area(at.x, reach.top, thick, reach.bottom - reach.top + 1));
            for y in [reach.top, reach.bottom + 1 - thick] {
                lines.push(area(at.x - end, y, 2 * end + thick, thick));
            }
        }
        lines
    }

    /// The measure in words and where it stands. While a box is drawn the magnifier says it.
    fn label(&self, shot: &Shot) -> Option<(String, RECT, f32)> {
        if self.from.is_some() {
            return None;
        }
        let screen = shot.screen(self.at);
        let scale = screen.scale;
        let mut words = self.measure()?;
        if self.copied.as_ref() == Some(&words) {
            words += "　已复制";
        }
        let size = label_size(&words, scale);
        let place = match self.boxed.filter(|_| self.way == Way::Box) {
            Some(part) => label_place(part, size, screen, self.lens.area(self.at, shot)),
            None => beside(self.at, size, scaled(14, scale), screen.area),
        };
        Some((words, place, scale))
    }

    fn draw_bar(&self, canvas: &mut Canvas, screen: Screen) {
        let bar = bar(screen);
        let of = |length| scaled(length, bar.scale);
        let plain = Font(Face::Plain, of(13));
        canvas.panel(bar.whole, bar.scale);
        for (index, &button) in bar.buttons.iter().enumerate() {
            let chosen = index < CLOSE && WAYS[index].0 == self.way;
            let over = self.over == Some(index);
            let inner = grown(button, -of(1));
            if chosen {
                canvas.round(inner, of(6), ACCENT);
            } else if over {
                canvas.round(inner, of(6), SOFT);
            }
            if index == CLOSE {
                canvas.text(button, "\u{E711}", Font(Face::Icon, of(11)), MUTED, CENTER);
                continue;
            }
            let (_, icon, name) = WAYS[index];
            let (icon_color, color) = if chosen {
                (0xFFFFFF, 0xFFFFFF)
            } else {
                (ACCENT, TEXT)
            };
            let half = area(button.left + of(8), button.top, of(22), height(button));
            canvas.text(half, icon, Font(Face::Icon, of(14)), icon_color, CENTER);
            let rest = RECT {
                left: half.right + of(4),
                ..button
            };
            canvas.text(rest, name, plain, color, LEFT);
        }
        let note = if self.way == Way::Box {
            String::new()
        } else {
            format!("容差 {}", self.tolerance)
        };
        canvas.text(bar.note, &note, plain, MUTED, CENTER);
        let help = if self.way == Way::Box {
            "按住拖出一个框，松开就复制　滚轮放大　方向键微调　Esc 退出"
        } else {
            "点一下复制　滚轮改容差　方向键微调　Esc 退出"
        };
        canvas.text(bar.help, help, Font(Face::Plain, of(12)), MUTED, CENTER);
    }
}

impl Tool for Ruler {
    fn input(&mut self, at: POINT, input: Input, shot: &Shot, window: HWND) -> Next {
        let screen = shot.screen(at);
        let bar = bar(screen);
        self.at = at;
        self.over = bar.buttons.iter().position(|&button| within(button, at));
        if self.from.is_some() {
            self.over = None;
        }
        match input {
            Input::Press if within(bar.whole, at) => self.pressed = self.over,
            Input::Release if self.pressed.is_some() => {
                let pressed = self.pressed.take();
                if pressed == self.over {
                    match pressed {
                        Some(CLOSE) => return Next::Leave,
                        Some(index) => self.choose(WAYS[index].0),
                        None => {}
                    }
                }
            }
            Input::Press if self.way == Way::Box => self.from = Some(at),
            Input::Press => self.copy_here(at, screen, shot, window),
            Input::Enter if self.way != Way::Box => self.copy_here(at, screen, shot, window),
            // By the keyboard a box begins with one press and ends with the next.
            Input::Enter if self.from.is_none() => self.from = Some(at),
            Input::Release | Input::Enter => {
                if let Some(from) = self.from.take() {
                    let part = between(from, at);
                    self.boxed = Some(part).filter(|&part| width(part) > 1 || height(part) > 1);
                    self.copy(window);
                }
            }
            Input::Wheel(up) if self.way == Way::Box => self.lens.zoom(up),
            Input::Wheel(up) => {
                self.tolerance = if up {
                    (self.tolerance + 5).min(200)
                } else {
                    self.tolerance.saturating_sub(5)
                };
            }
            Input::Key(key) => {
                let chosen = WAYS.iter().position(|(way, ..)| *way == self.way);
                let chosen = chosen.unwrap_or_default();
                match key {
                    0x31..=0x34 => self.choose(WAYS[key as usize - 0x31].0),
                    0x09 => self.choose(WAYS[(chosen + 1) % WAYS.len()].0),
                    _ => {}
                }
            }
            _ => {}
        }
        if let Some(from) = self.from {
            self.boxed = Some(between(from, at));
            self.copied = None;
        }
        if self.way != Way::Box {
            self.reach = reach(&shot.image, at, screen.area, self.tolerance);
            if self.copied.is_some() && self.copied != self.measure() {
                self.copied = None;
            }
        }
        Next::Stay
    }

    fn areas(&self, shot: &Shot) -> Vec<RECT> {
        let screen = shot.screen(self.at);
        let mut areas = vec![grown(bar(screen).whole, scaled(14, screen.scale))];
        areas.extend(self.label(shot).map(|(_, place, _)| place));
        if self.way == Way::Box {
            areas.extend(self.boxed.map(|part| grown(part, 1)));
            areas.push(self.lens.area(self.at, shot));
        } else {
            let lines = self.lines(screen.scale);
            areas.extend(lines.into_iter().map(|line| grown(line, 1)));
        }
        areas
    }

    fn draw(&self, canvas: &mut Canvas, shot: &Shot) {
        let screen = shot.screen(self.at);
        canvas.copy(&shot.image, canvas.clipped());
        if self.way == Way::Box {
            if let Some(part) = self.boxed {
                canvas.tint(part, ACCENT, 0.12);
                canvas.outline(grown(part, 1), 0xFFFFFF, 1);
                canvas.outline(part, MARK, 1);
            }
        } else if self.over.is_none() {
            // Light around the lines, for pictures of nearly the same colour.
            let lines = self.lines(screen.scale);
            for &line in &lines {
                canvas.tint(grown(line, 1), 0xFFFFFF, 0.6);
            }
            for &line in &lines {
                canvas.fill(line, MARK);
            }
        }
        if self.from.is_none() {
            self.draw_bar(canvas, screen);
        }
        if self.over.is_some() {
            return;
        }
        if self.way == Way::Box {
            let (x, y) = (self.at.x - screen.area.left, self.at.y - screen.area.top);
            let words = self.from.and_then(|_| self.measure());
            let words = words.unwrap_or_else(|| format!("{x}, {y}"));
            self.lens.draw(canvas, shot, self.at, Line::Words(&words));
        }
        if let Some((words, place, scale)) = self.label(shot) {
            label(canvas, place, &words, scale);
        }
    }

    fn button(&self) -> bool {
        self.over.is_some()
    }
}

impl Ruler {
    fn copy_here(&mut self, at: POINT, screen: Screen, shot: &Shot, window: HWND) {
        self.reach = reach(&shot.image, at, screen.area, self.tolerance);
        self.copy(window);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shot::example;
    use std::ptr::null_mut;

    /// A blue button of 120 × 48 at 300, 200, with a light middle, on a grey page over two screens.
    fn page() -> Shot {
        let mut shot = example(&[(area(0, 0, 900, 600), 1.0), (area(900, 0, 500, 600), 1.25)]);
        shot.image.fill(area(0, 0, 1400, 600), 0xF4F6FA);
        shot.image.fill(area(300, 200, 120, 48), 0x2563EB);
        shot.image.fill(area(340, 215, 40, 18), 0x2B69EE);
        shot
    }

    fn step(ruler: &mut Ruler, shot: &Shot, x: i32, y: i32, input: Input) -> Next {
        ruler.input(POINT { x, y }, input, shot, null_mut())
    }

    #[test]
    fn a_colour_reaches_to_its_edges_and_to_the_end_of_the_screen() {
        let shot = page();
        let mut ruler = Ruler::default();
        step(&mut ruler, &shot, 310, 205, Input::Move);
        assert_eq!(ruler.measure().unwrap(), "120 × 48");
        // The middle differs by 15: the same with the usual tolerance, another one without any.
        step(&mut ruler, &shot, 360, 220, Input::Move);
        assert_eq!(ruler.measure().unwrap(), "120 × 48");
        for _ in 0..6 {
            step(&mut ruler, &shot, 360, 220, Input::Wheel(false));
        }
        assert_eq!(ruler.measure().unwrap(), "40 × 18");
        step(&mut ruler, &shot, 360, 100, Input::Key(0x32));
        assert_eq!(ruler.measure().unwrap(), "900");
        step(&mut ruler, &shot, 1000, 100, Input::Key(0x32));
        assert_eq!(ruler.measure().unwrap(), "500");
        step(&mut ruler, &shot, 360, 100, Input::Key(0x33));
        assert_eq!(ruler.measure().unwrap(), "200");
    }

    #[test]
    fn a_click_copies_and_says_so_until_the_measure_changes() {
        let shot = page();
        let mut ruler = Ruler::default();
        step(&mut ruler, &shot, 310, 205, Input::Move);
        step(&mut ruler, &shot, 310, 205, Input::Press);
        assert_eq!(system::COPIED.take(), "120 × 48");
        assert!(ruler.label(&shot).unwrap().0.ends_with("已复制"));
        step(&mut ruler, &shot, 312, 205, Input::Move);
        assert!(ruler.label(&shot).unwrap().0.ends_with("已复制"));
        step(&mut ruler, &shot, 312, 300, Input::Move);
        assert!(!ruler.label(&shot).unwrap().0.ends_with("已复制"));
    }

    #[test]
    fn a_box_holds_both_of_its_ends() {
        let shot = page();
        let mut ruler = Ruler::default();
        step(&mut ruler, &shot, 419, 247, Input::Key(0x34));
        assert_eq!(ruler.measure(), None);
        step(&mut ruler, &shot, 419, 247, Input::Press);
        step(&mut ruler, &shot, 350, 210, Input::Move);
        step(&mut ruler, &shot, 300, 200, Input::Release);
        assert_eq!(system::COPIED.take(), "120 × 48");
        // A click without a box takes the last one away.
        step(&mut ruler, &shot, 50, 300, Input::Press);
        step(&mut ruler, &shot, 50, 300, Input::Release);
        assert_eq!(ruler.measure(), None);
        step(&mut ruler, &shot, 10, 300, Input::Enter);
        step(&mut ruler, &shot, 19, 300, Input::Enter);
        assert_eq!(system::COPIED.take(), "10 × 1");
    }

    #[test]
    fn the_bar_changes_the_way_and_closes() {
        let shot = page();
        let mut ruler = Ruler::default();
        let buttons = bar(shot.screens[0]).buttons;
        let on = |index: usize| (buttons[index].left + 9, buttons[index].top + 9);
        let (x, y) = on(1);
        step(&mut ruler, &shot, x, y, Input::Move);
        assert!(ruler.button());
        step(&mut ruler, &shot, x, y, Input::Press);
        step(&mut ruler, &shot, x, y, Input::Release);
        assert_eq!(ruler.way, Way::Across);
        assert_eq!(system::COPIED.take(), "");
        // Pressed on one button and let go on another: nothing.
        step(&mut ruler, &shot, x, y, Input::Press);
        let (x, y) = on(CLOSE);
        assert_eq!(step(&mut ruler, &shot, x, y, Input::Release), Next::Stay);
        step(&mut ruler, &shot, x, y, Input::Press);
        assert_eq!(step(&mut ruler, &shot, x, y, Input::Release), Next::Leave);
    }

    #[test]
    fn it_can_be_looked_at() {
        let shot = page();
        for (name, x, y, key) in [
            ("ruler-both", 330, 208, 0x31),
            ("ruler-across", 600, 420, 0x32),
            ("ruler-down-125", 1100, 300, 0x33),
        ] {
            let mut ruler = Ruler::default();
            step(&mut ruler, &shot, x, y, Input::Key(key));
            let mut canvas = Canvas::new(1400, 600).unwrap();
            ruler.draw(&mut canvas, &shot);
            save(&canvas, name);
        }
        let mut ruler = Ruler::default();
        step(&mut ruler, &shot, 300, 200, Input::Key(0x34));
        step(&mut ruler, &shot, 300, 200, Input::Press);
        step(&mut ruler, &shot, 419, 247, Input::Release);
        let mut canvas = Canvas::new(1400, 600).unwrap();
        ruler.draw(&mut canvas, &shot);
        save(&canvas, "ruler-box");
    }
}
