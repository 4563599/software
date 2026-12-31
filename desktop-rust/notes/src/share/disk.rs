//! The files on this computer: finding, reading and moving them.

use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::mem::zeroed;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use windows_sys::Win32::Foundation::{HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0};
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::Threading::WaitForSingleObject;
use windows_sys::Win32::UI::Shell::{
    SHFileOperationW, FOF_ALLOWUNDO, FOF_NO_UI, FO_DELETE, SHFILEOPSTRUCTW,
};

use super::model::{passing, valid_name};
use crate::blobs::Hasher;
use crate::env_path;

/// More files than this are more than the server takes.
pub const MOST: usize = 20_000;
/// Where unfinished downloads lie, in the root itself so that a finished one only needs a new name.
pub const WORK: &str = ".sync";
const DRIVE_FIXED: u32 = 3;
/// 1970 in the 100 ns steps Windows counts from 1601.
const EPOCH: i64 = 116_444_736_000_000_000;

/// Size and time of the last change: what tells a changed file from an unchanged one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Stamp {
    pub size: u64,
    pub time: u64,
}

impl Stamp {
    fn of(meta: &Metadata) -> Self {
        Self {
            size: meta.file_size(),
            time: meta.last_write_time(),
        }
    }

    /// None when there is no such file.
    pub fn at(path: &Path) -> Option<Self> {
        let meta = fs::symlink_metadata(path).ok()?;
        meta.is_file().then(|| Self::of(&meta))
    }

    pub fn millis(self) -> i64 {
        (self.time as i64 - EPOCH) / 10_000
    }
}

pub struct Found {
    pub path: String,
    pub stamp: Stamp,
}

fn is_link(meta: &Metadata) -> bool {
    meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

/// Every file below a folder. Fails when some of it cannot be read, so that nobody takes those files for deleted.
pub fn walk(folder: &Path) -> io::Result<Vec<Found>> {
    let mut found = Vec::new();
    let mut open = vec![(folder.to_owned(), String::new())];
    while let Some((folder, above)) = open.pop() {
        let items = match fs::read_dir(&folder) {
            Ok(items) => items,
            Err(error) if error.kind() == io::ErrorKind::NotFound && !above.is_empty() => continue,
            Err(error) => return Err(error),
        };
        for item in items {
            let item = item?;
            let meta = item.metadata()?;
            let name = item.file_name();
            let Some(name) = name.to_str().filter(|name| valid_name(name)) else {
                continue;
            };
            if is_link(&meta) {
                continue;
            }
            let path = format!("{above}{name}");
            if meta.is_dir() {
                open.push((item.path(), path + "/"));
            } else if !passing(name) {
                let stamp = Stamp::of(&meta);
                found.push(Found { path, stamp });
            }
            if found.len() > MOST {
                return Err(io::ErrorKind::FileTooLarge.into());
            }
        }
    }
    Ok(found)
}

/// The folders directly in the root, and how many files lie beside them.
pub fn folders(root: &Path) -> io::Result<(Vec<String>, usize)> {
    let (mut names, mut loose) = (Vec::new(), 0);
    for item in fs::read_dir(root)? {
        let item = item?;
        let meta = item.metadata()?;
        let name = item.file_name();
        let Some(name) = name.to_str().filter(|name| valid_name(name)) else {
            continue;
        };
        if meta.is_dir() && !is_link(&meta) && !name.eq_ignore_ascii_case(WORK) {
            names.push(name.to_owned());
        } else if meta.is_file() && !passing(name) {
            loose += 1;
        }
    }
    Ok((names, loose))
}

/// Encrypted by the company's file protection: only computers that have it, too, can open the file.
fn protected(start: &[u8]) -> bool {
    start.starts_with(b"%TSD-Header")
}

/// Reads a file nobody is writing to. Returns its hash and whether it is protected; fails when it changes meanwhile.
pub fn hash(path: &Path, stamp: Stamp) -> io::Result<(String, bool)> {
    // Without FILE_SHARE_WRITE Windows refuses while any program still has it open for writing. Only a look: held
    // like this for long, it would keep that program from saving.
    let mut options = OpenOptions::new();
    options.read(true);
    options.share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE);
    drop(options.open(path)?);
    let mut file = File::open(path)?;
    let result = pass(&mut file, |_| Ok(()))?;
    if Stamp::of(&file.metadata()?) != stamp {
        return Err(io::ErrorKind::ResourceBusy.into());
    }
    Ok(result)
}

/// Hashes everything `source` has, giving each piece to `each`.
fn pass(
    source: &mut File,
    mut each: impl FnMut(&[u8]) -> io::Result<()>,
) -> io::Result<(String, bool)> {
    let mut hasher = Hasher::new();
    let mut buffer = vec![0; 1024 * 1024];
    let mut locked = None;
    loop {
        let size = source.read(&mut buffer)?;
        if size == 0 {
            return Ok((hasher.finish(), locked == Some(true)));
        }
        locked.get_or_insert_with(|| protected(&buffer[..size]));
        hasher.update(&buffer[..size]);
        each(&buffer[..size])?;
    }
}

/// Copies the bytes as they are, with the time of the last change. `each` hears of every piece and may stop it.
pub fn copy(
    source: &Path,
    target: &Path,
    mut each: impl FnMut(u64) -> io::Result<()>,
) -> io::Result<(String, bool)> {
    let mut from = File::open(source)?;
    let time = from.metadata()?.modified()?;
    let mut to = File::create(target)?;
    let result = pass(&mut from, |piece| {
        to.write_all(piece)?;
        each(piece.len() as u64)
    });
    let result = result.and_then(|result| {
        to.set_modified(time)?;
        Ok(result)
    });
    drop(to);
    if result.is_err() {
        let _ = fs::remove_file(target);
    }
    result
}

/// One part of a file that is still what it was.
pub fn read_part(path: &Path, stamp: Stamp, at: u64, size: usize) -> io::Result<Vec<u8>> {
    let mut file = File::open(path)?;
    let mut data = vec![0; size];
    file.seek(SeekFrom::Start(at))?;
    file.read_exact(&mut data)?;
    if Stamp::of(&file.metadata()?) != stamp {
        return Err(io::ErrorKind::ResourceBusy.into());
    }
    Ok(data)
}

pub fn write_part(path: &Path, size: u64, at: u64, data: &[u8]) -> io::Result<()> {
    let mut options = OpenOptions::new();
    let mut file = options.write(true).create(true).open(path)?;
    if file.metadata()?.len() != size {
        file.set_len(size)?;
    }
    file.seek(SeekFrom::Start(at))?;
    file.write_all(data)
}

pub fn set_time(path: &Path, millis: i64) -> io::Result<()> {
    let time = UNIX_EPOCH + Duration::from_millis(millis.max(0) as u64);
    let mut options = OpenOptions::new();
    options.write(true).open(path)?.set_modified(time)
}

/// Gives a file its place, over an older version of it if there is one.
pub fn place(from: &Path, to: &Path) -> io::Result<Stamp> {
    if let Some(folder) = to.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::rename(from, to)?;
    Stamp::at(to).ok_or_else(|| io::ErrorKind::NotFound.into())
}

/// Folders that have nothing left in them. Those with anything in them stay.
pub fn clear_folders(folder: &Path) {
    let Ok(items) = fs::read_dir(folder) else {
        return;
    };
    for item in items.flatten() {
        if item
            .metadata()
            .is_ok_and(|meta| meta.is_dir() && !is_link(&meta))
        {
            clear_folders(&item.path());
        }
    }
    let _ = fs::remove_dir(folder);
}

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

/// Where deleted files go.
pub enum Bin {
    Windows,
    /// For tests, which leave the user's recycle bin alone.
    Folder(PathBuf),
}

impl Bin {
    pub fn take(&self, path: &Path) -> io::Result<()> {
        match self {
            Self::Windows => recycle(path),
            Self::Folder(folder) => {
                fs::create_dir_all(folder)?;
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                let free = |n: &usize| !folder.join(format!("{n}-{name}")).exists();
                let n = (0..).find(free).unwrap();
                fs::rename(path, folder.join(format!("{n}-{name}")))
            }
        }
    }
}

fn recycle(path: &Path) -> io::Result<()> {
    // A list of paths, so it ends with two zeros.
    let mut from = wide(path);
    from.push(0);
    let mut operation: SHFILEOPSTRUCTW = unsafe { zeroed() };
    operation.wFunc = FO_DELETE;
    operation.pFrom = from.as_ptr();
    operation.fFlags = (FOF_ALLOWUNDO | FOF_NO_UI) as u16;
    let result = unsafe { SHFileOperationW(&mut operation) };
    if result != 0 {
        return Err(io::Error::from_raw_os_error(result));
    }
    if operation.fAnyOperationsAborted != 0 {
        return Err(io::ErrorKind::Interrupted.into());
    }
    Ok(())
}

/// A number that stays with a folder when it is renamed.
pub fn identity(folder: &Path) -> Option<[u64; 2]> {
    let mut options = OpenOptions::new();
    options.access_mode(FILE_READ_ATTRIBUTES);
    options.custom_flags(FILE_FLAG_BACKUP_SEMANTICS);
    let handle = options.open(folder).ok()?;
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { zeroed() };
    let known = unsafe { GetFileInformationByHandle(handle.as_raw_handle(), &mut info) };
    let number = (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow);
    (known != 0).then_some([u64::from(info.dwVolumeSerialNumber), number])
}

/// When a folder was made, in milliseconds since 1970.
pub fn made(folder: &Path) -> i64 {
    let time = fs::metadata(folder).map_or(0, |meta| meta.creation_time());
    (time as i64 - EPOCH) / 10_000
}

/// Makes the folder for unfinished files and keeps it out of sight.
pub fn work_folder(root: &Path) -> io::Result<PathBuf> {
    let folder = root.join(WORK);
    if !folder.is_dir() {
        fs::create_dir(&folder)?;
        unsafe { SetFileAttributesW(wide(&folder).as_ptr(), FILE_ATTRIBUTE_HIDDEN) };
    }
    Ok(folder)
}

pub fn free_space(folder: &Path) -> Option<u64> {
    let mut free = 0;
    let path = wide(folder);
    let known = unsafe {
        GetDiskFreeSpaceExW(
            path.as_ptr(),
            &mut free,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    (known != 0).then_some(free)
}

/// Where the shared folders go on a computer that has none yet: on E: like the AI records, else on D:, so that
/// large files do not fill the drive with Windows on it.
pub fn usual_root() -> PathBuf {
    let drives = [r"E:\", r"D:\"].map(PathBuf::from);
    let fixed = |drive: &PathBuf| unsafe { GetDriveTypeW(wide(drive).as_ptr()) == DRIVE_FIXED };
    let drive = drives.into_iter().find(fixed);
    let place = drive.or_else(|| env_path("USERPROFILE"));
    place
        .unwrap_or_else(|| PathBuf::from(r"C:\"))
        .join("文件同步")
}

/// Hears of changes anywhere below a folder.
pub struct Watch(HANDLE);

impl Watch {
    pub fn new(folder: &Path) -> io::Result<Self> {
        let what = FILE_NOTIFY_CHANGE_FILE_NAME
            | FILE_NOTIFY_CHANGE_DIR_NAME
            | FILE_NOTIFY_CHANGE_SIZE
            | FILE_NOTIFY_CHANGE_LAST_WRITE;
        let path = wide(folder);
        let handle = unsafe { FindFirstChangeNotificationW(path.as_ptr(), 1, what) };
        if handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(handle))
    }

    pub fn wait(&self, time: Duration) -> bool {
        let changed =
            unsafe { WaitForSingleObject(self.0, time.as_millis() as u32) == WAIT_OBJECT_0 };
        if changed {
            unsafe { FindNextChangeNotification(self.0) };
        }
        changed
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        unsafe { FindCloseChangeNotification(self.0) };
    }
}

/// What to tell the user about a failure on the disk.
pub fn reason(error: &io::Error) -> String {
    match error.raw_os_error() {
        Some(32 | 33) => "正在被别的程序使用，用完后会自动继续".into(),
        Some(39 | 112) => "这台电脑的磁盘空间不够".into(),
        Some(5) => "没有权限，或者正在被别的程序使用".into(),
        Some(206) => "文件夹套得太深，路径太长".into(),
        _ => match error.kind() {
            io::ErrorKind::ResourceBusy => "还在写入，写完后会自动继续".into(),
            io::ErrorKind::NotFound => "找不到这个文件了".into(),
            _ => format!("读写失败（{}）", error.raw_os_error().unwrap_or(0)),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blobs::sha256;

    #[test]
    fn files_are_found_and_read_as_they_are() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("安装包/子文件夹")).unwrap();
        work_folder(root).unwrap();
        fs::write(root.join("loose.txt"), "x").unwrap();
        for name in ["a.apk", "~$a.docx", "子文件夹/计划.txt", "Thumbs.db"] {
            fs::write(root.join("安装包").join(name), name).unwrap();
        }
        assert_eq!(folders(root).unwrap(), (vec!["安装包".to_owned()], 1));
        let mut found = walk(&root.join("安装包")).unwrap();
        found.sort_by(|a, b| a.path.cmp(&b.path));
        let paths: Vec<_> = found.iter().map(|file| file.path.as_str()).collect();
        assert_eq!(paths, ["a.apk", "子文件夹/计划.txt"]);
        assert!(walk(&root.join("missing")).is_err());

        let path = root.join("安装包/a.apk");
        let stamp = Stamp::at(&path).unwrap();
        assert_eq!(stamp, found[0].stamp);
        assert_eq!(hash(&path, stamp).unwrap(), (sha256(b"a.apk"), false));
        assert_eq!(read_part(&path, stamp, 2, 3).unwrap(), b"apk");
        // Somebody is still writing.
        let writing = OpenOptions::new().append(true).open(&path).unwrap();
        assert_eq!(hash(&path, stamp).unwrap_err().raw_os_error(), Some(32));
        drop(writing);
        // It changed while it was read.
        let other = Stamp { size: 1, ..stamp };
        let error = hash(&path, other).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::ResourceBusy);
        assert!(read_part(&path, other, 0, 1).is_err());

        fs::write(&path, b"%TSD-Header-###%xyz").unwrap();
        assert!(hash(&path, Stamp::at(&path).unwrap()).unwrap().1);
    }

    #[test]
    fn copies_and_parts_end_as_the_same_file() {
        let dir = tempfile::tempdir().unwrap();
        let (source, target) = (dir.path().join("a"), dir.path().join("sub/b"));
        let data: Vec<u8> = (0..2_500_000u32).map(|n| (n % 251) as u8).collect();
        fs::write(&source, &data).unwrap();
        set_time(&source, 1_700_000_000_123).unwrap();
        let temp = dir.path().join("temp");
        let mut seen = 0;
        let count = |size| {
            seen += size;
            Ok(())
        };
        assert_eq!(copy(&source, &temp, count).unwrap().0, sha256(&data));
        assert_eq!(seen, data.len() as u64);
        let stamp = place(&temp, &target).unwrap();
        assert_eq!(stamp.millis(), 1_700_000_000_123);
        assert_eq!(fs::read(&target).unwrap(), data);

        let stop = |_| Err(io::ErrorKind::Interrupted.into());
        assert!(copy(&source, &temp, stop).is_err());
        assert!(!temp.exists());

        // Parts come in any order.
        for n in [2, 0, 1] {
            let part = data.chunks(1_000_000).nth(n).unwrap();
            write_part(&temp, data.len() as u64, n as u64 * 1_000_000, part).unwrap();
        }
        place(&temp, &target).unwrap();
        assert_eq!(fs::read(&target).unwrap(), data);
    }

    #[test]
    fn folders_keep_their_number_and_changes_are_heard() {
        let dir = tempfile::tempdir().unwrap();
        let (old, new) = (dir.path().join("old"), dir.path().join("new"));
        fs::create_dir_all(old.join("inner")).unwrap();
        let watch = Watch::new(dir.path()).unwrap();
        assert!(!watch.wait(Duration::from_millis(1)));
        let number = identity(&old).unwrap();
        fs::rename(&old, &new).unwrap();
        assert!(watch.wait(Duration::from_secs(5)));
        assert_eq!(identity(&new), Some(number));
        assert_ne!(identity(&new.join("inner")), Some(number));

        let bin = Bin::Folder(dir.path().join("bin"));
        for _ in 0..2 {
            fs::write(new.join("inner/a.txt"), "x").unwrap();
            clear_folders(&new);
            bin.take(&new.join("inner/a.txt")).unwrap();
        }
        assert_eq!(fs::read_dir(dir.path().join("bin")).unwrap().count(), 2);
        clear_folders(&new);
        assert!(!new.exists());
        assert!(free_space(dir.path()).unwrap() > 0);
    }
}
