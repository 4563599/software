//! A picture for other programs: on the clipboard, or in a file whose place the user chooses.

use std::{
    ffi::OsString,
    fs, io,
    mem::size_of,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    slice,
};
use windows_sys::{
    core::{w, GUID},
    Win32::{
        Foundation::*,
        Graphics::{Gdi::*, GdiPlus::*},
        System::{
            Com::{StructuredStorage::*, *},
            DataExchange::RegisterClipboardFormatW,
            Memory::*,
            SystemInformation::GetLocalTime,
        },
        UI::{Controls::Dialogs::*, Shell::*},
    },
};

use crate::{canvas::Canvas, ocr::Object, system};

/// A bitmap on the clipboard, which every program understands.
const DIB: u32 = 8;
const RGB24: i32 = 0x0002_1808;
const PNG: GUID = GUID::from_u128(0x557cf406_1a04_11d3_9a73_0000f81ef32e);

/// The points as Windows stores them: three bytes each, row by row from the bottom, every row filled up to four.
fn rows(canvas: &Canvas) -> (Vec<u8>, usize) {
    let row = (canvas.width as usize * 3).next_multiple_of(4);
    let mut bytes = Vec::with_capacity(row * canvas.height as usize);
    for line in canvas.points().rchunks_exact(canvas.width as usize) {
        for point in line {
            bytes.extend(&point.to_le_bytes()[..3]);
        }
        bytes.resize(bytes.len().next_multiple_of(row), 0);
    }
    (bytes, row)
}

fn bitmap(canvas: &Canvas) -> Vec<u8> {
    let (rows, _) = rows(canvas);
    let head = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: canvas.width,
        biHeight: canvas.height,
        biPlanes: 1,
        biBitCount: 24,
        biCompression: BI_RGB,
        biSizeImage: rows.len() as u32,
        ..Default::default()
    };
    let head = (&raw const head).cast::<u8>();
    let mut bytes = unsafe { slice::from_raw_parts(head, size_of::<BITMAPINFOHEADER>()) }.to_vec();
    bytes.extend(rows);
    bytes
}

fn png(canvas: &Canvas) -> Option<Vec<u8>> {
    let (rows, row) = rows(canvas);
    let input = GdiplusStartupInput {
        GdiplusVersion: 1,
        ..Default::default()
    };
    unsafe {
        let mut token = 0;
        if GdiplusStartup(&mut token, &input, null_mut()) != Ok {
            return None;
        }
        let mut image = null_mut();
        // The first row of the picture is the last one of the bytes.
        let first = rows.as_ptr().add(rows.len() - row);
        let (width, height, step) = (canvas.width, canvas.height, -(row as i32));
        let made = GdipCreateBitmapFromScan0(width, height, step, RGB24, first, &mut image) == Ok;
        let bytes = made.then(|| stored(image.cast())).flatten();
        if made {
            GdipDisposeImage(image.cast());
        }
        GdiplusShutdown(token);
        bytes
    }
}

unsafe fn stored(image: *mut GpImage) -> Option<Vec<u8>> {
    let mut stream = null_mut();
    if CreateStreamOnHGlobal(null_mut(), 1, &mut stream) < 0 {
        return None;
    }
    let stream = Object(stream);
    let mut memory = null_mut();
    if GdipSaveImageToStream(image, stream.0, &PNG, null()) != Ok
        || GetHGlobalFromStream(stream.0, &mut memory) < 0
    {
        return None;
    }
    let place = GlobalLock(memory).cast::<u8>();
    if place.is_null() {
        return None;
    }
    let bytes = slice::from_raw_parts(place, GlobalSize(memory));
    // The memory may be longer than the picture, which ends with this and a checksum.
    let end = bytes.windows(4).rposition(|part| part == b"IEND");
    let bytes = end.and_then(|end| bytes.get(..end + 8)).map(<[u8]>::to_vec);
    GlobalUnlock(memory);
    bytes
}

/// Puts it on the clipboard. Browsers and chats take the PNG, older programs the bitmap.
pub fn copy(owner: HWND, canvas: &Canvas) -> bool {
    let (bitmap, png) = (bitmap(canvas), png(canvas));
    let mut formats = vec![(DIB, bitmap)];
    if let Some(png) = png {
        let format = unsafe { RegisterClipboardFormatW(w!("PNG")) };
        formats.push((format, png));
    }
    if cfg!(test) {
        system::COPIED.set(format!("{} × {}", canvas.width, canvas.height));
        return true;
    }
    if let Some(folder) = system::test_folder() {
        let (bitmap, png) = (&formats[0].1, formats.get(1).map(|(_, png)| png));
        let kept = fs::write(folder.join("copied.dib"), bitmap);
        return kept.is_ok()
            && png.is_some_and(|png| fs::write(folder.join("copied.png"), png).is_ok());
    }
    system::put(owner, &formats)
}

pub fn write(canvas: &Canvas, path: &Path) -> io::Result<()> {
    let png = png(canvas).ok_or_else(|| io::Error::other("GDI+"))?;
    fs::write(path, png)
}

/// Such as “截屏 2026-12-29 101500”.
fn name() -> String {
    let mut now = SYSTEMTIME::default();
    unsafe { GetLocalTime(&mut now) };
    format!(
        "截屏 {}-{:02}-{:02} {:02}{:02}{:02}",
        now.wYear, now.wMonth, now.wDay, now.wHour, now.wMinute, now.wSecond
    )
}

/// The user's folder for pictures, wherever it is.
fn pictures() -> Vec<u16> {
    unsafe {
        let mut path = null_mut();
        let code = SHGetKnownFolderPath(&FOLDERID_Pictures, 0, null_mut(), &mut path);
        let mut folder = Vec::new();
        if code >= 0 {
            let length = (0..).take_while(|&place| *path.add(place) != 0).count();
            folder.extend(slice::from_raw_parts(path, length));
        }
        CoTaskMemFree(path.cast());
        folder.push(0);
        folder
    }
}

/// Asks where to save. None when the user has thought better of it.
pub fn ask(owner: HWND) -> Option<PathBuf> {
    if let Some(folder) = system::test_folder() {
        return Some(folder.join("saved.png"));
    }
    let mut path = system::wide(&name());
    path.resize(4096, 0);
    let folder = pictures();
    let mut question = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: w!("PNG 图片\0*.png\0"),
        lpstrFile: path.as_mut_ptr(),
        nMaxFile: path.len() as u32,
        // Only the first time: after that Windows begins where the last one was saved.
        lpstrInitialDir: folder.as_ptr(),
        lpstrTitle: w!("保存截屏"),
        lpstrDefExt: w!("png"),
        Flags: OFN_EXPLORER
            | OFN_HIDEREADONLY
            | OFN_NOCHANGEDIR
            | OFN_OVERWRITEPROMPT
            | OFN_PATHMUSTEXIST,
        ..Default::default()
    };
    unsafe {
        CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
        if GetSaveFileNameW(&mut question) == 0 {
            return None;
        }
    }
    let end = path.iter().position(|&unit| unit == 0)?;
    Some(OsString::from_wide(&path[..end]).into())
}

/// Shows a file in its folder.
pub fn reveal(path: &Path) {
    let words = system::wide(&format!("/select,\"{}\"", path.display()));
    unsafe {
        ShellExecuteW(
            null_mut(),
            w!("open"),
            w!("explorer.exe"),
            words.as_ptr(),
            null(),
            1,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::area;

    /// Red, green, blue on top; white, black, grey below. Rows of three points have to be filled up.
    fn colours() -> Canvas {
        let mut canvas = Canvas::new(3, 2).unwrap();
        for (index, color) in [0xFF0000, 0x00FF00, 0x0000FF, 0xFFFFFF, 0, 0x808080]
            .into_iter()
            .enumerate()
        {
            canvas.fill(area(index as i32 % 3, index as i32 / 3, 1, 1), color);
        }
        canvas
    }

    #[test]
    fn a_bitmap_begins_at_the_bottom() {
        let bytes = bitmap(&colours());
        assert_eq!(bytes.len(), 40 + 2 * 12);
        assert_eq!(
            bytes[40..52],
            [255, 255, 255, 0, 0, 0, 128, 128, 128, 0, 0, 0]
        );
        assert_eq!(bytes[52..], [0, 0, 255, 0, 255, 0, 255, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn a_png_can_be_read_again() {
        let canvas = colours();
        let bytes = png(&canvas).unwrap();
        assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert_eq!(bytes[bytes.len() - 8..bytes.len() - 4], *b"IEND");
        let input = GdiplusStartupInput {
            GdiplusVersion: 1,
            ..Default::default()
        };
        unsafe {
            let mut token = 0;
            assert_eq!(GdiplusStartup(&mut token, &input, null_mut()), Ok);
            let stream = Object(SHCreateMemStream(bytes.as_ptr(), bytes.len() as u32));
            let mut image = null_mut();
            assert_eq!(GdipCreateBitmapFromStream(stream.0, &mut image), Ok);
            for (index, point) in canvas.points().iter().enumerate() {
                let mut color = 0;
                GdipBitmapGetPixel(image, index as i32 % 3, index as i32 / 3, &mut color);
                assert_eq!(color, *point, "{index}");
            }
            GdipDisposeImage(image.cast());
            GdiplusShutdown(token);
        }
    }

    #[test]
    fn a_file_gets_the_time_as_its_name() {
        let name = name();
        assert!(
            name.starts_with("截屏 20") && name.chars().count() == 20,
            "{name}"
        );
        assert!(!name.contains([':', '/', '\\']));
        assert!(pictures().len() > 4);
    }
}
