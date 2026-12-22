use std::fs::OpenOptions;
use std::io;
use std::io::Write;
use std::path::Path;

use reqwest::Url;
use zeroize::Zeroizing;

pub fn openable_url(text: &str) -> Option<Url> {
    if text.encode_utf16().count() > 2048
        || text.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return None;
    }
    let url = Url::parse(text).ok()?;
    (matches!(url.scheme(), "https" | "http")
        && url.has_host()
        && url.username().is_empty()
        && url.password().is_none())
    .then_some(url)
}

/// Lets the calling thread use the processor and the disk only when nothing else wants them.
pub fn background_thread() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Threading::{
            GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN,
        };
        SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN);
    }
}

pub fn open_url(url: &Url, log: Option<&Path>) -> io::Result<()> {
    if let Some(file) = log {
        let mut out = OpenOptions::new().create(true).append(true).open(file)?;
        return writeln!(out, "{url}");
    }
    #[cfg(windows)]
    {
        use std::ptr::null;
        use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
        let wide: Vec<u16> = url.as_str().encode_utf16().chain([0]).collect();
        // The shell receives a validated HTTP(S) URL directly, without command-line parsing.
        let result = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                null(),
                wide.as_ptr(),
                null(),
                null(),
                SW_SHOWNORMAL,
            )
        };
        if result as isize <= 32 {
            return Err(io::Error::other("Browser launch failed"));
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let program = if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        std::process::Command::new(program)
            .arg(url.as_str())
            .spawn()
            .map(|_| ())
    }
}

#[cfg(windows)]
pub fn session_bytes(input: &[u8], protect: bool) -> io::Result<Zeroizing<Vec<u8>>> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };
    use zeroize::Zeroize;

    let blob = |bytes: &[u8]| CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_ptr().cast_mut(),
    };
    let source = blob(input);
    let entropy = blob(b"TNotes remembered login v1");
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: null_mut(),
    };
    // Original session-protection.ps1 uses DPAPI CurrentUser with this exact UTF-8 entropy.
    let result = unsafe {
        if protect {
            CryptProtectData(
                &source,
                null(),
                &entropy,
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &source,
                null_mut(),
                &entropy,
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        }
    };
    if result == 0 || output.pbData.is_null() {
        return Err(io::Error::last_os_error());
    }
    // DPAPI allocates the output with LocalAlloc. Read only cbData bytes and release once.
    unsafe {
        let borrowed = std::slice::from_raw_parts_mut(output.pbData, output.cbData as usize);
        let bytes = Zeroizing::new(borrowed.to_vec());
        borrowed.zeroize();
        LocalFree(output.pbData.cast());
        Ok(bytes)
    }
}

#[cfg(not(windows))]
pub fn session_bytes(_: &[u8], _: bool) -> io::Result<Zeroizing<Vec<u8>>> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Windows login protection required",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_target_is_a_web_url_without_credentials() {
        for url in [
            "file:///c:/test",
            "javascript:void(0)",
            "https://user:pass@example.org",
            "https://example.org/\n",
        ] {
            assert!(openable_url(url).is_none());
        }
        assert_eq!(
            openable_url("https://example.org").unwrap().as_str(),
            "https://example.org/"
        );
    }

    #[cfg(windows)]
    #[test]
    fn dpapi_round_trip() {
        let input = b"fictional-test-session";
        let protected = session_bytes(input, true).unwrap();
        assert_ne!(&protected[..], input);
        assert_eq!(&session_bytes(&protected, false).unwrap()[..], input);
    }
}
