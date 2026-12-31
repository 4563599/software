//! Files on the phone, over adb's sync service. The private folder of an app installed for debugging (/data/data/<包名>)
//! is out of its reach, so everything there goes through `run-as`.

use std::io;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use crate::adb::{framed, other, packet, quote, Adb};

const FOLDER: u32 = 0o040000;
const LINK: u32 = 0o120000;
const KIND: u32 = 0o170000;
const CHUNK: usize = 64 * 1024;

#[derive(Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    pub mode: u32,
    pub size: u64,
    pub time: i64,
    pub link: bool,
}

impl Entry {
    fn json(&self) -> Value {
        json!({"name":self.name,"folder":self.mode & KIND == FOLDER,"link":self.link,
            "size":self.size,"time":self.time,"mode":self.mode & 0o777})
    }
}

/// The app whose private folder a path is in.
pub fn private_app(path: &str) -> Option<&str> {
    let rest = path
        .strip_prefix("/data/data/")
        .or_else(|| path.strip_prefix("/data/user/0/"))?;
    let package = rest.split('/').next().unwrap_or_default();
    let named = package.contains('.')
        && package
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_'));
    named.then_some(package)
}

/// Absolute, without the parts that would lead elsewhere.
pub fn clean(path: &str) -> io::Result<String> {
    if !path.starts_with('/') || path.contains(['\0', '\n']) {
        return Err(other("请输入以 / 开头的完整路径"));
    }
    let mut parts = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            name => parts.push(name),
        }
    }
    Ok(format!("/{}", parts.join("/")))
}

/// Folders the phone needs, or that hold everything, are not deleted or renamed from here.
pub fn changeable(path: &str) -> io::Result<()> {
    let inside = ["/storage/emulated/0", "/sdcard", "/data/local/tmp"]
        .iter()
        .find_map(|root| path.strip_prefix(&format!("{root}/")));
    let fixed = ["Android", "Android/data", "Android/obb", "Android/media"];
    let allowed = match inside {
        Some(rest) => !rest.is_empty() && !fixed.contains(&rest),
        None => {
            private_app(path).is_some() && path.trim_matches('/').split('/').count() > 3
                || path
                    .strip_prefix("/storage/")
                    .is_some_and(|rest| !rest.starts_with("emulated") && rest.contains('/'))
        }
    };
    if allowed {
        Ok(())
    } else {
        Err(other(format!(
            "{path} 是系统需要的位置，不能在这里删除或改名"
        )))
    }
}

fn number(bytes: &[u8]) -> u64 {
    bytes
        .iter()
        .rev()
        .fold(0, |sum, byte| sum << 8 | u64::from(*byte))
}

async fn ask(stream: &mut TcpStream, id: &[u8; 4], data: &[u8]) -> io::Result<()> {
    let mut request = id.to_vec();
    request.extend((data.len() as u32).to_le_bytes());
    request.extend(data);
    stream.write_all(&request).await
}

async fn failure(stream: &mut TcpStream) -> io::Error {
    let mut length = [0u8; 4];
    if stream.read_exact(&mut length).await.is_err() {
        return other("手机中断了传输");
    }
    let mut text = vec![0; number(&length).min(4096) as usize];
    let _ = stream.read_exact(&mut text).await;
    let text = String::from_utf8_lossy(&text).into_owned();
    other(if text.contains("ermission denied") {
        "手机不允许访问这个位置（Permission denied）".into()
    } else if text.contains("Read-only") {
        "这个位置是只读的，不能写入".into()
    } else if text.contains("No such file") {
        "手机上没有这个文件了".to_owned()
    } else {
        text
    })
}

/// "sync:" listing, second version: error, device, inode, mode, links, owner, group, size and three times.
async fn listing(adb: &Adb, serial: &str, path: &str) -> io::Result<Vec<Entry>> {
    let mut stream = adb.open(serial, "sync:").await?;
    // With the slash a link to a folder (/sdcard) lists the folder.
    ask(
        &mut stream,
        b"LIS2",
        format!("{}/", path.trim_end_matches('/')).as_bytes(),
    )
    .await?;
    let mut entries = Vec::new();
    loop {
        let mut head = [0u8; 76];
        stream.read_exact(&mut head).await?;
        if &head[..4] == b"DONE" {
            break;
        }
        if &head[..4] != b"DNT2" {
            return Err(other("这台手机的系统太旧，不能浏览文件"));
        }
        let mut name = vec![0; number(&head[72..76]) as usize];
        stream.read_exact(&mut name).await?;
        let name = String::from_utf8_lossy(&name).into_owned();
        if name != "." && name != ".." {
            entries.push(Entry {
                name,
                mode: number(&head[24..28]) as u32,
                size: number(&head[40..48]),
                time: number(&head[56..64]) as i64,
                link: number(&head[24..28]) as u32 & KIND == LINK,
            });
        }
    }
    Ok(entries)
}

/// `stat -c '%f|%s|%Y|%n'` of a private folder.
pub fn stat_lines(text: &str) -> Vec<Entry> {
    let entry = |line: &str| {
        let mut fields = line.splitn(4, '|');
        let mode = u32::from_str_radix(fields.next()?, 16).ok()?;
        let size = fields.next()?.parse().ok()?;
        let time = fields.next()?.parse().ok()?;
        let name = fields.next()?.trim_start_matches("./").to_owned();
        (!matches!(name.as_str(), "" | "." | "..")).then_some(Entry {
            name,
            mode,
            size,
            time,
            link: mode & KIND == LINK,
        })
    };
    text.lines().filter_map(entry).collect()
}

/// A shell command, run as the app when the path is in its private folder.
pub fn command(path: &str, line: &str) -> String {
    match private_app(path) {
        Some(package) => format!("run-as {package} sh -c {}", quote(line)),
        None => line.to_owned(),
    }
}

fn private_reason(reason: String) -> io::Error {
    if reason.contains("not debuggable") || reason.contains("run-as:") {
        other("只有 debug 包的私有目录可以查看")
    } else {
        other(reason)
    }
}

pub async fn list(adb: &Adb, serial: &str, path: &str) -> io::Result<Value> {
    let path = clean(path)?;
    let mut entries = if private_app(&path).is_some() {
        let line = format!(
            "cd {} && stat -c '%f|%s|%Y|%n' ./* ./.* 2>/dev/null; true",
            quote(&path)
        );
        let output = adb.shell(serial, &command(&path, &line)).await?;
        if output.out.is_empty() && !output.err.is_empty() {
            return Err(private_reason(output.reason()));
        }
        stat_lines(&output.text())
    } else {
        listing(adb, serial, &path).await?
    };
    if entries.is_empty() && private_app(&path).is_none() {
        // The service answers a folder it may not open like an empty one.
        let probe = adb
            .shell(serial, &format!("ls {}", quote(&format!("{path}/"))))
            .await?;
        if probe.code != 0 {
            let reason = probe.reason();
            return Err(other(if reason.contains("ermission denied") {
                "手机不允许查看这个位置（Permission denied）".into()
            } else if reason.contains("No such file") {
                "手机上没有这个文件夹".to_owned()
            } else {
                reason
            }));
        }
    }
    // Where links lead decides whether they open like folders.
    let links: Vec<&Entry> = entries.iter().filter(|entry| entry.link).collect();
    if !links.is_empty() && links.len() < 200 {
        let base = path.trim_end_matches('/');
        let tests: String = links
            .iter()
            .map(|entry| {
                let name = quote(&format!("{base}/{}", entry.name));
                format!("[ -d {name} ] && echo 1 || echo 0; ")
            })
            .collect();
        let folders = adb.shell(serial, &command(&path, &tests)).await?.text();
        let names: Vec<String> = links
            .iter()
            .zip(folders.lines())
            .filter(|(_, folder)| *folder == "1")
            .map(|(entry, _)| entry.name.clone())
            .collect();
        for entry in &mut entries {
            if names.contains(&entry.name) {
                entry.mode = FOLDER | entry.mode & 0o777;
            }
        }
    }
    entries.sort_by_key(|entry| (entry.mode & KIND != FOLDER, entry.name.to_lowercase()));
    let rows: Vec<Value> = entries.iter().map(Entry::json).collect();
    Ok(json!({"path":path,"entries":rows,"private":private_app(&path).is_some()}))
}

/// Reads a file piece by piece.
pub enum Reader {
    Sync(TcpStream),
    Shell(TcpStream),
}

pub async fn read(adb: &Adb, serial: &str, path: &str) -> io::Result<Reader> {
    if private_app(path).is_some() {
        let line = command(path, &format!("cat {}", quote(path)));
        let stream = adb.open(serial, &format!("shell,v2,raw:{line}")).await?;
        return Ok(Reader::Shell(stream));
    }
    let mut stream = adb.open(serial, "sync:").await?;
    ask(&mut stream, b"RECV", path.as_bytes()).await?;
    Ok(Reader::Sync(stream))
}

impl Reader {
    pub async fn next(&mut self) -> io::Result<Option<Vec<u8>>> {
        match self {
            Reader::Sync(stream) => {
                let mut id = [0u8; 4];
                stream.read_exact(&mut id).await?;
                if &id == b"FAIL" {
                    return Err(failure(stream).await);
                }
                let mut length = [0u8; 4];
                stream.read_exact(&mut length).await?;
                if &id != b"DATA" {
                    return Ok(None);
                }
                let mut data = vec![0; number(&length).min(1 << 20) as usize];
                stream.read_exact(&mut data).await?;
                Ok(Some(data))
            }
            Reader::Shell(stream) => loop {
                match packet(stream).await? {
                    Some((1, data)) => return Ok(Some(data)),
                    Some((2, text)) => {
                        return Err(private_reason(String::from_utf8_lossy(&text).trim().into()))
                    }
                    Some((3, _)) | None => return Ok(None),
                    _ => {}
                }
            },
        }
    }
}

/// Writes a file piece by piece; it is in place once `finish` returns.
pub enum Writer {
    Sync(TcpStream),
    Shell(TcpStream),
}

pub async fn write(adb: &Adb, serial: &str, path: &str, mode: u32) -> io::Result<Writer> {
    if private_app(path).is_some() {
        let line = command(path, &format!("cat > {}", quote(path)));
        let stream = adb.open(serial, &format!("shell,v2,raw:{line}")).await?;
        return Ok(Writer::Shell(stream));
    }
    let mut stream = adb.open(serial, "sync:").await?;
    ask(
        &mut stream,
        b"SEND",
        format!("{path},{}", 0o100000 | mode).as_bytes(),
    )
    .await?;
    Ok(Writer::Sync(stream))
}

impl Writer {
    pub async fn send(&mut self, data: &[u8]) -> io::Result<()> {
        for part in data.chunks(CHUNK) {
            match self {
                Writer::Sync(stream) => ask(stream, b"DATA", part).await?,
                Writer::Shell(stream) => stream.write_all(&framed(0, part)).await?,
            }
        }
        Ok(())
    }

    pub async fn finish(self, time: u32) -> io::Result<()> {
        match self {
            Writer::Sync(mut stream) => {
                let mut end = b"DONE".to_vec();
                end.extend(time.to_le_bytes());
                stream.write_all(&end).await?;
                let mut id = [0u8; 4];
                stream.read_exact(&mut id).await?;
                if &id == b"OKAY" {
                    Ok(())
                } else {
                    Err(failure(&mut stream).await)
                }
            }
            Writer::Shell(mut stream) => {
                stream.write_all(&framed(4, &[])).await?;
                let mut said = Vec::new();
                while let Some((id, data)) = packet(&mut stream).await? {
                    match id {
                        2 => said.extend(data),
                        3 if data == [0] => return Ok(()),
                        3 => break,
                        _ => {}
                    }
                }
                Err(private_reason(String::from_utf8_lossy(&said).trim().into()))
            }
        }
    }
}

/// A name Windows accepts.
pub fn local_name(name: &str) -> String {
    let name: String = name
        .chars()
        .map(|letter| {
            if letter < ' ' || "<>:\"/\\|?*".contains(letter) {
                '_'
            } else {
                letter
            }
        })
        .collect();
    let name = name.trim_end_matches(['.', ' ']);
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.ends_with(|digit: char| digit.is_ascii_digit());
    if name.is_empty() || device {
        format!("_{name}")
    } else {
        name.to_owned()
    }
}

/// "a.txt", "a (2).txt"… whatever is not there yet.
pub fn free(folder: &Path, name: &str) -> PathBuf {
    let name = local_name(name);
    let (stem, end) = match name.rfind('.') {
        Some(dot) if dot > 0 => name.split_at(dot),
        _ => (name.as_str(), ""),
    };
    (1..)
        .map(|count| match count {
            1 => folder.join(&name),
            _ => folder.join(format!("{stem} ({count}){end}")),
        })
        .find(|path| !path.exists())
        .unwrap()
}

pub struct Copied {
    pub files: u64,
    pub bytes: u64,
    pub skipped: Vec<String>,
}

async fn save(
    adb: &Adb,
    serial: &str,
    path: &str,
    target: &Path,
    progress: &mut impl FnMut(u64),
) -> io::Result<u64> {
    let mut reader = read(adb, serial, path).await?;
    let mut file = tokio::fs::File::create(target).await?;
    let mut total = 0;
    let copied = async {
        while let Some(data) = reader.next().await? {
            file.write_all(&data).await?;
            total += data.len() as u64;
            progress(data.len() as u64);
        }
        file.flush().await
    }
    .await;
    if let Err(error) = copied {
        drop(file);
        let _ = tokio::fs::remove_file(target).await;
        return Err(error);
    }
    Ok(total)
}

/// Copies a file or a whole folder to the computer. What the phone will not hand over is left out and named.
pub async fn copy(
    adb: &Adb,
    serial: &str,
    path: &str,
    folder: bool,
    target: &Path,
    mut progress: impl FnMut(u64),
) -> io::Result<Copied> {
    let mut copied = Copied {
        files: 0,
        bytes: 0,
        skipped: Vec::new(),
    };
    if !folder {
        copied.bytes = save(adb, serial, path, target, &mut progress).await?;
        copied.files = 1;
        return Ok(copied);
    }
    let mut waiting = vec![(path.to_owned(), target.to_owned())];
    while let Some((from, to)) = waiting.pop() {
        tokio::fs::create_dir_all(&to).await?;
        let entries = match list(adb, serial, &from).await {
            Ok(entries) => entries,
            Err(error) if from == path => return Err(error),
            Err(_) => {
                copied.skipped.push(from);
                continue;
            }
        };
        for entry in entries["entries"].as_array().into_iter().flatten() {
            let name = entry["name"].as_str().unwrap_or_default();
            let source = format!("{}/{name}", from.trim_end_matches('/'));
            let place = free(&to, name);
            if entry["folder"] == true {
                // Links are not followed: they may lead back up.
                if entry["link"] != true {
                    waiting.push((source, place));
                }
            } else {
                match save(adb, serial, &source, &place, &mut progress).await {
                    Ok(bytes) => {
                        copied.files += 1;
                        copied.bytes += bytes;
                    }
                    Err(_) => copied.skipped.push(source),
                }
            }
        }
    }
    Ok(copied)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_cleaned_and_kept_absolute() {
        assert_eq!(clean("/sdcard//a/../b/./c/").unwrap(), "/sdcard/b/c");
        assert_eq!(clean("/../..").unwrap(), "/");
        assert!(clean("sdcard").is_err());
        assert!(clean("/a\nb").is_err());
    }

    #[test]
    fn important_folders_cannot_be_deleted() {
        for path in [
            "/",
            "/sdcard",
            "/sdcard/Android",
            "/sdcard/Android/data",
            "/system/app",
            "/data",
            "/data/data/com.a.b",
            "/storage/emulated/0",
            "/storage/emulated",
            "/storage/1A2B-3C4D",
            "/data/local/tmp",
        ] {
            assert!(changeable(path).is_err(), "{path}");
        }
        for path in [
            "/sdcard/Download",
            "/sdcard/Android/data/com.a.b/files/x",
            "/data/local/tmp/x",
            "/data/data/com.a.b/cache",
            "/storage/1A2B-3C4D/DCIM",
        ] {
            assert!(changeable(path).is_ok(), "{path}");
        }
    }

    #[test]
    fn private_folders_are_read_as_the_app() {
        assert_eq!(private_app("/data/data/com.a_b.c/files"), Some("com.a_b.c"));
        assert_eq!(private_app("/data/data/com.a;rm -rf/x"), None);
        assert_eq!(private_app("/data/data"), None);
        assert_eq!(
            command("/data/data/com.a.b/x", "ls 'x'"),
            r"run-as com.a.b sh -c 'ls '\''x'\'''"
        );
        assert_eq!(command("/sdcard/x", "ls"), "ls");
    }

    #[test]
    fn stat_output_becomes_entries() {
        let entries = stat_lines("41c0|4096|1700000000|./.\n81a4|12|1700000001|./a|b.txt\n41c0|4096|1700000000|./files\nbad\n");
        assert_eq!(entries.len(), 2);
        assert_eq!((entries[0].name.as_str(), entries[0].size), ("a|b.txt", 12));
        assert_eq!(entries[1].mode & KIND, FOLDER);
    }

    #[test]
    fn names_fit_windows() {
        assert_eq!(local_name("a:b?.txt"), "a_b_.txt");
        assert_eq!(local_name("con.txt"), "_con.txt");
        assert_eq!(local_name("..."), "_");
        assert_eq!(local_name("COM1"), "_COM1");
        assert_eq!(local_name("command"), "command");
    }
}
