use std::{
    mem::size_of,
    ptr::{copy_nonoverlapping, null_mut},
};
use windows_sys::Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*};

const DATA: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/toolbar.bgra"));
/// The card for a window of the small button, the green point on that button, and where the pictures of its tools begin.
pub const OPENING: usize = 59;
pub const OPEN: usize = 60;
pub const ASSISTANT: usize = 61;
pub const TOOLS: usize = 62;

#[derive(Clone, Copy)]
pub struct Sprite {
    pub width: i32,
    pub height: i32,
    pixels: &'static [u8],
}

pub fn sprites() -> Vec<Sprite> {
    let mut input = DATA;
    let mut images = Vec::new();
    while !input.is_empty() {
        let width = u16::from_le_bytes([input[0], input[1]]) as i32;
        let height = u16::from_le_bytes([input[2], input[3]]) as i32;
        let (pixels, rest) = input[4..].split_at((4 * width * height) as usize);
        images.push(Sprite {
            width,
            height,
            pixels,
        });
        input = rest;
    }
    assert!(images.len() > TOOLS);
    images
}

impl Sprite {
    pub fn picture(self) -> Picture {
        Picture {
            width: self.width,
            height: self.height,
            pixels: self.pixels.to_vec(),
        }
    }

    pub fn paint(self, window: HWND, point: POINT, spinner: Option<Sprite>) -> bool {
        let mut picture = self.picture();
        if let Some(ring) = spinner {
            picture.add(ring, 21, 19);
        }
        picture.show(window, point)
    }
}

/// Sprites put together. Both the original GDI+ surfaces and UpdateLayeredWindow use premultiplied BGRA.
pub struct Picture {
    width: i32,
    height: i32,
    pixels: Vec<u8>,
}

impl Picture {
    /// Lays a grey over what is there, as strong as `alpha`.
    pub fn veil(&mut self, grey: u32, alpha: u32) {
        for point in self.pixels.as_chunks_mut::<4>().0 {
            let [colours @ .., cover] = point;
            for colour in colours {
                let veil = grey * alpha * u32::from(*cover) / 255;
                *colour = ((u32::from(*colour) * (255 - alpha) + veil) / 255) as u8;
            }
        }
    }

    /// Puts a sprite on top; one that would stick out is left away.
    pub fn add(&mut self, top: Sprite, x: i32, y: i32) {
        if x + top.width > self.width || y + top.height > self.height {
            return;
        }
        let lines = top.pixels.chunks_exact(4 * top.width as usize);
        for (row, line) in lines.enumerate() {
            let start = 4 * ((y as usize + row) * self.width as usize + x as usize);
            let under = self.pixels[start..start + line.len()]
                .as_chunks_mut::<4>()
                .0;
            for (under, over) in under.iter_mut().zip(line.as_chunks::<4>().0) {
                let left = 255 - u32::from(over[3]);
                for (under, over) in under.iter_mut().zip(over) {
                    *under = over + (u32::from(*under) * left / 255) as u8;
                }
            }
        }
    }

    pub fn show(&self, window: HWND, point: POINT) -> bool {
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return false;
            }
            let mut pixels = null_mut();
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: self.width,
                    biHeight: -self.height,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    ..Default::default()
                },
                ..Default::default()
            };
            let dib = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut pixels, null_mut(), 0);
            if dib.is_null() {
                DeleteDC(dc);
                return false;
            }
            copy_nonoverlapping(self.pixels.as_ptr(), pixels.cast(), self.pixels.len());
            let prev = SelectObject(dc, dib);
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let size = SIZE {
                cx: self.width,
                cy: self.height,
            };
            let ok = UpdateLayeredWindow(
                window,
                null_mut(),
                &point,
                &size,
                dc,
                &POINT::default(),
                0,
                &blend,
                ULW_ALPHA,
            );
            SelectObject(dc, prev);
            DeleteObject(dib);
            DeleteDC(dc);
            ok != 0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn original_frames_and_alpha() {
        let s = sprites();
        assert!(s[..9].iter().all(|i| (i.width, i.height) == (248, 68)));
        assert!(s[9..14].iter().all(|i| i.height == 60 && i.width > 80));
        assert!(s[14..OPENING]
            .iter()
            .all(|i| (i.width, i.height) == (22, 22)));
        assert!(s[OPENING].height == 60 && s[OPENING].width > 80);
        assert_eq!((s[OPEN].width, s[OPEN].height), (14, 14));
        for (i, tool) in s.iter().enumerate().skip(TOOLS) {
            assert_eq!((tool.width, tool.height), (44, 44));
            // Its own picture, or its own colours: the pages of the phone window share a sign with a tool here and there.
            assert!(s[TOOLS..i].iter().all(|other| other.pixels != tool.pixels));
        }
        assert_ne!(s[14].pixels, s[15].pixels);
        for i in 0..4 {
            assert_ne!(s[0].pixels, s[1 + i].pixels);
            assert_ne!(s[1 + i].pixels, s[5 + i].pixels);
        }
        for image in s {
            assert!(image
                .pixels
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| p[..3].iter().all(|&b| b <= p[3])));
        }
    }
    #[test]
    fn pictures_are_put_together() {
        let s = sprites();
        let at = |picture: &Picture, x: usize, y: usize| {
            let start = 4 * (y * picture.width as usize + x);
            <[u8; 4]>::try_from(&picture.pixels[start..start + 4]).unwrap()
        };
        let plain = s[TOOLS].picture();
        let mut picture = s[TOOLS].picture();
        picture.add(s[OPEN], 29, 0);
        // The middle of the green point, its clear corner, and a place beside it.
        assert_eq!(at(&picture, 36, 7), [74, 163, 22, 255]);
        assert_eq!(at(&picture, 29, 0), at(&plain, 29, 0));
        assert_eq!(at(&picture, 20, 20), at(&plain, 20, 20));
        // Lighter and darker, but as clear as before.
        for (grey, alpha) in [(255, 38), (0, 46)] {
            let mut veiled = s[TOOLS].picture();
            veiled.veil(grey, alpha);
            assert_eq!(at(&veiled, 0, 0), [0; 4]);
            let (new, old) = (at(&veiled, 10, 30), at(&plain, 10, 30));
            assert_eq!(new[3], old[3]);
            assert!(new[..3].iter().zip(&old).all(|(new, old)| match grey {
                0 => new < old,
                _ => new > old,
            }));
        }
        // What would stick out is left away.
        picture = s[TOOLS].picture();
        picture.add(s[OPEN], 31, 0);
        assert_eq!(picture.pixels, plain.pixels);
    }
}
