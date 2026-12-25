//! AI conversation records sync. The records folder holds one gzip file per conversation (<records>\sessions);
//! this copies them between computers through the notes server's blob store, encrypted with the vault key, so
//! the server only ever sees ciphertext. The blob listing carries only ids, revisions and sizes, and a session
//! is downloaded only after it changed.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io;
use std::path::Path;

use axum::http::Method;
use chrono::{SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::blobs::{self, session_id, sha256, Key, SLICE};
use crate::files;
use crate::grammar::{self, Grammar};

/// What the sync needs from the back end around it.
pub trait Host {
    /// The remembered login, or why the records cannot be synced now.
    fn credentials(&self) -> Result<Credentials, &'static str>;
    /// Fails only when the server cannot be reached.
    fn request(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
        token: Option<&str>,
    ) -> io::Result<(u16, Value)>;
}

pub struct Credentials {
    pub key: Key,
    pub auth: String,
    pub vault: String,
    pub name: String,
}

/// Why a sync ended early.
pub enum Stop {
    /// The server asks to wait a little.
    Busy,
    /// There is nothing to sync with: a login or a newer server is missing.
    Off(String),
    /// The server refused something.
    Refused(String),
    Failed(io::Error),
}

impl From<io::Error> for Stop {
    fn from(error: io::Error) -> Self {
        Self::Failed(error)
    }
}

/// sync-status.json, which the AI records window shows.
#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct Status {
    updated: String,
    uploaded: usize,
    downloaded: usize,
    codex: usize,
    state: &'static str,
    message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    stored: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    limit: Option<u64>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    more: bool,
    // Why the grammar lessons were not synced, so a failing step can be looked into.
    #[serde(skip_serializing_if = "Option::is_none")]
    grammar: Option<String>,
    last_success: Value,
}

/// sync-state.json: what this computer has sent and seen.
#[derive(Serialize, Deserialize)]
struct State {
    version: u32,
    vault: Option<String>,
    files: BTreeMap<String, Synced>,
    seen: BTreeMap<String, u64>,
}

#[derive(Serialize, Deserialize)]
struct Synced {
    size: u64,
    mtime: f64,
    hash: String,
    parts: Vec<String>,
}

struct Changed {
    session: String,
    bytes: Vec<u8>,
    synced: Synced,
}

/// One version of a session on the server, put together from its parts.
#[derive(Default)]
struct Version {
    parts: u64,
    size: u64,
    slices: BTreeMap<u64, Vec<u8>>,
    revs: Vec<(String, u64)>,
}

/// A blob's revision, and its content if this vault's key opens it.
pub type Blob = (u64, Option<Vec<u8>>);

/// The blob store, signed in to when it is first needed.
pub struct Session<'a> {
    host: &'a dyn Host,
    login: Credentials,
    token: Option<String>,
    remote: HashMap<String, u64>,
}

/// Syncs once and writes the outcome to sync-status.json. `exported` tells how many conversations were just taken
/// over from Codex: the window reloads when the status says so. Returns whether to go on in a minute.
pub fn run(root: &Path, grammar: &Grammar, host: &dyn Host, exported: usize) -> bool {
    let file = root.join("sync-status.json");
    let report = |mut status: Status| {
        status.updated = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);
        status.codex = exported;
        status.last_success = if status.state == "ok" {
            json!(status.updated)
        } else {
            let previous: Value = files::json(&file).unwrap_or_default();
            previous["lastSuccess"].clone()
        };
        if let Ok(json) = serde_json::to_vec(&status) {
            let _ = files::replace(&file, &json);
        }
    };
    let ended = |state, message: &str| Status {
        state,
        message: message.to_owned(),
        ..Status::default()
    };
    let status = match synchronize(root, grammar, host, &report) {
        Ok(status) => status,
        Err(Stop::Off(reason)) => ended("off", &reason),
        Err(Stop::Refused(reason)) => ended("error", &reason),
        Err(Stop::Busy) => Status {
            more: true,
            ..ended("error", "服务器繁忙，稍后自动继续同步")
        },
        Err(Stop::Failed(_)) => ended("error", "同步服务器暂时无法连接，稍后自动重试"),
    };
    let more = status.more;
    report(status);
    more
}

fn synchronize(
    root: &Path,
    grammar: &Grammar,
    host: &dyn Host,
    report: &dyn Fn(Status),
) -> Result<Status, Stop> {
    let sessions = root.join("sessions");
    fs::create_dir_all(&sessions)?;
    let login = host.credentials();
    let login = login.map_err(|reason| Stop::Off(reason.to_owned()))?;
    let file = root.join("sync-state.json");
    // For another vault, what this computer knew about the server no longer applies.
    let known = files::json(&file).filter(|state: &State| {
        state.version == 1 && state.vault.as_deref() == Some(login.vault.as_str())
    });
    let mut state = known.unwrap_or_else(|| State {
        version: 1,
        vault: Some(login.vault.clone()),
        files: BTreeMap::new(),
        seen: BTreeMap::new(),
    });
    let changed = state.changed(&sessions)?;
    let mut server = Session {
        host,
        login,
        token: None,
        remote: HashMap::new(),
    };
    let (mut stored, mut limit) = server.list()?;

    // A first upload can take minutes, so the window says it is under way.
    if !changed.is_empty() {
        report(Status {
            state: "running",
            message: format!("正在上传 {} 个会话到服务器…", changed.len()),
            ..Status::default()
        });
    }
    let uploaded = changed.len();
    for item in changed {
        state.upload(&mut server, item)?;
        state.save(&file)?;
    }

    let (downloaded, more) = state.download(&mut server, &sessions)?;
    state.save(&file)?;

    // Lessons are taken from the archives, those just downloaded included. A full server stops the sync with its
    // message; a busy one or a broken book only waits for the next sync.
    let mut problem = None;
    let mut published = false;
    if !more {
        match grammar.sync(&mut server) {
            Ok(written) => published = written,
            Err(Stop::Busy) => problem = Some("服务器繁忙".to_owned()),
            Err(Stop::Failed(error)) => problem = Some(error.to_string()),
            Err(stop) => return Err(stop),
        }
    }
    if uploaded > 0 || published {
        if let Ok(space) = server.list() {
            (stored, limit) = space;
        }
    }
    let message = if more {
        "已同步一部分，稍后自动继续"
    } else {
        "已同步到服务器"
    };
    Ok(Status {
        state: "ok",
        message: message.to_owned(),
        uploaded,
        downloaded,
        stored,
        limit,
        more,
        grammar: problem,
        ..Status::default()
    })
}

impl State {
    fn save(&self, file: &Path) -> Result<(), Stop> {
        let json = serde_json::to_vec(self).map_err(io::Error::from)?;
        // Most syncs change nothing.
        if fs::read(file).is_ok_and(|saved| saved == json) {
            return Ok(());
        }
        Ok(files::replace(file, &json)?)
    }

    /// Sessions that changed here since the last sync.
    fn changed(&mut self, sessions: &Path) -> io::Result<Vec<Changed>> {
        let mut changed = Vec::new();
        for file in fs::read_dir(sessions)?.flatten() {
            let name = file.file_name();
            let session = name.to_str().and_then(|name| name.strip_suffix(".json.gz"));
            let Some(session) = session.filter(|session| valid(session)) else {
                continue;
            };
            let Ok((size, mtime)) = file.metadata().map(|meta| files::stamp(&meta)) else {
                continue;
            };
            let known = self.files.get_mut(session);
            // Reading the time back from JSON may be off in its last digit.
            let same = |known: &Synced| known.size == size && (known.mtime - mtime).abs() < 0.01;
            if known.as_deref().is_some_and(same) {
                continue;
            }
            let Ok(bytes) = fs::read(file.path()) else {
                continue;
            };
            let hash = sha256(&bytes);
            if let Some(known) = known.filter(|known| known.hash == hash) {
                (known.size, known.mtime) = (size, mtime);
                continue;
            }
            // A file still being written is picked up next time.
            if files::gunzip(&bytes, &mut io::sink()).is_ok() {
                changed.push(Changed {
                    session: session.to_owned(),
                    bytes,
                    synced: Synced {
                        size,
                        mtime,
                        hash,
                        parts: Vec::new(),
                    },
                });
            }
        }
        Ok(changed)
    }

    /// Sends a session as one or more parts, each part one encrypted blob.
    fn upload(&mut self, server: &mut Session, item: Changed) -> Result<(), Stop> {
        let Changed {
            session,
            bytes,
            mut synced,
        } = item;
        let parts = bytes.chunks(SLICE).count();
        for (part, slice) in bytes.chunks(SLICE).enumerate() {
            let id = session_id(server.key(), &session, part);
            let header = json!({"format": 1, "session": session, "part": part, "parts": parts,
                "hash": synced.hash, "size": bytes.len()});
            let rev = server.put(&id, &blobs::pack(&header, slice)?)?;
            self.seen.insert(id.clone(), rev);
            synced.parts.push(id);
        }
        // Parts left from a longer earlier version are emptied so they stop taking space.
        let earlier = self.files.get(&session);
        let earlier = earlier.map_or(&[][..], |known| &known.parts);
        for (part, id) in earlier.iter().enumerate().skip(parts) {
            let header = json!({"format": 1, "session": session, "part": part, "parts": 0});
            let rev = server.put(id, &blobs::pack(&header, &[])?)?;
            self.seen.insert(id.clone(), rev);
        }
        self.files.insert(session, synced);
        Ok(())
    }

    /// Takes over what other computers changed: all parts of a version first, then the file is written.
    /// Returns how many files were written and whether the server asked to wait before the rest.
    fn download(&mut self, server: &mut Session, sessions: &Path) -> Result<(usize, bool), Stop> {
        let new = |(id, rev): &(&String, &u64)| self.seen.get(*id) != Some(rev);
        let pending = server.remote.iter().filter(new).map(|(id, _)| id.clone());
        let mut pending: Vec<_> = pending.collect();
        if pending.is_empty() {
            return Ok((0, false));
        }
        // The grammar books are blobs too, but of their own kind.
        let books: HashSet<String> = grammar::ids(server.key());
        pending.retain(|id| id != crate::stocks::BLOB && !books.contains(id));

        let mut busy = false;
        let mut versions: BTreeMap<(String, String), Version> = BTreeMap::new();
        for id in pending {
            let (rev, plain) = match server.fetch(&id) {
                Ok(Some(blob)) => blob,
                Ok(None) => continue,
                Err(Stop::Busy) => {
                    busy = true;
                    break;
                }
                Err(stop) => return Err(stop),
            };
            let blob = plain.as_deref().and_then(blobs::unpack).and_then(read);
            // What cannot be read, or names a file outside the folder, is not looked at again.
            let Some(blob) = blob else {
                self.seen.insert(id, rev);
                continue;
            };
            let version = versions.entry((blob.session, blob.hash)).or_default();
            (version.parts, version.size) = (blob.parts, blob.size);
            version.slices.insert(blob.part, blob.slice);
            version.revs.push((id, rev));
        }
        let mut downloaded = 0;
        for ((session, hash), version) in versions {
            // Missing parts are still being uploaded by the other computer: this version is tried again next time.
            if version.slices.len() as u64 != version.parts {
                continue;
            }
            let count = version.slices.len();
            let bytes: Vec<u8> = version.slices.into_values().flatten().collect();
            if bytes.len() as u64 != version.size || sha256(&bytes) != hash {
                continue;
            }
            if files::gunzip(&bytes, &mut io::sink()).is_ok() {
                let file = sessions.join(format!("{session}.json.gz"));
                let local = fs::read(&file).ok().map(|bytes| sha256(&bytes));
                let known = self.files.get(&session).map(|known| &known.hash);
                // A copy changed on this computer and not uploaded yet stays; it is uploaded on the next sync.
                let mine =
                    local.is_some() && local.as_ref() != Some(&hash) && local.as_ref() != known;
                if !mine {
                    if local.as_ref() != Some(&hash) {
                        files::replace(&file, &bytes)?;
                        downloaded += 1;
                    }
                    let (size, mtime) = files::stamp(&fs::metadata(&file)?);
                    let parts = (0..count).map(|part| session_id(server.key(), &session, part));
                    let parts = parts.collect();
                    let synced = Synced {
                        size,
                        mtime,
                        hash,
                        parts,
                    };
                    self.files.insert(session, synced);
                }
            }
            self.seen.extend(version.revs);
        }
        Ok((downloaded, busy))
    }
}

struct Part {
    session: String,
    hash: String,
    part: u64,
    parts: u64,
    size: u64,
    slice: Vec<u8>,
}

fn read((header, slice): (Value, &[u8])) -> Option<Part> {
    let part = Part {
        session: header["session"].as_str()?.to_owned(),
        hash: header["hash"].as_str()?.to_owned(),
        part: header["part"].as_u64()?,
        parts: header["parts"].as_u64()?,
        size: header["size"].as_u64()?,
        slice: slice.to_vec(),
    };
    let hash = part.hash.len() == 64 && part.hash.bytes().all(|b| b.is_ascii_hexdigit());
    let valid = header["format"] == 1 && valid(&part.session) && part.part < part.parts && hash;
    valid.then_some(part)
}

fn valid(session: &str) -> bool {
    let safe = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-';
    (1..=100).contains(&session.len()) && session.bytes().all(safe)
}

impl Session<'_> {
    pub fn key(&self) -> &Key {
        &self.login.key
    }

    pub fn vault(&self) -> &str {
        &self.login.vault
    }

    /// The revision a blob has on the server.
    pub fn rev(&self, id: &str) -> Option<u64> {
        self.remote.get(id).copied()
    }

    fn request(
        &mut self,
        method: Method,
        path: &str,
        body: Option<&Value>,
    ) -> Result<(u16, Value), Stop> {
        let mut renewed = false;
        loop {
            if self.token.is_none() {
                let login = json!({"name": self.login.name, "auth": self.login.auth});
                let request = self
                    .host
                    .request(Method::POST, "/v1/login", Some(&login), None);
                let (status, data) = request?;
                if status != 200 {
                    return Err(refused(status));
                }
                self.token = data["token"].as_str().map(str::to_owned);
            }
            let token = self.token.as_deref();
            let (status, data) = self.host.request(method.clone(), path, body, token)?;
            match status {
                401 if !renewed => {
                    renewed = true;
                    self.token = None;
                }
                429 => return Err(Stop::Busy),
                _ => return Ok((status, data)),
            }
        }
    }

    /// Learns what the server holds. Returns the space used and the limit.
    fn list(&mut self) -> Result<(Option<u64>, Option<u64>), Stop> {
        let (status, data) = self.request(Method::GET, "/v1/blobs", None)?;
        match status {
            200 => {}
            404 => {
                let old = "同步服务器还没升级，AI 记录暂时只保存在本机";
                return Err(Stop::Off(old.to_owned()));
            }
            _ => return Err(refused(status)),
        }
        let items = data["items"].as_array().into_iter().flatten();
        let items = items.filter_map(|item| {
            let id = item["id"].as_str()?.to_owned();
            Some((id, item["rev"].as_u64()?))
        });
        self.remote = items.collect();
        Ok((data["used"].as_u64(), data["limit"].as_u64()))
    }

    /// None when the server has no such blob.
    pub fn fetch(&mut self, id: &str) -> Result<Option<Blob>, Stop> {
        let (status, data) = self.request(Method::GET, &format!("/v1/blobs?id={id}"), None)?;
        match status {
            200 => {}
            404 => return Ok(None),
            _ => return Err(refused(status)),
        }
        let plain = blobs::unseal(self.key(), self.vault(), id, &data["envelope"]);
        Ok(Some((data["rev"].as_u64().unwrap_or(0), plain)))
    }

    /// Writes a blob and returns its new revision.
    pub fn put(&mut self, id: &str, plain: &[u8]) -> Result<u64, Stop> {
        let mut again = true;
        loop {
            let envelope = blobs::seal(self.key(), self.vault(), id, plain)?;
            let base = self.rev(id).unwrap_or(0);
            let body = json!({"id": id, "base": base, "envelope": envelope});
            let (status, data) = self.request(Method::PUT, "/v1/blobs", Some(&body))?;
            match status {
                200 => {
                    let rev = data["rev"].as_u64().unwrap_or(0);
                    self.remote.insert(id.to_owned(), rev);
                    return Ok(rev);
                }
                // Written elsewhere since the listing: write over it at its current revision.
                409 if again => {
                    again = false;
                    let rev = self.fetch(id)?.map_or(0, |(rev, _)| rev);
                    self.remote.insert(id.to_owned(), rev);
                }
                _ => return Err(refused(status)),
            }
        }
    }
}

fn refused(status: u16) -> Stop {
    Stop::Refused(match status {
        413 => "服务器上 AI 记录的空间已满，新内容暂时只保存在本机".to_owned(),
        401 => "同步服务器拒绝了登录，请重新登录随手记".to_owned(),
        _ => format!("同步失败（服务器返回 {status}），稍后自动重试"),
    })
}

#[cfg(test)]
pub mod tests {
    use std::cell::RefCell;
    use std::path::PathBuf;

    use flate2::Compression;

    use super::*;

    /// A server with the blob rules of server.py.
    #[derive(Default)]
    pub struct Server {
        pub blobs: RefCell<BTreeMap<String, (u64, Value)>>,
        pub calls: RefCell<Vec<String>>,
        token: RefCell<u32>,
        pub down: bool,
        outdated: bool,
        // Answers this once it has been asked so often.
        trouble: Option<(usize, u16)>,
    }

    pub fn key() -> Key {
        Key::new([42; 32])
    }

    impl Host for Server {
        fn credentials(&self) -> Result<Credentials, &'static str> {
            Ok(Credentials {
                key: key(),
                auth: "a".repeat(64),
                vault: "vault".into(),
                name: "vault-name".into(),
            })
        }

        fn request(
            &self,
            method: Method,
            path: &str,
            body: Option<&Value>,
            token: Option<&str>,
        ) -> io::Result<(u16, Value)> {
            if self.down {
                return Err(io::ErrorKind::ConnectionRefused.into());
            }
            let name = path.split('=').next().unwrap();
            self.calls.borrow_mut().push(format!("{method} {name}"));
            if let Some((_, status)) = self
                .trouble
                .filter(|(from, _)| self.calls.borrow().len() > *from)
            {
                return Ok((status, Value::Null));
            }
            if path == "/v1/login" {
                let known = body == Some(&json!({"name": "vault-name", "auth": "a".repeat(64)}));
                *self.token.borrow_mut() += 1;
                let token = self.token.borrow().to_string();
                return Ok(if known {
                    (200, json!({ "token": token }))
                } else {
                    (401, Value::Null)
                });
            }
            if self.outdated {
                return Ok((404, Value::Null));
            }
            if token != Some(self.token.borrow().to_string().as_str()) {
                return Ok((401, Value::Null));
            }
            let mut blobs = self.blobs.borrow_mut();
            Ok(match (method, path.split_once("?id="), body) {
                (Method::GET, None, _) => {
                    let items: Vec<_> = blobs
                        .iter()
                        .map(|(id, (rev, _))| json!({"id": id, "rev": rev}))
                        .collect();
                    (
                        200,
                        json!({"items": items, "used": blobs.len(), "limit": 1000}),
                    )
                }
                (Method::GET, Some((_, id)), _) => match blobs.get(id) {
                    Some((rev, envelope)) => (200, json!({"rev": rev, "envelope": envelope})),
                    None => (404, Value::Null),
                },
                (_, _, Some(body)) => {
                    let id = body["id"].as_str().unwrap();
                    assert!(body["envelope"]["data"].as_str().unwrap().len() <= 160_000 / 3 * 4);
                    let rev = blobs.get(id).map_or(0, |(rev, _)| *rev);
                    if body["base"] != rev {
                        return Ok((409, Value::Null));
                    }
                    blobs.insert(id.into(), (rev + 1, body["envelope"].clone()));
                    (200, json!({"rev": rev + 1}))
                }
                _ => (405, Value::Null),
            })
        }
    }

    pub struct Computer {
        dir: tempfile::TempDir,
        pub grammar: Grammar,
    }

    impl Computer {
        pub fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let grammar = Grammar::new(dir.path().to_owned());
            let computer = Self { dir, grammar };
            fs::create_dir(computer.file("").parent().unwrap()).unwrap();
            computer
        }

        pub fn file(&self, session: &str) -> PathBuf {
            let name = format!("{session}.json.gz");
            self.dir.path().join("sessions").join(name)
        }

        pub fn write(&self, session: &str, archive: &Value) -> Vec<u8> {
            let json = archive.to_string();
            let bytes = files::gzip(json.as_bytes(), Compression::fast()).unwrap();
            fs::write(self.file(session), &bytes).unwrap();
            bytes
        }

        fn read(&self, session: &str) -> Vec<u8> {
            fs::read(self.file(session)).unwrap()
        }

        pub fn sessions(&self) -> Vec<String> {
            let files = fs::read_dir(self.dir.path().join("sessions")).unwrap();
            let names = files.map(|file| file.unwrap().file_name().into_string().unwrap());
            let mut names: Vec<_> = names.collect();
            names.sort();
            names
        }

        pub fn sync(&self, server: &Server) -> Value {
            let more = run(self.dir.path(), &self.grammar, server, 0);
            let status: Value = files::json(&self.dir.path().join("sync-status.json")).unwrap();
            assert_eq!(status["more"] == true, more);
            status
        }
    }

    // Compresses little, so that a session needs several blobs.
    fn noise(size: usize) -> Value {
        let mut bytes = vec![0; size];
        getrandom::fill(&mut bytes).unwrap();
        json!(bytes)
    }

    #[test]
    fn two_computers_end_with_the_same_sessions() {
        let server = Server::default();
        let (a, b) = (Computer::new(), Computer::new());
        let big = a.write("session-big", &noise(300_000));
        let small = a.write("session-small", &json!("你好，帮我看看这个问题"));
        assert!(big.len() > 2 * SLICE);
        let status = a.sync(&server);
        assert_eq!(status["state"], "ok");
        assert_eq!(status["uploaded"], 2);
        assert_eq!(status["message"], "已同步到服务器");
        assert_eq!(status["lastSuccess"], status["updated"]);
        let blobs = big.len().div_ceil(SLICE) + 1;
        assert_eq!(status["stored"], blobs);

        assert_eq!(b.sync(&server)["downloaded"], 2);
        assert_eq!(b.read("session-big"), big);
        assert_eq!(b.read("session-small"), small);

        // Nothing changed: no blob is fetched or written again, on either computer.
        server.calls.borrow_mut().clear();
        b.sync(&server);
        a.sync(&server);
        let quiet = ["POST /v1/login", "GET /v1/blobs"].repeat(2);
        assert_eq!(*server.calls.borrow(), quiet);

        // A shorter version empties the parts left over.
        let shrunk = a.write("session-big", &json!("short now"));
        a.sync(&server);
        let blobs = server.blobs.borrow().clone();
        let sizes = blobs
            .values()
            .map(|(_, blob)| blob["data"].as_str().unwrap().len());
        assert!(sizes.filter(|size| *size < 200).count() >= 2);
        assert_eq!(b.sync(&server)["downloaded"], 1);
        assert_eq!(b.read("session-big"), shrunk);

        // A copy changed on B and not synced yet is uploaded there first, over the one from A.
        a.write("session-small", &json!("A version"));
        a.sync(&server);
        let mine = b.write("session-small", &json!("B version, written later"));
        b.sync(&server);
        assert_eq!(b.read("session-small"), mine);
        a.sync(&server);
        assert_eq!(a.read("session-small"), mine);

        // Copied by hand or touched: the same content is not sent again.
        fs::remove_file(b.file("session-small")).unwrap();
        fs::write(b.file("session-small"), &mine).unwrap();
        assert_eq!(b.sync(&server)["uploaded"], 0);
    }

    #[test]
    fn unsafe_and_unfinished_files_are_left_alone() {
        let server = Server::default();
        let (a, b) = (Computer::new(), Computer::new());
        a.write("session-a", &json!("a"));
        // Not valid gzip yet: it waits for the next sync.
        fs::write(a.file("session-new"), [0x1f, 0x8b, 8, 0]).unwrap();
        assert_eq!(a.sync(&server)["uploaded"], 1);

        let slice = files::gzip(b"{}", Compression::fast()).unwrap();
        let place = |id: &str, header: Value| {
            let plain = blobs::pack(&header, &slice).unwrap();
            let sealed = blobs::seal(&key(), "vault", id, &plain).unwrap();
            server.blobs.borrow_mut().insert(id.into(), (1, sealed));
        };
        let header = |session: &str, parts: u64| {
            json!({"format": 1, "session": session, "part": 0, "parts": parts,
                "hash": sha256(&slice), "size": slice.len()})
        };
        place("outside", header("../../outside", 1));
        place("incomplete", header("half", 2));
        // Sealed for another id.
        let moved = server.blobs.borrow()[&session_id(&key(), "session-a", 0)].clone();
        server.blobs.borrow_mut().insert("moved".into(), moved);
        assert_eq!(b.sync(&server)["state"], "ok");
        assert_eq!(b.sessions(), ["session-a.json.gz"]);
        // Only the incomplete one is looked at again.
        server.calls.borrow_mut().clear();
        b.sync(&server);
        let calls = ["POST /v1/login", "GET /v1/blobs", "GET /v1/blobs?id"];
        assert_eq!(*server.calls.borrow(), calls);
    }

    #[test]
    fn the_status_says_why_nothing_was_synced() {
        let computer = Computer::new();
        computer.write("session-x", &json!("x"));
        let sync = |server: Server| {
            let status = computer.sync(&server);
            let text = |name: &str| status[name].as_str().unwrap_or("").to_owned();
            (text("state"), text("message"))
        };
        let (state, message) = sync(Server {
            outdated: true,
            ..Server::default()
        });
        assert_eq!(state, "off");
        assert!(message.contains("还没升级"));
        let (state, message) = sync(Server {
            down: true,
            ..Server::default()
        });
        assert_eq!(state, "error");
        assert!(message.contains("无法连接"));
        for (status, expected) in [
            (413, "空间已满"),
            (401, "拒绝了登录"),
            (500, "500"),
            (429, "服务器繁忙"),
        ] {
            let (state, message) = sync(Server {
                trouble: Some((2, status)),
                ..Server::default()
            });
            assert_eq!(state, "error");
            assert!(message.contains(expected), "{message}");
        }
        assert_eq!(sync(Server::default()).0, "ok");

        // Asked to wait in the middle of a download: the rest follows in a minute.
        let server = Server::default();
        let computer = Computer::new();
        for session in ["one", "two", "three", "four"] {
            computer.write(session, &json!(session));
        }
        let status = computer.sync(&server);
        assert_eq!(status["uploaded"], 4);
        let other = Computer::new();
        let busy = Server {
            blobs: server.blobs.clone(),
            trouble: Some((4, 429)),
            ..Server::default()
        };
        let status = other.sync(&busy);
        assert_eq!(status["message"], "已同步一部分，稍后自动继续");
        assert_eq!(status["downloaded"], 2);
        assert_eq!(other.sync(&server)["downloaded"], 2);
    }
}
