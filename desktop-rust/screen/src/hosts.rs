//! The hosts file: which names lead to which addresses on this computer. What the user does not change stays as it is,
//! byte for byte; other programs keep their own lines in this file and may write them at any time.

use std::{collections::HashMap, fs, io, net::IpAddr, path::Path};
use windows_sys::Win32::{
    Foundation::SYSTEMTIME, Globalization::*, Security::Cryptography::*,
    System::SystemInformation::GetLocalTime,
};

/// Windows does not look at more names in a line.
const NAMES: usize = 9;
/// How many old versions of the file are kept.
const BACKUPS: usize = 20;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub on: bool,
    pub address: String,
    /// With spaces between them.
    pub names: String,
    pub note: String,
}

struct Line {
    /// As it stands in the file, with its end; empty for a new one.
    raw: Vec<u8>,
    was: Option<Entry>,
    entry: Option<Entry>,
    /// The program that keeps this line.
    keeper: &'static str,
    gone: bool,
}

impl Line {
    fn changed(&self) -> bool {
        if self.raw.is_empty() {
            !self.gone
        } else {
            self.gone || self.entry != self.was
        }
    }
}

pub struct Hosts {
    lines: Vec<Line>,
    /// Otherwise the text is in the old encoding of this Windows, such as GBK.
    utf8: bool,
    end: &'static str,
}

/// The lines of a file, each with its end.
fn lines(bytes: &[u8]) -> impl Iterator<Item = &[u8]> {
    bytes.split_inclusive(|&byte| byte == b'\n')
}

fn decode(bytes: &[u8], utf8: bool) -> String {
    if utf8 || bytes.is_ascii() {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    let mut wide = vec![0u16; bytes.len()];
    let length = bytes.len() as i32;
    let count = unsafe {
        let to = wide.as_mut_ptr();
        MultiByteToWideChar(CP_ACP, 0, bytes.as_ptr(), length, to, length)
    };
    String::from_utf16_lossy(&wide[..count.max(0) as usize])
}

fn encode(text: &str, utf8: bool) -> Vec<u8> {
    if utf8 || text.is_ascii() {
        return text.as_bytes().to_vec();
    }
    let wide: Vec<u16> = text.encode_utf16().collect();
    let mut bytes = vec![0u8; wide.len() * 4];
    let count = unsafe {
        WideCharToMultiByte(
            CP_ACP,
            0,
            wide.as_ptr(),
            wide.len() as i32,
            bytes.as_mut_ptr(),
            bytes.len() as i32,
            std::ptr::null(),
            std::ptr::null_mut(),
        )
    };
    bytes.truncate(count.max(0) as usize);
    bytes
}

fn valid(name: &str) -> bool {
    let name = name.strip_suffix('.').unwrap_or(name);
    let part = |part: &str| {
        let fits = |letter: char| letter.is_ascii_alphanumeric() || "-_".contains(letter);
        (1..64).contains(&part.len()) && part.chars().all(fits) && !part.starts_with('-')
    };
    name.len() < 254 && name.split('.').all(part)
}

/// An address and at least one name, perhaps switched off by a # before them and with a note after another #.
fn entry(line: &str) -> Option<Entry> {
    let line = line.trim_start_matches('\u{FEFF}').trim();
    let rest = line.trim_start_matches(['#', ' ', '\t']);
    let on = !line.starts_with('#');
    let (rest, note) = rest.split_once('#').unwrap_or((rest, ""));
    let mut words = rest.split_whitespace();
    let address = words.next()?;
    let address = address.parse::<IpAddr>().ok().map(|_| address.to_owned())?;
    let names: Vec<&str> = words.collect();
    let example = matches!(address.as_str(), "102.54.94.97" | "38.25.63.10")
        || (names == ["localhost"] && note.is_empty());
    // Windows puts some examples into every new file.
    if names.is_empty() || !names.iter().all(|name| valid(name)) || (!on && example) {
        return None;
    }
    Some(Entry {
        on,
        address,
        names: names.join(" "),
        note: note.trim().to_owned(),
    })
}

impl Hosts {
    pub fn new(bytes: &[u8]) -> Self {
        let utf8 = std::str::from_utf8(bytes).is_ok();
        let mut keeper = "";
        let lines = lines(bytes).map(|raw| {
            let text = decode(raw, utf8);
            for (start, name) in [
                ("TailscaleHostsSectionStart", "Tailscale"),
                ("Added by Docker Desktop", "Docker"),
            ] {
                if text.contains(start) {
                    keeper = name;
                }
            }
            if text.contains("TailscaleHostsSectionEnd") || text.contains("End of section") {
                keeper = "";
            }
            let entry = entry(&text);
            Line {
                raw: raw.to_vec(),
                was: entry.clone(),
                entry,
                keeper,
                gone: false,
            }
        });
        let unix = !bytes.contains(&b'\r') && bytes.contains(&b'\n');
        Self {
            lines: lines.collect(),
            utf8,
            end: if unix { "\n" } else { "\r\n" },
        }
    }

    /// The entries by their numbers, which stay the same until the file is read again.
    pub fn entries(&self) -> impl Iterator<Item = (usize, &Entry)> {
        let lines = self.lines.iter().enumerate();
        lines
            .filter(|(_, line)| !line.gone)
            .filter_map(|(number, line)| Some((number, line.entry.as_ref()?)))
    }

    pub fn entry(&self, number: usize) -> Option<&Entry> {
        self.lines.get(number)?.entry.as_ref()
    }

    /// The program that looks after an entry; empty for those of the user.
    pub fn keeper(&self, number: usize) -> &'static str {
        self.lines[number].keeper
    }

    pub fn add(&mut self, entry: Entry) -> usize {
        self.lines.push(Line {
            raw: Vec::new(),
            was: None,
            entry: Some(entry),
            keeper: "",
            gone: false,
        });
        self.lines.len() - 1
    }

    pub fn set(&mut self, number: usize, entry: Entry) {
        if self.lines[number].keeper.is_empty() {
            self.lines[number].entry = Some(entry);
        }
    }

    pub fn remove(&mut self, number: usize) {
        if self.lines[number].keeper.is_empty() {
            self.lines[number].gone = true;
        }
    }

    pub fn changes(&self) -> usize {
        self.lines.iter().filter(|line| line.changed()).count()
    }

    fn written(&self, line: &Line) -> Vec<u8> {
        let entry = line.entry.clone().unwrap_or_default();
        let text = decode(&line.raw, self.utf8);
        let body = text.trim_end_matches(['\r', '\n']);
        let end = match text.is_empty() {
            true => self.end,
            false => &text[body.len()..],
        };
        let was = line.was.clone().unwrap_or_default();
        let only_switched = Entry {
            on: was.on,
            ..entry.clone()
        } == was;
        let text = if only_switched && !text.is_empty() {
            let mark = if body.starts_with('\u{FEFF}') {
                "\u{FEFF}"
            } else {
                ""
            };
            let body = &body[mark.len()..];
            if entry.on {
                format!("{mark}{}", body.trim_start_matches(['#', ' ', '\t']))
            } else {
                format!("{mark}# {body}")
            }
        } else {
            let off = if entry.on { "" } else { "# " };
            let text = format!("{off}{:<15} {}", entry.address, entry.names);
            if entry.note.is_empty() {
                text
            } else {
                format!("{text}  # {}", entry.note)
            }
        };
        encode(&(text + end), self.utf8)
    }

    /// The file with the changes in it, as another program may have left it meanwhile. None when a line that was changed
    /// is no longer there.
    pub fn applied(&self, file: &[u8]) -> Option<Vec<u8>> {
        let (new, mut changed): (Vec<_>, Vec<_>) = self
            .lines
            .iter()
            .filter(|line| line.changed())
            .partition(|line| line.raw.is_empty());
        let mut result = Vec::with_capacity(file.len() + 200);
        for raw in lines(file) {
            match changed.iter().position(|line| line.raw == raw) {
                Some(place) => {
                    let line = changed.remove(place);
                    if !line.gone {
                        result.extend(self.written(line));
                    }
                }
                None => result.extend(raw),
            }
        }
        if !changed.is_empty() {
            return None;
        }
        for line in new {
            if !result.is_empty() && !result.ends_with(b"\n") {
                result.extend(self.end.as_bytes());
            }
            result.extend(self.written(line));
        }
        Some(result)
    }

    /// A name that leads to several addresses: only the first one counts.
    pub fn doubled(&self) -> Option<String> {
        let mut seen: HashMap<(String, bool), &str> = HashMap::new();
        for (_, entry) in self.entries().filter(|(_, entry)| entry.on) {
            for name in entry.names.split(' ') {
                let key = (name.to_ascii_lowercase(), entry.address.contains(':'));
                let first = seen.entry(key).or_insert(&entry.address);
                if *first != entry.address {
                    return Some(name.to_owned());
                }
            }
        }
        None
    }
}

/// What the user has typed, as an entry, or what is wrong with it.
pub fn typed(address: &str, names: &str, note: &str) -> Result<Entry, String> {
    let address = address.trim();
    if address.parse::<IpAddr>().is_err() {
        return Err(if address.is_empty() {
            "先填 IP 地址，例如 127.0.0.1".into()
        } else {
            format!("“{address}”不是 IP 地址，要像 127.0.0.1 这样")
        });
    }
    let mut list: Vec<&str> = Vec::new();
    for name in names.split(|letter: char| letter.is_whitespace() || ",;，；、".contains(letter))
    {
        // An address copied from a browser: only the name of the computer in it counts.
        let name = name.split_once("://").map_or(name, |(_, rest)| rest);
        let name = name.split(['/', ':', '?']).next().unwrap_or_default();
        if name.is_empty() || list.contains(&name) {
            continue;
        }
        if !valid(name) {
            return Err(format!(
                "“{name}”不能当域名，只能用英文字母、数字、点和横线"
            ));
        }
        list.push(name);
    }
    if list.is_empty() {
        return Err("还没填域名，例如 api.example.com".into());
    }
    if list.len() > NAMES {
        return Err(format!(
            "一条最多 {NAMES} 个域名，后面的 Windows 不认，请分成几条"
        ));
    }
    Ok(Entry {
        on: true,
        address: address.to_owned(),
        names: list.join(" "),
        note: note
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .replace('#', ""),
    })
}

/// Tells one content from another, so that the program with administrator rights writes what was agreed to.
pub fn mark(bytes: &[u8]) -> String {
    let mut hash = [0u8; 32];
    unsafe {
        BCryptHash(
            BCRYPT_SHA256_ALG_HANDLE,
            std::ptr::null(),
            0,
            bytes.as_ptr(),
            bytes.len() as u32,
            hash.as_mut_ptr(),
            hash.len() as u32,
        )
    };
    hash.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Writes the file in its place: a new one instead would lose who may read it, which other programs need.
pub fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let rights = fs::metadata(path).map(|data| data.permissions());
    let locked = rights.as_ref().is_ok_and(|rights| rights.readonly());
    if let (true, Ok(rights)) = (locked, &rights) {
        let mut open = rights.clone();
        #[expect(clippy::permissions_set_readonly_false)]
        open.set_readonly(false);
        fs::set_permissions(path, open)?;
    }
    let result = fs::write(path, bytes);
    if let (true, Ok(rights)) = (locked, rights) {
        fs::set_permissions(path, rights)?;
    }
    result?;
    if fs::read(path)? != bytes {
        return Err(io::Error::other("written, but it reads differently"));
    }
    Ok(())
}

/// Keeps the file as it is now under the time of today. The oldest copies go.
pub fn back_up(folder: &Path, bytes: &[u8]) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let mut now = SYSTEMTIME::default();
    unsafe { GetLocalTime(&mut now) };
    let name = format!(
        "hosts-{}{:02}{:02}-{:02}{:02}{:02}",
        now.wYear, now.wMonth, now.wDay, now.wHour, now.wMinute, now.wSecond
    );
    let copy = folder.join(&name);
    // The older one of two in the same second.
    if !copy.exists() {
        fs::write(copy, bytes)?;
    }
    let own = |other: &String| {
        let form = |text: &str| text.replace(|letter: char| letter.is_ascii_digit(), "0");
        form(other) == form(&name)
    };
    let names = fs::read_dir(folder)?.flatten();
    let names = names.map(|item| item.file_name().to_string_lossy().into_owned());
    let mut copies: Vec<String> = names.filter(own).collect();
    copies.sort();
    for name in copies.iter().rev().skip(BACKUPS) {
        fs::remove_file(folder.join(name))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As it is on a computer with Tailscale.
    const FILE: &str = "# Copyright (c) 1993-2009 Microsoft Corp.\r\n#\r\n\
        #      102.54.94.97     rhino.acme.com          # source server\r\n\
        #\t127.0.0.1       localhost\r\n\
        10.0.0.5\tapi.test   web.test\t# 测试环境\r\n\
        #   192.168.1.8   old.test\r\n\
        \r\n\
        # TailscaleHostsSectionStart\r\n\
        100.101.102.103 desktop.tail3.ts.net. desktop\r\n\
        # TailscaleHostsSectionEnd\r\n\
        # 这一行只是说明";

    fn named(names: &str) -> Entry {
        typed("127.0.0.1", names, "").unwrap()
    }

    #[test]
    fn entries_are_found_among_other_lines() {
        let hosts = Hosts::new(FILE.as_bytes());
        let found: Vec<(bool, &str, &str, &str)> = hosts
            .entries()
            .map(|(_, entry)| {
                let Entry {
                    on,
                    address,
                    names,
                    note,
                } = entry;
                (*on, address.as_str(), names.as_str(), note.as_str())
            })
            .collect();
        assert_eq!(
            found,
            [
                (true, "10.0.0.5", "api.test web.test", "测试环境"),
                (false, "192.168.1.8", "old.test", ""),
                (true, "100.101.102.103", "desktop.tail3.ts.net. desktop", ""),
            ]
        );
        let keepers: Vec<_> = hosts
            .entries()
            .map(|(number, _)| hosts.keeper(number))
            .collect();
        assert_eq!(keepers, ["", "", "Tailscale"]);
        assert_eq!(hosts.changes(), 0);
        assert_eq!(hosts.applied(FILE.as_bytes()).unwrap(), FILE.as_bytes());
    }

    #[test]
    fn only_what_was_changed_is_written_anew() {
        let mut hosts = Hosts::new(FILE.as_bytes());
        let numbers: Vec<usize> = hosts.entries().map(|(number, _)| number).collect();
        for &number in &numbers {
            let entry = hosts.entry(number).unwrap().clone();
            hosts.set(
                number,
                Entry {
                    on: !entry.on,
                    ..entry
                },
            );
        }
        // The one of Tailscale stays.
        assert_eq!(hosts.changes(), 2);
        hosts.add(typed("127.0.0.1", "new.test", "新的").unwrap());
        let written = String::from_utf8(hosts.applied(FILE.as_bytes()).unwrap()).unwrap();
        let expected = FILE
            .replace("10.0.0.5\t", "# 10.0.0.5\t")
            .replace("#   192.168.1.8", "192.168.1.8")
            + "\r\n127.0.0.1       new.test  # 新的\r\n";
        assert_eq!(written, expected);
        // Switched twice is as before.
        let entry = hosts.entry(numbers[0]).unwrap().clone();
        hosts.set(numbers[0], Entry { on: true, ..entry });
        assert_eq!(hosts.changes(), 2);
    }

    #[test]
    fn changes_go_into_a_file_that_another_program_has_written_meanwhile() {
        let mut hosts = Hosts::new(b"127.0.0.1 a.test\n127.0.0.1 b.test\n");
        let mut entry = named("c.test");
        entry.on = false;
        hosts.set(0, entry);
        hosts.remove(1);
        let added = hosts.add(named("d.test"));
        hosts.add(named("e.test"));
        hosts.remove(added);
        assert_eq!(hosts.changes(), 3);
        let file = b"# new\n127.0.0.1 b.test\n127.0.0.1 a.test\n1.2.3.4 other\n";
        assert_eq!(
            String::from_utf8(hosts.applied(file).unwrap()).unwrap(),
            "# new\n# 127.0.0.1       c.test\n1.2.3.4 other\n127.0.0.1       e.test\n"
        );
        assert_eq!(hosts.applied(b"127.0.0.1 a.test\n"), None);
    }

    #[test]
    fn the_old_encoding_and_a_mark_at_the_start_are_kept() {
        // “本机” in GBK, which is no UTF-8.
        let mut hosts = Hosts::new(b"127.0.0.1 a.test # \xB1\xBE\xBB\xFA\r\n");
        assert!(!hosts.utf8);
        let entry = hosts.entry(0).unwrap().clone();
        hosts.set(0, Entry { on: false, ..entry });
        let written = hosts
            .applied(b"127.0.0.1 a.test # \xB1\xBE\xBB\xFA\r\n")
            .unwrap();
        if unsafe { GetACP() } == 936 {
            assert_eq!(hosts.entry(0).unwrap().note, "本机");
            assert_eq!(written, b"# 127.0.0.1 a.test # \xB1\xBE\xBB\xFA\r\n");
        }
        let mut hosts = Hosts::new("\u{FEFF}127.0.0.1 a.test".as_bytes());
        let entry = hosts.entry(0).unwrap().clone();
        hosts.set(0, Entry { on: false, ..entry });
        let written = hosts
            .applied("\u{FEFF}127.0.0.1 a.test".as_bytes())
            .unwrap();
        assert_eq!(written, "\u{FEFF}# 127.0.0.1 a.test".as_bytes());
    }

    #[test]
    fn what_is_typed_is_put_in_order_or_refused() {
        let entry = typed(
            " 10.0.2.2 ",
            "https://Api.test:8080/v1?q=1，web.test web.test",
            " a # b\n",
        )
        .unwrap();
        assert_eq!(
            (entry.address.as_str(), entry.names.as_str()),
            ("10.0.2.2", "Api.test web.test")
        );
        assert_eq!(entry.note, "a  b");
        assert!(typed("::1", "a_b.test", "").is_ok());
        for (address, names, expected) in [
            ("", "a.test", "先填"),
            ("256.0.0.1", "a.test", "不是 IP"),
            ("127.0.0.1", " ", "还没填域名"),
            ("127.0.0.1", "中文.test", "不能当域名"),
            ("127.0.0.1", "a b c d e f g h i j", "最多 9 个"),
        ] {
            let problem = typed(address, names, "").unwrap_err();
            assert!(problem.contains(expected), "{problem}");
        }
    }

    #[test]
    fn a_name_with_two_addresses_is_noticed() {
        let doubled = |text: &str| Hosts::new(text.as_bytes()).doubled();
        assert_eq!(doubled("1.1.1.1 a b\n2.2.2.2 c B").as_deref(), Some("B"));
        assert_eq!(doubled("1.1.1.1 a\n#2.2.2.2 a\n::1 a\n1.1.1.1 a"), None);
    }

    #[test]
    fn a_locked_file_is_written_and_stays_locked() {
        let folder = std::env::temp_dir().join(format!("desktop-screen-{}", std::process::id()));
        for number in 0..BACKUPS + 3 {
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join(format!("hosts-20200101-0000{number:02}")), "").unwrap();
        }
        let path = folder.join("hosts");
        fs::write(&path, "old").unwrap();
        let mut rights = fs::metadata(&path).unwrap().permissions();
        rights.set_readonly(true);
        fs::set_permissions(&path, rights.clone()).unwrap();
        write(&path, b"new").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"new");
        assert!(fs::metadata(&path).unwrap().permissions().readonly());
        // One soon after the other: both are kept, or the first.
        back_up(&folder, b"new").unwrap();
        back_up(&folder, b"newer").unwrap();
        let files = fs::read_dir(&folder).unwrap().flatten();
        let files: Vec<_> = files.map(|file| fs::read(file.path()).unwrap()).collect();
        // The copies and the file itself, which is none.
        assert_eq!(files.len(), BACKUPS + 1);
        assert_eq!(files.iter().filter(|file| *file == b"new").count(), 2);
        #[expect(clippy::permissions_set_readonly_false)]
        rights.set_readonly(false);
        fs::set_permissions(&path, rights).unwrap();
        fs::remove_dir_all(&folder).unwrap();
        assert_eq!(mark(b"abc")[..8], *"ba7816bf");
    }
}
