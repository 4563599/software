//! 屏幕取色: the colour of one point of the screen, in the ways it is written.

use windows_sys::Win32::Foundation::*;

use crate::{
    canvas::*,
    card::{Card, COPIED, NOT_COPIED},
    hint::Hint,
    lens::{Lens, Line},
    overlay::{Input, Next, Tool},
    shot::Shot,
    system,
};

#[derive(Default)]
pub struct Picker {
    at: POINT,
    lens: Lens,
    pressed: bool,
    pub picked: Option<Picked>,
}

#[derive(Clone, Copy)]
pub struct Picked {
    color: Color,
    /// Where it was on the screens.
    pub at: POINT,
    copied: bool,
}

impl Picked {
    /// Says what was copied and offers the other ways to write it.
    pub fn card(&self) -> Card {
        Card {
            title: if self.copied { COPIED } else { NOT_COPIED }.into(),
            value: hex(self.color),
            swatch: Some(self.color),
            rows: others(self.color),
            again: "再取一个",
            problem: !self.copied,
            ..Default::default()
        }
    }
}

const HINT: Hint = Hint("点一下复制颜色　滚轮放大　方向键一格一格移　Esc 退出");

impl Tool for Picker {
    fn input(&mut self, at: POINT, input: Input, shot: &Shot, window: HWND) -> Next {
        self.at = at;
        match input {
            Input::Press => self.pressed = true,
            // Done only when the button is up, or the window below would get that.
            Input::Release if self.pressed => {}
            Input::Enter => {}
            Input::Wheel(closer) => self.lens.zoom(closer),
            _ => return Next::Stay,
        }
        if matches!(input, Input::Release | Input::Enter) {
            let color = shot.image.color(at);
            self.picked = Some(Picked {
                color,
                at: shot.outside(at),
                copied: system::copy(window, &hex(color)),
            });
            return Next::Done;
        }
        Next::Stay
    }

    fn areas(&self, shot: &Shot) -> Vec<RECT> {
        vec![self.lens.area(self.at, shot), HINT.area(self.at, shot)]
    }

    fn draw(&self, canvas: &mut Canvas, shot: &Shot) {
        canvas.copy(&shot.image, canvas.clipped());
        HINT.draw(canvas, shot, self.at);
        self.lens.draw(canvas, shot, self.at, Line::Color);
    }
}

fn parts(color: Color) -> (u32, u32, u32) {
    (color >> 16 & 255, color >> 8 & 255, color & 255)
}

/// Hue in degrees, saturation and lightness in percent.
fn hsl(color: Color) -> (u32, u32, u32) {
    let (r, g, b) = parts(color);
    let [r, g, b] = [r, g, b].map(|part| part as f32 / 255.0);
    let (most, least) = (r.max(g).max(b), r.min(g).min(b));
    let (range, light) = (most - least, (most + least) / 2.0);
    if range == 0.0 {
        return (0, 0, (light * 100.0).round() as u32);
    }
    let strong = range / (1.0 - (2.0 * light - 1.0).abs());
    let turn = if most == r {
        ((g - b) / range).rem_euclid(6.0)
    } else if most == g {
        (b - r) / range + 2.0
    } else {
        (r - g) / range + 4.0
    };
    (
        (turn * 60.0).round() as u32 % 360,
        (strong * 100.0).round() as u32,
        (light * 100.0).round() as u32,
    )
}

/// The way that is copied at once.
fn hex(color: Color) -> String {
    format!("#{color:06X}")
}

/// The other ways.
pub fn others(color: Color) -> Vec<(&'static str, String)> {
    let (r, g, b) = parts(color);
    let (h, s, l) = hsl(color);
    vec![
        ("ARGB", format!("#FF{color:06X}")),
        ("Compose", format!("Color(0xFF{color:06X})")),
        ("RGB", format!("rgb({r}, {g}, {b})")),
        ("HSL", format!("hsl({h}, {s}%, {l}%)")),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shot::example;

    #[test]
    fn a_colour_is_written_in_every_way() {
        assert_eq!(hex(0x0A0B0C), "#0A0B0C");
        let written: Vec<String> = others(0xFF6B35).into_iter().map(|(_, way)| way).collect();
        assert_eq!(
            written,
            [
                "#FFFF6B35",
                "Color(0xFFFF6B35)",
                "rgb(255, 107, 53)",
                "hsl(16, 100%, 60%)"
            ]
        );
        for (color, expected) in [
            (0x000000, (0, 0, 0)),
            (0xFFFFFF, (0, 0, 100)),
            (0x808080, (0, 0, 50)),
            (0x00FF00, (120, 100, 50)),
            (0x2563EB, (221, 83, 53)),
            (0xFF0080, (330, 100, 50)),
            (0xFF0001, (0, 100, 50)),
        ] {
            assert_eq!(hsl(color), expected, "{color:06x}");
        }
    }

    #[test]
    fn a_click_takes_the_point_under_the_cursor() {
        let mut shot = example(&[(area(0, 0, 1000, 600), 1.0)]);
        shot.image.fill(area(0, 0, 1000, 600), 0xE8EEF9);
        shot.image.fill(area(500, 300, 200, 90), 0x2563EB);
        let mut picker = Picker::default();
        let window = std::ptr::null_mut();
        let at = POINT { x: 500, y: 300 };
        // The button was pressed before the tool came up: that is not a click in it.
        assert_eq!(picker.input(at, Input::Release, &shot, window), Next::Stay);
        assert_eq!(picker.input(at, Input::Move, &shot, window), Next::Stay);
        let mut canvas = Canvas::new(1000, 600).unwrap();
        picker.draw(&mut canvas, &shot);
        save(&canvas, "color");
        assert_eq!(picker.input(at, Input::Press, &shot, window), Next::Stay);
        assert_eq!(picker.input(at, Input::Release, &shot, window), Next::Done);
        assert_eq!(picker.picked.unwrap().color, 0x2563EB);
        assert_eq!(system::COPIED.take(), "#2563EB");
    }
}
