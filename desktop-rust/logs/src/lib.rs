//! In-process engines shared by the network, Bluetooth, timeline and conversation windows.
//! The adapter passes UTF-16 buffers with explicit lengths, including embedded NULs.

use std::{panic::catch_unwind, ptr, slice};

mod bluetooth;
pub mod chat;
mod logcat;
mod network;

// Keep the numeric ABI in sync with RustLogs.cs.txt.
fn dispatch(operation: i32, text: &str) -> Option<String> {
    match operation {
        1 => logcat::network_line(text),
        2 => network::parse_box(text),
        3 => bluetooth::inspect_frame(text),
        4 => logcat::ble_line(text),
        5 => bluetooth::event(text),
        6 => Some(logcat::route(text).to_string()),
        7 => chat::transcript(text),
        _ => None,
    }
}

/// # Safety
/// The caller owns a readable input of length UTF-16 code units and a writable
/// output length. Free the returned allocation once using desktop_logs_free.
#[no_mangle]
pub unsafe extern "C" fn desktop_logs_call(
    operation: i32,
    input: *const u16,
    length: i32,
    output_len: *mut i32,
) -> *mut u16 {
    if input.is_null() || length < 0 || output_len.is_null() {
        return ptr::null_mut();
    }
    unsafe { *output_len = 0 };
    let result = catch_unwind(|| {
        let input = unsafe { slice::from_raw_parts(input, length as usize) };
        let text = String::from_utf16(input).ok()?;
        let response = dispatch(operation, &text)?;
        Some(
            response
                .encode_utf16()
                .collect::<Vec<_>>()
                .into_boxed_slice(),
        )
    });
    match result {
        Ok(Some(data)) if data.len() <= i32::MAX as usize => {
            unsafe { *output_len = data.len() as i32 };
            Box::into_raw(data) as *mut u16
        }
        _ => ptr::null_mut(),
    }
}

/// # Safety
/// Pass the original pointer and length produced by desktop_logs_call.
#[no_mangle]
pub unsafe extern "C" fn desktop_logs_free(data: *mut u16, length: i32) {
    if !data.is_null() && length >= 0 {
        let buffer = ptr::slice_from_raw_parts_mut(data, length as usize);
        unsafe { drop(Box::from_raw(buffer)) };
    }
}

/// # Safety
/// Input arrays must each contain count entries. The output array is writable
/// for count indices, disjoint from the input arrays.
#[no_mangle]
pub unsafe extern "C" fn desktop_logs_order(
    times: *const i64,
    arrivals: *const i64,
    order: *mut i32,
    count: i32,
) -> i32 {
    if count < 0 || times.is_null() || arrivals.is_null() || order.is_null() {
        return 0;
    }
    let times = unsafe { slice::from_raw_parts(times, count as usize) };
    let arrivals = unsafe { slice::from_raw_parts(arrivals, count as usize) };
    let order = unsafe { slice::from_raw_parts_mut(order, count as usize) };
    for (i, dest) in order.iter_mut().enumerate() {
        *dest = i as i32;
    }
    order.sort_unstable_by_key(|&i| (times[i as usize], arrivals[i as usize], i));
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chronological_then_arrival_order() {
        let times = [42, 0, 1, 42];
        let arrivals = [4, 3, 1, 2];
        let mut indices = [0; 4];
        unsafe {
            assert_eq!(
                desktop_logs_order(times.as_ptr(), arrivals.as_ptr(), indices.as_mut_ptr(), 4,),
                1
            );
        }
        assert_eq!(indices, [1, 2, 3, 0]);
    }

    #[test]
    fn ffi_keeps_unicode_and_embedded_nul() {
        let line = "D/Test( 12): 测试🦀\0end";
        let data: Vec<u16> = line.encode_utf16().collect();
        let mut length = 0;
        unsafe {
            let result = desktop_logs_call(1, data.as_ptr(), data.len() as i32, &mut length);
            assert!(!result.is_null());
            let text = String::from_utf16(slice::from_raw_parts(result, length as usize)).unwrap();
            desktop_logs_free(result, length);
            assert!(text.ends_with("测试🦀\0end"));
        }
    }
}
