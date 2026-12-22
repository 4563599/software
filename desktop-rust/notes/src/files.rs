//! What the AI records modules share: gzip archives, files swapped in whole, and text handled
//! the way the JavaScript in the notes page and on the phone does.

use std::fs::{self, Metadata};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use regex::Regex;
use serde::de::DeserializeOwned;

/// .NET counts 100 ns ticks from the year 1; this many until 1970.
pub const UNIX_TICKS: i64 = 621_355_968_000_000_000;
const LARGEST: u64 = 256 * 1024 * 1024;

pub fn json<T: DeserializeOwned>(file: &Path) -> Option<T> {
    serde_json::from_slice(&fs::read(file).ok()?).ok()
}

pub fn gzip(bytes: &[u8], level: Compression) -> io::Result<Vec<u8>> {
    let mut output = GzEncoder::new(Vec::new(), level);
    output.write_all(bytes)?;
    output.finish()
}

/// Unpacks into `output` and returns the size. A damaged, unfinished or oversized file is an error.
pub fn gunzip(bytes: &[u8], output: &mut impl Write) -> io::Result<u64> {
    let size = io::copy(&mut GzDecoder::new(bytes).take(LARGEST + 1), output)?;
    if size > LARGEST {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(size)
}

/// Written beside the target and swapped in, so nobody ever picks up half a file.
pub fn replace(target: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut temp = target.as_os_str().to_owned();
    temp.push(format!(".{}.tmp", std::process::id()));
    let temp = PathBuf::from(temp);
    let result = fs::write(&temp, bytes).and_then(|()| {
        // The records window may be reading the old file for a moment.
        for _ in 0..8 {
            if fs::rename(&temp, target).is_ok() {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(150));
        }
        fs::rename(&temp, target)
    });
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

/// Size and time in milliseconds, as sync-state.json keeps them.
pub fn stamp(meta: &Metadata) -> (u64, f64) {
    let time = meta.modified().ok();
    let time = time.and_then(|time| time.duration_since(UNIX_EPOCH).ok());
    let time = time.map_or(0.0, |time| {
        time.as_secs() as f64 * 1000.0 + f64::from(time.subsec_nanos()) / 1_000_000.0
    });
    (meta.len(), time)
}

/// `\s` means what it does in JavaScript: with U+FEFF, without U+0085.
pub fn pattern(text: &str) -> Regex {
    Regex::new(&text.replace(r"\s", r"[\s\x{FEFF}--\x{85}]")).unwrap()
}

/// String.prototype.trim.
pub fn trim(text: &str) -> &str {
    text.trim_matches(|c: char| c == '\u{feff}' || (c.is_whitespace() && c != '\u{85}'))
}
