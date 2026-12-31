//! Reads a SQLite database with the library that Windows 10 and 11 come with (winsqlite3.dll).

use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::io;
use std::path::Path;
use std::ptr::{null, null_mut};

#[cfg_attr(windows, link(name = "winsqlite3", kind = "raw-dylib"))]
#[cfg_attr(not(windows), link(name = "sqlite3"))]
extern "system" {
    fn sqlite3_open_v2(
        file: *const c_char,
        database: *mut *mut c_void,
        flags: c_int,
        vfs: *const c_char,
    ) -> c_int;
    fn sqlite3_busy_timeout(database: *mut c_void, milliseconds: c_int) -> c_int;
    fn sqlite3_errmsg(database: *mut c_void) -> *const c_char;
    fn sqlite3_close(database: *mut c_void) -> c_int;
    fn sqlite3_prepare_v2(
        database: *mut c_void,
        sql: *const c_char,
        length: c_int,
        statement: *mut *mut c_void,
        rest: *mut *const c_char,
    ) -> c_int;
    fn sqlite3_bind_text(
        statement: *mut c_void,
        index: c_int,
        text: *const c_char,
        length: c_int,
        release: isize,
    ) -> c_int;
    fn sqlite3_step(statement: *mut c_void) -> c_int;
    fn sqlite3_column_text(statement: *mut c_void, column: c_int) -> *const u8;
    fn sqlite3_column_bytes(statement: *mut c_void, column: c_int) -> c_int;
    fn sqlite3_column_int64(statement: *mut c_void, column: c_int) -> i64;
    fn sqlite3_finalize(statement: *mut c_void) -> c_int;
}

const OK: c_int = 0;
const ROW: c_int = 100;
const DONE: c_int = 101;
const READ_ONLY: c_int = 1;
// The library makes its own copy of a bound text.
const COPY: isize = -1;

pub struct Database(*mut c_void);

/// The row a query is at.
pub struct Row(*mut c_void);

impl Database {
    pub fn open(file: &Path) -> io::Result<Self> {
        Self::open_as(file, READ_ONLY)
    }

    /// A new database, for the tests.
    #[cfg(test)]
    pub fn create(file: &Path) -> Self {
        const WRITE_AND_CREATE: c_int = 6;
        Self::open_as(file, WRITE_AND_CREATE).unwrap()
    }

    fn open_as(file: &Path, flags: c_int) -> io::Result<Self> {
        let file = file.to_str().ok_or(io::ErrorKind::InvalidInput)?;
        let file = CString::new(file)?;
        let mut database = Self(null_mut());
        // A handle comes back even when opening fails; dropping it releases it.
        let opened =
            unsafe { sqlite3_open_v2(file.as_ptr(), &mut database.0, flags, null()) == OK };
        if !opened {
            return Err(database.error());
        }
        unsafe { sqlite3_busy_timeout(database.0, 3000) };
        Ok(database)
    }

    fn error(&self) -> io::Error {
        if self.0.is_null() {
            return io::ErrorKind::OutOfMemory.into();
        }
        let message = unsafe { CStr::from_ptr(sqlite3_errmsg(self.0)) };
        io::Error::other(message.to_string_lossy().into_owned())
    }

    /// Calls `each` for every row. `value` stands for the ? in the query.
    pub fn query(
        &self,
        sql: &str,
        value: Option<&str>,
        mut each: impl FnMut(&Row),
    ) -> io::Result<()> {
        let sql = CString::new(sql)?;
        let mut row = Row(null_mut());
        unsafe {
            let prepared =
                sqlite3_prepare_v2(self.0, sql.as_ptr(), -1, &mut row.0, null_mut()) == OK;
            if !prepared {
                return Err(self.error());
            }
            if let Some(value) = value {
                let length = value.len() as c_int;
                if sqlite3_bind_text(row.0, 1, value.as_ptr().cast(), length, COPY) != OK {
                    return Err(self.error());
                }
            }
            loop {
                match sqlite3_step(row.0) {
                    ROW => each(&row),
                    DONE => return Ok(()),
                    _ => return Err(self.error()),
                }
            }
        }
    }
}

impl Drop for Database {
    fn drop(&mut self) {
        unsafe { sqlite3_close(self.0) };
    }
}

impl Row {
    /// Empty for NULL.
    pub fn text(&self, column: c_int) -> String {
        unsafe {
            let text = sqlite3_column_text(self.0, column);
            if text.is_null() {
                return String::new();
            }
            let length = sqlite3_column_bytes(self.0, column) as usize;
            String::from_utf8_lossy(std::slice::from_raw_parts(text, length)).into_owned()
        }
    }

    /// 0 for NULL.
    pub fn number(&self, column: c_int) -> i64 {
        unsafe { sqlite3_column_int64(self.0, column) }
    }
}

impl Drop for Row {
    fn drop(&mut self) {
        unsafe { sqlite3_finalize(self.0) };
    }
}
