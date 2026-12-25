//! What the computers tell each other about shared files, and what a difference between them means.
//!
//! The server keeps two kinds of things, both unreadable to it: entries, each a small envelope with one record, and
//! objects, the content of files in numbered parts. Every format here is fixed, as all computers have to read it.

use std::collections::HashSet;
use std::io;

use base64::{engine::general_purpose::STANDARD, Engine};
use flate2::Compression;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::blobs::{self, keyed_id, keyed_key, Key};
use crate::files::{gunzip, gzip};

const LABEL: &str = "tnotes-files-v1";
/// The limits of the server.
pub const MOST_PARTS: u64 = 16_384;
const LARGEST_PART: u64 = 4 * 1024 * 1024;
/// What a part grows by when it is encrypted: nonce, tag and the byte that says how it is packed.
const EXTRA: u64 = 12 + 16 + 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Record {
    Folder(Folder),
    File(File),
    Machine(Machine),
    /// From a newer version of this program.
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Folder {
    pub name: String,
    /// New files come to every computer by themselves; otherwise each is downloaded when somebody wants it.
    pub auto: bool,
    pub order: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct File {
    pub folder: String,
    /// Below the folder, with '/' between the names.
    pub path: String,
    pub size: u64,
    /// When it was last changed, and when it was put into the folder: milliseconds since 1970.
    pub time: i64,
    pub added: i64,
    pub hash: String,
    /// The size of its parts, all but the last.
    pub part: u32,
    /// The computer that put it there.
    pub by: String,
    /// The company's file protection has encrypted it, so other computers may not be able to open it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Machine {
    pub name: String,
    pub seen: i64,
    /// The files it has, as one mark each. Travels beside the record, in the saved state it is base64.
    #[serde(default, skip_serializing_if = "Vec::is_empty", with = "as_base64")]
    pub has: Vec<u8>,
}

mod as_base64 {
    use super::*;

    pub fn serialize<S: serde::Serializer>(bytes: &[u8], to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(&STANDARD.encode(bytes))
    }

    pub fn deserialize<'a, D: serde::Deserializer<'a>>(from: D) -> Result<Vec<u8>, D::Error> {
        let text = String::deserialize(from)?;
        STANDARD.decode(text).map_err(serde::de::Error::custom)
    }
}

/// Six bytes that stand for one version of one file.
pub type Mark = [u8; 6];

pub fn mark(id: &str, hash: &str) -> Mark {
    let hash = blobs::sha256(format!("{id}:{hash}").as_bytes());
    std::array::from_fn(|i| u8::from_str_radix(&hash[2 * i..2 * i + 2], 16).unwrap())
}

pub fn marks(has: &[u8]) -> HashSet<Mark> {
    has.as_chunks().0.iter().copied().collect()
}

/// Windows does not tell names apart by case, so an id does not either.
pub fn file_id(key: &Key, folder: &str, path: &str) -> String {
    keyed_id(
        key,
        &format!("{LABEL}:file:{folder}:{}", path.to_lowercase()),
    )
}

/// Two computers that make a folder of the same name make the same folder. `n` tells later ones apart whose name
/// was used before by a folder that is called something else now.
pub fn folder_id(key: &Key, name: &str, n: u32) -> String {
    keyed_id(key, &format!("{LABEL}:folder:{}:{n}", name.to_lowercase()))
}

pub fn machine_id(key: &Key, machine: &str) -> String {
    keyed_id(key, &format!("{LABEL}:machine:{machine}"))
}

pub fn seal(key: &Key, vault: &str, id: &str, record: &Record) -> io::Result<Value> {
    let mut record = record.clone();
    let has = match &mut record {
        Record::Machine(machine) => std::mem::take(&mut machine.has),
        _ => Vec::new(),
    };
    let bound = format!("{LABEL}:{vault}:{id}");
    blobs::envelope(key, &bound, &blobs::pack(&record, &has)?)
}

pub fn unseal(key: &Key, vault: &str, id: &str, envelope: &Value) -> Option<Record> {
    let plain = blobs::open_envelope(key, &format!("{LABEL}:{vault}:{id}"), envelope)?;
    let (record, has) = blobs::unpack(&plain)?;
    let mut record = serde_json::from_value(record).ok()?;
    match &mut record {
        Record::Machine(machine) => machine.has = has.to_vec(),
        Record::Folder(folder) if !valid_name(&folder.name) => return None,
        Record::File(file) if !valid_path(&file.path) || !valid_hash(&file.hash) => return None,
        _ => {}
    }
    Some(record)
}

fn valid_hash(hash: &str) -> bool {
    hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The content of a file as the server keeps it. The same content makes the same object, so a file that is renamed
/// or copied is not sent again.
#[derive(Clone)]
pub struct Content {
    pub id: String,
    pub parts: u32,
    key: Key,
    bound: String,
}

impl Content {
    /// None for an empty file, which needs none.
    pub fn of(key: &Key, vault: &str, file: &File) -> Option<Self> {
        if file.size == 0 || file.part == 0 {
            return None;
        }
        let id = keyed_id(key, &format!("{LABEL}:object:{}:{}", file.hash, file.part));
        Some(Self {
            parts: file.size.div_ceil(u64::from(file.part)).try_into().ok()?,
            key: keyed_key(key, &format!("{LABEL}:key:{id}")),
            bound: format!("{LABEL}:{vault}:{id}"),
            id,
        })
    }

    pub fn seal(&self, n: u32, data: &[u8]) -> io::Result<Vec<u8>> {
        // Logs shrink to a tenth, which matters on a slow line; packages and pictures do not.
        let packed = gzip(data, Compression::fast())?;
        let (how, data) = if packed.len() < data.len() / 10 * 9 {
            (1, &packed[..])
        } else {
            (0, data)
        };
        let plain = [&[how], data].concat();
        let (nonce, sealed) = blobs::encrypt(&self.key, &format!("{}:{n}", self.bound), &plain)?;
        Ok([&nonce[..], &sealed].concat())
    }

    pub fn open(&self, n: u32, sealed: &[u8]) -> Option<Vec<u8>> {
        let (nonce, data) = sealed.split_first_chunk()?;
        let bound = format!("{}:{n}", self.bound);
        let plain = blobs::decrypt(&self.key, &bound, nonce, data)?;
        match plain.split_first()? {
            (0, data) => Some(data.to_vec()),
            (1, packed) => {
                let mut data = Vec::new();
                gunzip(packed, &mut data).ok()?;
                Some(data)
            }
            _ => None,
        }
    }
}

/// Small parts, so that little is lost when the line breaks. None when the file is too large to be shared.
pub fn part_size(size: u64) -> Option<u32> {
    let mut part = 512 * 1024;
    while part < LARGEST_PART && size.div_ceil(part) > MOST_PARTS / 2 {
        part *= 2;
    }
    (size.div_ceil(part) <= MOST_PARTS).then_some(part as u32)
}

/// The most room a file's content can take on the server.
pub fn sealed_size(size: u64, parts: u32) -> u64 {
    size + u64::from(parts) * EXTRA
}

/// A name Windows can give a file. Records come from the user's own computers, but nothing in them may ever lead
/// out of the folder.
pub fn valid_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").trim_end();
    let port = |prefix: &str| {
        let number = stem
            .get(..3)
            .filter(|start| start.eq_ignore_ascii_case(prefix));
        number.is_some() && stem.len() == 4 && stem.as_bytes()[3].is_ascii_digit()
    };
    let reserved = ["con", "prn", "aux", "nul"];
    !name.is_empty()
        && name.encode_utf16().count() <= 240
        && !name.ends_with(['.', ' '])
        && !name.contains(|c: char| c < ' ' || r#"<>:"/\|?*"#.contains(c))
        && !reserved.iter().any(|word| stem.eq_ignore_ascii_case(word))
        && !port("com")
        && !port("lpt")
}

pub fn valid_path(path: &str) -> bool {
    path.encode_utf16().count() <= 1000 && path.split('/').all(valid_name)
}

/// Files that are only there while some program works.
pub fn passing(name: &str) -> bool {
    let name = name.to_lowercase();
    let endings = [".tmp", ".crdownload", ".part", ".partial", ".download"];
    name.starts_with("~$")
        || ["thumbs.db", "desktop.ini"].contains(&name.as_str())
        || endings.iter().any(|ending| name.ends_with(ending))
}

/// "a/b.txt" becomes "a/b 的副本.txt", then "a/b 的副本 2.txt".
pub fn copy_name(path: &str, n: u32) -> String {
    let name = path.rfind('/').map_or(0, |at| at + 1);
    let end = path[name..].rfind('.').filter(|at| *at > 0);
    let end = end.map_or(path.len(), |at| name + at);
    let number = if n > 1 {
        format!(" {n}")
    } else {
        String::new()
    };
    format!("{} 的副本{number}{}", &path[..end], &path[end..])
}

/// Windows does not tell names apart by case.
pub fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// The name at the end of a path.
pub fn last(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// What the server knows of a file.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Remote<'a> {
    Unknown,
    Deleted,
    Has(&'a str),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Rest,
    /// Both sides have the same content.
    Agree,
    Send,
    Fetch,
    /// It is there for whoever asks for it.
    Offer,
    /// Deleted elsewhere and unchanged here.
    Remove,
    /// Changed on both sides: both versions stay, the one here under another name.
    Split,
}

/// What to do about one file. `local` is its content here, `base` the content both sides had when they last agreed.
/// A file deleted in the folder on one computer goes nowhere else; deleting it everywhere is asked for in the window.
pub fn step(
    local: Option<&str>,
    base: Option<&str>,
    remote: Remote,
    auto: bool,
    wanted: bool,
) -> Step {
    let fetch = |new: bool| {
        if wanted || (auto && new) {
            Step::Fetch
        } else {
            Step::Offer
        }
    };
    match (local, remote) {
        // What was removed here stays away until there is a new version of it.
        (None, Remote::Has(hash)) => fetch(base != Some(hash)),
        (None, _) => Step::Rest,
        (Some(local), Remote::Has(hash)) if local == hash => Step::Agree,
        (Some(_), Remote::Has(hash)) if base == Some(hash) => Step::Send,
        (Some(local), Remote::Has(_)) if base == Some(local) => fetch(true),
        (Some(_), Remote::Has(_)) => Step::Split,
        (Some(local), Remote::Deleted) if base == Some(local) => Step::Remove,
        (Some(_), _) => Step::Send,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key() -> Key {
        Key::new(std::array::from_fn(|i| i as u8))
    }

    fn file(size: u64) -> File {
        File {
            folder: "folder".into(),
            path: "日志/net.log".into(),
            size,
            time: 1,
            added: 2,
            hash: "ab".repeat(32),
            part: part_size(size).unwrap(),
            by: "machine".into(),
            locked: false,
        }
    }

    // Other computers may run an older version: these must never change.
    #[test]
    fn formats_stay_the_same() {
        let key = key();
        let ids = [
            file_id(&key, "folder", "A/b.TXT"),
            folder_id(&key, "安装包", 0),
            machine_id(&key, "machine"),
            Content::of(&key, "vault", &file(5)).unwrap().id,
        ];
        assert_eq!(ids[0], file_id(&key, "folder", "a/B.txt"));
        let expected = [
            "fe8c135a-329a-4be1-a7ac-7b9d52bfa812",
            "c7b15a92-6879-4e9c-b09b-493cd876ad88",
            "37eb895b-0f83-49a8-b2b8-7c706642b90f",
            "2a988276-82f1-4469-8085-e0e8a99456a6",
        ];
        assert_eq!(ids, expected);
        assert_eq!(mark("id", "hash"), [240, 179, 19, 96, 119, 54]);
        let record = Record::File(file(5));
        let json = r#"{"kind":"file","folder":"folder","path":"日志/net.log","size":5,"time":1,"added":2,"hash":"#;
        assert!(serde_json::to_string(&record).unwrap().starts_with(json));
        let newer: Record = serde_json::from_str(r#"{"kind":"note","text":"x"}"#).unwrap();
        assert_eq!(newer, Record::Unknown);
    }

    #[test]
    fn records_open_only_where_they_belong() {
        let key = key();
        let machine = Machine {
            name: "PC".into(),
            seen: 5,
            has: mark("a", "b").to_vec(),
        };
        for record in [Record::File(file(5)), Record::Machine(machine)] {
            let sealed = seal(&key, "vault", "id", &record).unwrap();
            assert_eq!(unseal(&key, "vault", "id", &sealed), Some(record));
            assert_eq!(unseal(&key, "vault", "other", &sealed), None);
            assert_eq!(unseal(&key, "other", "id", &sealed), None);
        }
        for path in [
            "../x",
            "a//b",
            "c:x",
            "a/../../b",
            "nul",
            "a/COM1.txt",
            "a.",
            "",
        ] {
            let record = Record::File(File {
                path: path.into(),
                ..file(5)
            });
            let sealed = seal(&key, "vault", "id", &record).unwrap();
            assert_eq!(unseal(&key, "vault", "id", &sealed), None, "{path}");
        }
        for name in [
            "计划.docx",
            ".gitignore",
            "a b.txt",
            "com10.txt",
            "console",
            "nullable.kt",
        ] {
            assert!(valid_name(name), "{name}");
        }
    }

    #[test]
    fn parts_carry_the_content() {
        let content = Content::of(&key(), "vault", &file(1_200_000)).unwrap();
        assert_eq!(content.parts, 3);
        let text = b"2026-12-25 10:00:00 connected\n".repeat(4000);
        let sealed = content.seal(1, &text).unwrap();
        assert!(sealed.len() < text.len() / 5);
        assert_eq!(content.open(1, &sealed), Some(text));
        assert_eq!(content.open(2, &sealed), None);
        let mut noise = vec![0; 100_000];
        getrandom::fill(&mut noise).unwrap();
        let sealed = content.seal(0, &noise).unwrap();
        assert_eq!(sealed.len() as u64, sealed_size(100_000, 1));
        assert_eq!(content.open(0, &sealed), Some(noise));
        assert!(Content::of(&key(), "vault", &file(0)).is_none());

        const GB: u64 = 1024 * 1024 * 1024;
        assert_eq!(part_size(GB), Some(512 * 1024));
        assert_eq!(part_size(8 * GB), Some(1024 * 1024));
        assert_eq!(part_size(64 * GB), Some(4 * 1024 * 1024));
        assert_eq!(part_size(65 * GB), None);
    }

    #[test]
    fn every_difference_has_one_answer() {
        use Remote::{Deleted, Has, Unknown};
        let (a, b, c) = (Some("a"), Some("b"), Some("c"));
        for (local, base, remote, auto, on_demand) in [
            // Not here.
            (None, None, Unknown, Step::Rest, Step::Rest),
            (None, a, Deleted, Step::Rest, Step::Rest),
            (None, None, Has("a"), Step::Fetch, Step::Offer),
            // Removed here, then changed elsewhere.
            (None, a, Has("a"), Step::Offer, Step::Offer),
            (None, a, Has("b"), Step::Fetch, Step::Offer),
            // Here.
            (a, None, Unknown, Step::Send, Step::Send),
            (a, a, Unknown, Step::Send, Step::Send),
            (a, None, Has("a"), Step::Agree, Step::Agree),
            (a, b, Has("a"), Step::Agree, Step::Agree),
            // Changed here, changed elsewhere, changed on both sides.
            (b, a, Has("a"), Step::Send, Step::Send),
            (a, a, Has("b"), Step::Fetch, Step::Offer),
            (b, a, Has("c"), Step::Split, Step::Split),
            (b, None, Has("c"), Step::Split, Step::Split),
            // Deleted elsewhere: a change made here is worth more.
            (a, a, Deleted, Step::Remove, Step::Remove),
            (b, a, Deleted, Step::Send, Step::Send),
            (c, None, Deleted, Step::Send, Step::Send),
        ] {
            let case = format!("{local:?} {base:?} {remote:?}");
            assert_eq!(step(local, base, remote, true, false), auto, "{case}");
            assert_eq!(step(local, base, remote, false, false), on_demand, "{case}");
            // Asked for: it comes whatever the folder does.
            let asked = step(local, base, remote, false, true);
            let expected = if on_demand == Step::Offer {
                Step::Fetch
            } else {
                on_demand
            };
            assert_eq!(asked, expected, "{case}");
        }
    }

    #[test]
    fn copies_get_names_of_their_own() {
        assert_eq!(copy_name("a.b/计划.docx", 1), "a.b/计划 的副本.docx");
        assert_eq!(copy_name("a.b/README", 2), "a.b/README 的副本 2");
        assert_eq!(copy_name(".env", 1), ".env 的副本");
        assert!(passing("~$计划.docx") && passing("Thumbs.db") && passing("x.apk.crdownload"));
        assert!(!passing("tmp.txt"));
    }
}
