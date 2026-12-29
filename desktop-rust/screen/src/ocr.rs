//! Reading the text in a picture with what Windows brings for it (Windows.Media.Ocr). windows-sys has no bindings for
//! that part of Windows, so the few functions that are needed are taken from the objects' tables by their place.

use std::{
    ffi::c_void,
    mem::transmute_copy,
    ptr::null_mut,
    slice, thread,
    time::{Duration, Instant},
};
use windows_sys::core::{GUID, HRESULT};

type Raw = *mut c_void;

windows_link::link!("combase.dll" "system" fn RoInitialize(kind: i32) -> HRESULT);
windows_link::link!("combase.dll" "system" fn RoUninitialize());
windows_link::link!("combase.dll" "system" fn RoGetActivationFactory(class: Raw, id: *const GUID, factory: *mut Raw) -> HRESULT);
windows_link::link!("combase.dll" "system" fn WindowsCreateString(text: *const u16, length: u32, string: *mut Raw) -> HRESULT);
windows_link::link!("combase.dll" "system" fn WindowsDeleteString(string: Raw) -> HRESULT);
windows_link::link!("combase.dll" "system" fn WindowsGetStringRawBuffer(string: Raw, length: *mut u32) -> *const u16);

const OCR_ENGINES: GUID = GUID::from_u128(0x5bffa85a_3384_3540_9940_699120d428a8);
const LANGUAGES: GUID = GUID::from_u128(0x9b0252ac_0c27_44f8_b792_9793fb66c63e);
const BITMAPS: GUID = GUID::from_u128(0xdf0385db_672f_4a9d_806e_c2442f343e86);
const BUFFERS: GUID = GUID::from_u128(0x71af914d_c10f_484b_bc50_14bc623b3a27);
const BUFFER_BYTES: GUID = GUID::from_u128(0x905a0fef_bc53_11df_8c49_001e4fc686da);
const ASYNC_INFO: GUID = GUID::from_u128(0x00000036_0000_0000_c000_000000000046);
const BGRA: i32 = 87;

/// An object of Windows, given back when it goes out of use.
pub struct Object(pub Raw);

impl Drop for Object {
    fn drop(&mut self) {
        unsafe { self.function::<unsafe extern "system" fn(Raw) -> u32>(2)(self.0) };
    }
}

impl Object {
    /// The function at a place in the object's table; `F` has to be its real type.
    unsafe fn function<F>(&self, place: usize) -> F {
        let table = *(self.0 as *const *const Raw);
        transmute_copy(&*table.add(place))
    }

    unsafe fn as_kind(&self, id: &GUID) -> Result<Self, HRESULT> {
        type Query = unsafe extern "system" fn(Raw, *const GUID, *mut Raw) -> HRESULT;
        let mut found = null_mut();
        let code = self.function::<Query>(0)(self.0, id, &mut found);
        object(code, found)
    }

    /// A function without anything to give it that answers with an object.
    unsafe fn object(&self, place: usize) -> Result<Self, HRESULT> {
        object_from(|out| {
            self.function::<unsafe extern "system" fn(Raw, *mut Raw) -> HRESULT>(place)(self.0, out)
        })
    }

    unsafe fn number(&self, place: usize) -> Result<u32, HRESULT> {
        let mut value = 0;
        let read = self.function::<unsafe extern "system" fn(Raw, *mut u32) -> HRESULT>(place);
        check(read(self.0, &mut value))?;
        Ok(value)
    }

    unsafe fn text(&self, place: usize) -> Result<String, HRESULT> {
        let mut value = null_mut();
        let read = self.function::<unsafe extern "system" fn(Raw, *mut Raw) -> HRESULT>(place);
        check(read(self.0, &mut value))?;
        let mut length = 0;
        let units = WindowsGetStringRawBuffer(value, &mut length);
        let text = if length == 0 {
            String::new()
        } else {
            String::from_utf16_lossy(slice::from_raw_parts(units, length as usize))
        };
        WindowsDeleteString(value);
        Ok(text)
    }

    /// The things in a list.
    unsafe fn list(&self) -> Result<Vec<Self>, HRESULT> {
        type At = unsafe extern "system" fn(Raw, u32, *mut Raw) -> HRESULT;
        let count = self.number(7)?;
        let at = self.function::<At>(6);
        (0..count)
            .map(|index| object_from(|out| at(self.0, index, out)))
            .collect()
    }
}

fn check(code: HRESULT) -> Result<(), HRESULT> {
    if code < 0 {
        Err(code)
    } else {
        Ok(())
    }
}

fn object(code: HRESULT, raw: Raw) -> Result<Object, HRESULT> {
    check(code)?;
    if raw.is_null() {
        return Err(0);
    }
    Ok(Object(raw))
}

fn object_from(make: impl FnOnce(*mut Raw) -> HRESULT) -> Result<Object, HRESULT> {
    let mut raw = null_mut();
    let code = make(&mut raw);
    object(code, raw)
}

struct Name(Raw);

impl Name {
    fn new(text: &str) -> Self {
        let units: Vec<u16> = text.encode_utf16().collect();
        let mut raw = null_mut();
        unsafe { WindowsCreateString(units.as_ptr(), units.len() as u32, &mut raw) };
        Self(raw)
    }
}

impl Drop for Name {
    fn drop(&mut self) {
        unsafe { WindowsDeleteString(self.0) };
    }
}

unsafe fn factory(class: &str, id: &GUID) -> Result<Object, HRESULT> {
    let class = Name::new(class);
    object_from(|out| RoGetActivationFactory(class.0, id, out))
}

/// One word and where it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

/// The engine for a language, or the one for the languages of the user.
unsafe fn engine(language: Option<&str>) -> Result<Object, HRESULT> {
    type For = unsafe extern "system" fn(Raw, Raw, *mut Raw) -> HRESULT;
    let engines = factory("Windows.Media.Ocr.OcrEngine", &OCR_ENGINES)?;
    let Some(language) = language else {
        return engines.object(10);
    };
    let name = Name::new(language);
    let languages = factory("Windows.Globalization.Language", &LANGUAGES)?;
    let language = object_from(|out| languages.function::<For>(6)(languages.0, name.0, out))?;
    object_from(|out| engines.function::<For>(9)(engines.0, language.0, out))
}

unsafe fn bitmap(points: &[u32], width: i32, height: i32) -> Result<Object, HRESULT> {
    type Make = unsafe extern "system" fn(Raw, u32, *mut Raw) -> HRESULT;
    type SetLength = unsafe extern "system" fn(Raw, u32) -> HRESULT;
    type Bytes = unsafe extern "system" fn(Raw, *mut *mut u8) -> HRESULT;
    type Copy = unsafe extern "system" fn(Raw, Raw, i32, i32, i32, *mut Raw) -> HRESULT;
    let size = points.len() as u32 * 4;
    let buffers = factory("Windows.Storage.Streams.Buffer", &BUFFERS)?;
    let buffer = object_from(|out| buffers.function::<Make>(6)(buffers.0, size, out))?;
    check(buffer.function::<SetLength>(8)(buffer.0, size))?;
    let bytes = buffer.as_kind(&BUFFER_BYTES)?;
    let mut place = null_mut();
    check(bytes.function::<Bytes>(3)(bytes.0, &mut place))?;
    place.copy_from_nonoverlapping(points.as_ptr().cast(), size as usize);
    let bitmaps = factory("Windows.Graphics.Imaging.SoftwareBitmap", &BITMAPS)?;
    object_from(|out| bitmaps.function::<Copy>(9)(bitmaps.0, buffer.0, BGRA, width, height, out))
}

unsafe fn recognize(engine: &Object, bitmap: &Object) -> Result<Vec<Vec<Word>>, HRESULT> {
    type Recognize = unsafe extern "system" fn(Raw, Raw, *mut Raw) -> HRESULT;
    type Area = unsafe extern "system" fn(Raw, *mut [f32; 4]) -> HRESULT;
    let work = object_from(|out| engine.function::<Recognize>(6)(engine.0, bitmap.0, out))?;
    let info = work.as_kind(&ASYNC_INFO)?;
    let began = Instant::now();
    // 0 while it runs, 1 when it is done.
    while info.number(7)? == 0 {
        if began.elapsed() > Duration::from_secs(20) {
            return Err(0);
        }
        thread::sleep(Duration::from_millis(5));
    }
    let result = work.object(8)?;
    let mut lines = Vec::new();
    for line in result.object(6)?.list()? {
        let mut words = Vec::new();
        for word in line.object(6)?.list()? {
            let mut place = [0f32; 4];
            check(word.function::<Area>(6)(word.0, &mut place))?;
            let [left, top, width, height] = place;
            words.push(Word {
                text: word.text(7)?,
                left,
                top,
                width,
                height,
            });
        }
        lines.push(words);
    }
    Ok(lines)
}

/// The lines of a picture, in a language or in those of the user. An error of 0 means that Windows has no recognition
/// for it.
pub fn lines(
    points: &[u32],
    width: i32,
    height: i32,
    language: Option<&str>,
) -> Result<Vec<Vec<Word>>, HRESULT> {
    unsafe {
        let started = RoInitialize(1) >= 0;
        let result =
            engine(language).and_then(|engine| recognize(&engine, &bitmap(points, width, height)?));
        if started {
            RoUninitialize();
        }
        result
    }
}
