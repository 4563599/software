//! A picture of all screens, taken before a tool covers them.

use std::{mem::size_of, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{HiDpi::*, WindowsAndMessaging::*},
};

use crate::{
    canvas::{area, height, width, within, Canvas},
    system,
};

#[derive(Clone, Copy)]
pub struct Screen {
    pub area: RECT,
    /// Without the taskbar.
    pub work: RECT,
    /// 1.25 for a screen that Windows shows at 125 %.
    pub scale: f32,
}

fn moved(part: RECT, by: POINT) -> RECT {
    area(part.left - by.x, part.top - by.y, width(part), height(part))
}

unsafe extern "system" fn add(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> i32 {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let (mut dpi, mut same) = (96, 96);
    if GetMonitorInfoW(monitor, &mut info) != 0 {
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
        (*(list as *mut Vec<Screen>)).push(Screen {
            area: info.rcMonitor,
            work: info.rcWork,
            scale: dpi as f32 / 96.0,
        });
    }
    1
}

pub fn screens() -> Vec<Screen> {
    let mut list: Vec<Screen> = Vec::new();
    unsafe {
        let list = &mut list as *mut Vec<Screen>;
        EnumDisplayMonitors(null_mut(), null_mut(), Some(add), list as LPARAM);
    }
    if list.is_empty() {
        let whole = area(0, 0, 1024, 768);
        list.push(Screen {
            area: whole,
            work: whole,
            scale: 1.0,
        });
    }
    list
}

/// The screen a place is on, or the nearest to it.
pub fn nearest(screens: &[Screen], at: POINT) -> Screen {
    let away = |screen: &&Screen| {
        let part = screen.area;
        let x = (part.left - at.x).max(at.x - part.right + 1).max(0) as i64;
        let y = (part.top - at.y).max(at.y - part.bottom + 1).max(0) as i64;
        x * x + y * y
    };
    *screens.iter().min_by_key(away).unwrap()
}

/// Everything in it is counted from the top left corner of the picture.
pub struct Shot {
    pub image: Canvas,
    /// Where that corner is on the screens.
    pub origin: POINT,
    pub screens: Vec<Screen>,
}

/// The area that all screens are in.
pub fn everything() -> RECT {
    unsafe {
        area(
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    }
}

impl Shot {
    pub fn take() -> Option<Self> {
        let all = everything();
        let image = Canvas::new(width(all), height(all))?;
        let done = match system::test_folder() {
            Some(folder) => image.load(&folder.join("screen.bmp")),
            None => unsafe {
                let screen = GetDC(null_mut());
                let done = BitBlt(
                    image.dc,
                    0,
                    0,
                    image.width,
                    image.height,
                    screen,
                    all.left,
                    all.top,
                    SRCCOPY,
                );
                ReleaseDC(null_mut(), screen);
                done != 0
            },
        };
        if !done {
            return None;
        }
        let origin = POINT {
            x: all.left,
            y: all.top,
        };
        let screens = screens()
            .into_iter()
            .map(|screen| Screen {
                area: moved(screen.area, origin),
                work: moved(screen.work, origin),
                scale: screen.scale,
            })
            .collect();
        Some(Self {
            image,
            origin,
            screens,
        })
    }

    pub fn screen(&self, at: POINT) -> Screen {
        nearest(&self.screens, at)
    }

    /// A place in the picture as one on the screens.
    pub fn outside(&self, at: POINT) -> POINT {
        POINT {
            x: at.x + self.origin.x,
            y: at.y + self.origin.y,
        }
    }

    /// The nearest place that is on the picture.
    pub fn clamp(&self, at: POINT) -> POINT {
        let on = self.screens.iter().any(|screen| within(screen.area, at));
        let part = if on {
            self.image.whole()
        } else {
            self.screen(at).area
        };
        POINT {
            x: at.x.clamp(part.left, part.right - 1),
            y: at.y.clamp(part.top, part.bottom - 1),
        }
    }
}

#[cfg(test)]
pub fn example(screens: &[(RECT, f32)]) -> Shot {
    let right = screens.iter().map(|(part, _)| part.right).max().unwrap();
    let bottom = screens.iter().map(|(part, _)| part.bottom).max().unwrap();
    Shot {
        image: Canvas::new(right, bottom).unwrap(),
        origin: POINT::default(),
        screens: screens
            .iter()
            .map(|&(area, scale)| Screen {
                area,
                work: area,
                scale,
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_belongs_to_its_screen_or_the_nearest() {
        // The second screen is lower, so the picture has a part that no screen shows.
        let shot = example(&[(area(0, 0, 100, 80), 1.0), (area(100, 20, 60, 40), 1.25)]);
        assert_eq!(shot.screen(POINT { x: 99, y: 5 }).scale, 1.0);
        assert_eq!(shot.screen(POINT { x: 100, y: 25 }).scale, 1.25);
        assert_eq!(shot.screen(POINT { x: 150, y: 5 }).scale, 1.25);
        let at = |x, y| {
            let at = shot.clamp(POINT { x, y });
            (at.x, at.y)
        };
        assert_eq!(at(150, 5), (150, 20));
        assert_eq!(at(-4, 200), (0, 79));
        assert_eq!(at(50, 50), (50, 50));
    }
}
