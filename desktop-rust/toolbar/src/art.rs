use std::{
    mem::size_of,
    ptr::{copy_nonoverlapping, null_mut},
};
use windows_sys::Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*};

const DATA: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/toolbar.bgra"));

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
    assert_eq!(images.len(), 59);
    images
}

impl Sprite {
    // Both the original GDI+ surfaces and UpdateLayeredWindow use premultiplied BGRA.
    pub fn paint(self, window: HWND, point: POINT, spinner: Option<Sprite>) -> bool {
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
            let pixels = pixels.cast::<u8>();
            copy_nonoverlapping(self.pixels.as_ptr(), pixels, self.pixels.len());
            if let Some(ring) =
                spinner.filter(|s| self.width >= 21 + s.width && self.height >= 19 + s.height)
            {
                for (i, row) in ring
                    .pixels
                    .chunks_exact(ring.width as usize * 4)
                    .enumerate()
                {
                    let offset = ((19 + i) * self.width as usize + 21) * 4;
                    copy_nonoverlapping(row.as_ptr(), pixels.add(offset), row.len());
                }
            }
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
        assert!(s[14..].iter().all(|i| (i.width, i.height) == (22, 22)));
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
}
