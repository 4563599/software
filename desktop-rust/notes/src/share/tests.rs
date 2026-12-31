//! Two computers and a server in one place, moved forward step by step.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::http::Method;
use serde_json::{json, Value};
use tempfile::TempDir;

use super::desk::Taken;
use super::disk::Bin;
use super::engine::{Engine, Options};
use super::net::Line;
use super::state::Job;
use crate::blobs::Key;
use crate::sync::Credentials;

#[derive(Clone)]
struct Paper {
    rev: u64,
    seq: u64,
    envelope: Value,
    object: Option<String>,
    gone: bool,
}

#[derive(Clone)]
struct Pile {
    size: u64,
    parts: u64,
    have: BTreeMap<u64, Vec<u8>>,
}

/// What the server keeps for one user, by the rules of t-notes/server/server.py.
#[derive(Clone, Default)]
struct Shelf {
    seq: u64,
    papers: BTreeMap<String, Paper>,
    piles: BTreeMap<String, Pile>,
}

impl Shelf {
    fn used(&self) -> u64 {
        let piles = self.piles.values();
        piles.map(|pile| pile.size).sum()
    }

    fn list(&self, since: u64, limit: u64) -> Value {
        let mut answer = json!({"items": [], "seq": self.seq, "more": false, "used": self.used(), "limit": limit});
        if since > self.seq {
            (answer["seq"], answer["more"], answer["reset"]) =
                (0.into(), true.into(), "restored".into());
            return answer;
        }
        let mut new: Vec<_> = self
            .papers
            .iter()
            .filter(|(_, paper)| paper.seq > since)
            .collect();
        new.sort_by_key(|(_, paper)| paper.seq);
        // Short pages, so that there are several.
        if new.len() > 3 {
            new.truncate(3);
            (answer["seq"], answer["more"]) = (new[2].1.seq.into(), true.into());
        }
        let items = new.iter().map(|(id, paper)| {
            let object = paper.object.as_ref().map(|object| {
                let pile = &self.piles[object];
                json!({"id": object, "parts": pile.parts, "have": pile.have.len(), "size": pile.size})
            });
            json!({"id": id, "rev": paper.rev, "seq": paper.seq, "gone": paper.gone, "updated": 0,
                "envelope": paper.envelope, "object": object})
        });
        answer["items"] = items.collect();
        answer
    }

    fn put(&mut self, items: &[Value], limit: u64) -> Value {
        assert!((1..=100).contains(&items.len()));
        let mut answers = Vec::new();
        for item in items {
            let id = item["id"].as_str().unwrap();
            let gone = item["gone"] == true;
            let object = item["object"]["id"].as_str().map(str::to_owned);
            assert!(!gone || object.is_none());
            let known = self.papers.get(id);
            let rev = known.map_or(0, |paper| paper.rev);
            if known
                .is_some_and(|paper| paper.envelope == item["envelope"] && paper.object == object)
            {
                answers.push(json!({"id": id, "rev": rev}));
                continue;
            }
            if item["base"] != rev {
                answers.push(json!({"id": id, "rev": rev, "error": 409}));
                continue;
            }
            if let Some(object) = object
                .as_ref()
                .filter(|object| !self.piles.contains_key(*object))
            {
                let (size, parts) = (
                    item["object"]["size"].as_u64(),
                    item["object"]["parts"].as_u64(),
                );
                let (size, parts) = (size.unwrap(), parts.unwrap());
                if self.used() + size > limit {
                    answers.push(json!({"id": id, "rev": rev, "error": 413, "full": "space"}));
                    continue;
                }
                let have = BTreeMap::new();
                self.piles
                    .insert(object.clone(), Pile { size, parts, have });
            }
            self.seq += 1;
            let paper = Paper {
                rev: rev + 1,
                seq: self.seq,
                envelope: item["envelope"].clone(),
                object,
                gone,
            };
            self.papers.insert(id.to_owned(), paper);
            answers.push(json!({"id": id, "rev": rev + 1, "seq": self.seq}));
        }
        let papers = &self.papers;
        let used = |object: &String| {
            papers
                .values()
                .any(|paper| paper.object.as_ref() == Some(object))
        };
        self.piles.retain(|object, _| used(object));
        json!({ "items": answers })
    }

    fn put_part(&mut self, object: &str, n: u64, data: Vec<u8>) -> u16 {
        let Some(pile) = self.piles.get_mut(object) else {
            return 404;
        };
        assert!(n < pile.parts);
        pile.have.insert(n, data);
        let stored: usize = pile.have.values().map(Vec::len).sum();
        assert!(stored as u64 <= pile.size);
        if pile.have.len() as u64 == pile.parts {
            for paper in self.papers.values_mut() {
                if paper.object.as_deref() == Some(object) {
                    self.seq += 1;
                    paper.seq = self.seq;
                }
            }
        }
        200
    }
}

struct Fake {
    shelves: Mutex<HashMap<String, Shelf>>,
    limit: AtomicU64,
    /// Parts that came in and went out.
    came: AtomicUsize,
    went: AtomicUsize,
    /// How often it was asked which parts it has.
    asked: AtomicUsize,
    /// Whether it lets no part through at the moment, and how many it has refused.
    busy: AtomicBool,
    refused: AtomicUsize,
}

impl Fake {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            shelves: Mutex::default(),
            limit: u64::MAX.into(),
            came: 0.into(),
            went: 0.into(),
            asked: 0.into(),
            busy: false.into(),
            refused: 0.into(),
        })
    }

    fn shelf<T>(&self, look: impl FnOnce(&mut Shelf) -> T) -> T {
        look(
            self.shelves
                .lock()
                .unwrap()
                .entry("vault".into())
                .or_default(),
        )
    }

    /// Parts that came in and went out since the last time.
    fn traffic(&self) -> (usize, usize) {
        (self.came.swap(0, Relaxed), self.went.swap(0, Relaxed))
    }

    fn answer(&self, method: &Method, path: &str, body: Vec<u8>, owner: &str) -> (u16, Vec<u8>) {
        let mut shelves = self.shelves.lock().unwrap();
        let shelf = shelves.entry(owner.to_owned()).or_default();
        let (path, query) = path.split_once('?').unwrap_or((path, ""));
        let query: HashMap<&str, &str> = query
            .split('&')
            .filter_map(|pair| pair.split_once('='))
            .collect();
        let number = |name: &str| query[name].parse::<u64>().unwrap();
        let limit = self.limit.load(Relaxed);
        if path == "/v1/files/part" && self.busy.load(Relaxed) {
            self.refused.fetch_add(1, Relaxed);
            return (429, Vec::new());
        }
        let answer = match (method.as_str(), path) {
            ("GET", "/v1/files") => shelf.list(number("since"), limit),
            ("PUT", "/v1/files") => {
                assert!(body.len() <= 262_144);
                let body: Value = serde_json::from_slice(&body).unwrap();
                shelf.put(body["items"].as_array().unwrap(), limit)
            }
            ("GET", "/v1/files/object") => {
                self.asked.fetch_add(1, Relaxed);
                let Some(pile) = shelf.piles.get(query["id"]) else {
                    return (404, Vec::new());
                };
                let missing = (0..pile.parts).filter(|n| !pile.have.contains_key(n));
                json!({"id": query["id"], "parts": pile.parts, "missing": missing.collect::<Vec<_>>()})
            }
            ("PUT", "/v1/files/part") => {
                self.came.fetch_add(1, Relaxed);
                (
                    shelf.put_part(query["object"], number("n"), body),
                    json!({}),
                )
                    .1
            }
            ("GET", "/v1/files/part") => {
                let Some(pile) = shelf.piles.get(query["object"]) else {
                    return (404, Vec::new());
                };
                self.went.fetch_add(1, Relaxed);
                return match pile.have.get(&number("n")) {
                    Some(data) => (200, data.clone()),
                    None => (425, Vec::new()),
                };
            }
            other => panic!("{other:?}"),
        };
        (200, answer.to_string().into_bytes())
    }
}

/// One computer's way to the server.
#[derive(Clone)]
struct Cable {
    server: Arc<Fake>,
    /// The vault it is signed in to.
    login: Arc<Mutex<Option<String>>>,
    /// Parts that still get through before the line breaks.
    parts: Arc<Mutex<usize>>,
}

impl Line for Cable {
    fn credentials(&self) -> Result<Credentials, String> {
        let vault = self.login.lock().unwrap().clone();
        let vault = vault.ok_or("Signed out")?;
        Ok(Credentials {
            key: Key::new([vault.len() as u8; 32]),
            auth: "secret".into(),
            name: vault.clone(),
            vault,
        })
    }

    fn exchange(
        &self,
        method: Method,
        path: &str,
        body: Option<Vec<u8>>,
        token: Option<&str>,
        _: Duration,
    ) -> io::Result<(u16, Vec<u8>)> {
        let body = body.unwrap_or_default();
        if path == "/v1/login" {
            let login: Value = serde_json::from_slice(&body).unwrap();
            let token = json!({"token": login["name"]});
            return Ok((200, token.to_string().into_bytes()));
        }
        let mut parts = self.parts.lock().unwrap();
        if *parts == 0 {
            return Err(io::ErrorKind::ConnectionReset.into());
        }
        *parts -= usize::from(path.starts_with("/v1/files/part"));
        Ok(self.server.answer(&method, path, body, token.unwrap()))
    }
}

struct Computer {
    dir: TempDir,
    name: &'static str,
    cable: Cable,
    engine: Arc<Engine>,
}

impl Computer {
    fn new(server: &Arc<Fake>, name: &'static str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let cable = Cable {
            server: server.clone(),
            login: Arc::new(Mutex::new(Some("vault".into()))),
            parts: Arc::new(Mutex::new(usize::MAX)),
        };
        let engine = Self::engine(&dir, &cable, name);
        Self {
            dir,
            name,
            cable,
            engine,
        }
    }

    fn engine(dir: &TempDir, cable: &Cable, name: &str) -> Arc<Engine> {
        let options = Options {
            computer: name.into(),
            root: dir.path().join("root"),
            bin: Bin::Folder(dir.path().join("bin")),
            settle: Duration::ZERO,
            pause: Duration::ZERO,
        };
        let line = Box::new(cable.clone());
        Arc::new(Engine::new(line, dir.path(), options).unwrap())
    }

    /// The program ends without a word and starts again.
    fn restart(&mut self) {
        self.engine = Self::engine(&self.dir, &self.cable, self.name);
    }

    fn login(&self, vault: Option<&str>) {
        *self.cable.login.lock().unwrap() = vault.map(str::to_owned);
    }

    /// Lets that many parts through before the line breaks.
    fn line(&self, parts: usize) {
        *self.cable.parts.lock().unwrap() = parts;
    }

    fn place(&self, path: &str) -> PathBuf {
        self.dir.path().join("root").join(path)
    }

    fn write(&self, path: &str, content: impl AsRef<[u8]>) {
        let place = self.place(path);
        fs::create_dir_all(place.parent().unwrap()).unwrap();
        fs::write(place, content).unwrap();
        self.look();
    }

    fn rename(&self, from: &str, to: &str) {
        fs::create_dir_all(self.place(to).parent().unwrap()).unwrap();
        fs::rename(self.place(from), self.place(to)).unwrap();
        self.look();
    }

    fn unlink(&self, path: &str) {
        fs::remove_file(self.place(path)).unwrap();
        self.look();
    }

    /// As the watcher does when something has changed.
    fn look(&self) {
        self.engine.lock().rescan = Some(Instant::now());
    }

    /// Nothing waits for its time any more.
    fn hurry(&self) {
        let mut state = self.engine.lock();
        let now = Instant::now();
        for job in state.jobs.values_mut() {
            job.again = now;
            job.ask = job.ask.map(|_| now);
        }
        state.unread.values_mut().for_each(|at| *at = now);
        state.later.values_mut().for_each(|later| later.at = now);
        state.rescan = state.rescan.map(|_| now);
        state.quiet = None;
        state.save_at = None;
    }

    /// All files in the folders, with their content.
    fn files(&self) -> BTreeMap<String, String> {
        fn walk(folder: &Path, above: &str, files: &mut BTreeMap<String, String>) {
            for item in fs::read_dir(folder).unwrap() {
                let item = item.unwrap();
                let path = format!("{above}{}", item.file_name().to_str().unwrap());
                if item.path().is_dir() {
                    if path != ".sync" {
                        walk(&item.path(), &format!("{path}/"), files);
                    }
                } else {
                    let content = String::from_utf8_lossy(&fs::read(item.path()).unwrap()).into();
                    files.insert(path, content);
                }
            }
        }
        let mut files = BTreeMap::new();
        walk(&self.place(""), "", &mut files);
        files
    }

    fn folders(&self) -> Vec<String> {
        let items = fs::read_dir(self.place("")).unwrap();
        let names = items.map(|item| item.unwrap().file_name().into_string().unwrap());
        let mut names: Vec<String> = names.filter(|name| name != ".sync").collect();
        names.sort();
        names
    }

    fn binned(&self) -> Vec<String> {
        let items = fs::read_dir(self.dir.path().join("bin"))
            .into_iter()
            .flatten();
        let names = items.map(|item| item.unwrap().file_name().into_string().unwrap());
        let mut names: Vec<String> = names.map(|name| name[2..].to_owned()).collect();
        names.sort();
        names
    }

    fn folder(&self, name: &str) -> String {
        let view = self.engine.view(None);
        let folders = view["folders"].as_array().unwrap();
        let folder = folders.iter().find(|folder| folder["name"] == name);
        folder.unwrap()["id"].as_str().unwrap().to_owned()
    }

    /// The rows of a folder: name, how it stands here and on the other computer, what is said about it.
    fn rows(&self, folder: &str) -> Vec<String> {
        let view = self.engine.view(Some(&self.folder(folder)));
        let rows = view["rows"].as_array().unwrap().iter();
        let text = |value: &Value| value.as_str().unwrap().to_owned();
        let rows = rows.map(|row| {
            let state = format!(
                "{} {} {}",
                text(&row["name"]),
                text(&row["here"]),
                text(&row["there"])
            );
            format!("{state} {}", text(&row["text"])).trim().to_owned()
        });
        let mut rows: Vec<String> = rows.collect();
        rows.sort();
        rows
    }

    fn key(&self, folder: &str, name: &str) -> String {
        let view = self.engine.view(Some(&self.folder(folder)));
        let mut rows = view["rows"].as_array().unwrap().iter();
        let row = rows.find(|row| row["name"] == name);
        row.unwrap()["key"].as_str().unwrap().to_owned()
    }

    fn delete(&self, folder: &str, name: &str, everywhere: bool) {
        let (folder, key) = (self.folder(folder), self.key(folder, name));
        self.engine.delete(&folder, &[key], everywhere).unwrap();
    }

    fn fetch(&self, folder: &str, name: &str) {
        let (folder, key) = (self.folder(folder), self.key(folder, name));
        self.engine.fetch(&folder, &[key]);
    }

    fn note(&self) -> String {
        self.engine.lock().note.1.clone()
    }
}

/// Lets the computers work until nothing moves any more.
fn run(computers: &[&Computer]) {
    let mut still = 0;
    for _ in 0..300 {
        let mut moved = false;
        for computer in computers {
            let engine = &computer.engine;
            let before = engine.lock().version;
            moved |= engine.pull(0).unwrap_or(false);
            engine.round();
            while engine.carry() {
                moved = true;
            }
            moved |= engine.lock().version != before;
        }
        still = if moved { 0 } else { still + 1 };
        if still == 2 {
            return;
        }
    }
    let rows = computers.iter().map(|computer| {
        let folders = computer.folders().into_iter();
        folders.map(|name| computer.rows(&name)).collect::<Vec<_>>()
    });
    panic!("They never come to rest: {:?}", rows.collect::<Vec<_>>());
}

fn pair() -> (Arc<Fake>, Computer, Computer) {
    let server = Fake::new();
    let (a, b) = (Computer::new(&server, "A"), Computer::new(&server, "B"));
    a.engine.open().unwrap();
    run(&[&a]);
    b.engine.open().unwrap();
    run(&[&a, &b]);
    (server, a, b)
}

fn noise(size: usize) -> Vec<u8> {
    let mut noise = vec![0; size];
    getrandom::fill(&mut noise).unwrap();
    noise
}

#[test]
fn files_come_by_themselves_or_when_asked_for() {
    let (server, a, b) = pair();
    let folders = ["临时", "安装包", "文档", "日志"];
    assert_eq!(
        (a.folders(), b.folders()),
        (folders.map(String::from).to_vec(), a.folders())
    );

    let apk = noise(1_300_000);
    a.write("安装包/app.apk", &apk);
    a.write("安装包/资料/说明.txt", "说明");
    a.write("安装包/空.txt", "");
    a.write("日志/net.log", "log");
    let time = fs::metadata(a.place("安装包/app.apk"))
        .unwrap()
        .modified()
        .unwrap();
    run(&[&a, &b]);
    assert_eq!(fs::read(b.place("安装包/app.apk")).unwrap(), apk);
    let copy = fs::metadata(b.place("安装包/app.apk"))
        .unwrap()
        .modified()
        .unwrap();
    // Milliseconds travel, Windows keeps more.
    assert!(time.duration_since(copy).unwrap() < Duration::from_millis(1));
    let mut files = a.files();
    assert!(files.remove("日志/net.log").is_some());
    assert_eq!(b.files(), files);
    assert_eq!(
        a.rows("安装包"),
        ["app.apk have have", "空.txt have have", "资料 have have"]
    );
    assert_eq!(a.rows("日志"), ["net.log have none"]);
    assert_eq!(b.rows("日志"), ["net.log get have"]);
    assert_eq!(a.note(), "4 个文件放好了，另一台电脑点一下就能下载。");
    let view = b.engine.view(None);
    let fresh = view["folders"]
        .as_array()
        .unwrap()
        .iter()
        .map(|folder| folder["fresh"].as_u64());
    assert_eq!(
        (view["fresh"].as_u64(), fresh.flatten().sum::<u64>()),
        (Some(1), 1)
    );

    b.engine.fetch(&b.folder("日志"), &[]);
    run(&[&a, &b]);
    assert_eq!(b.files(), a.files());
    assert_eq!(a.rows("日志"), ["net.log have have"]);
    assert_eq!(b.note(), "下载好了，点“打开文件夹”就能看到。");
    // Three parts, one for each small file and none for the empty one, all of them once.
    assert_eq!(server.traffic(), (5, 5));
    // Nothing unfinished stays behind.
    assert_eq!(fs::read_dir(b.place(".sync")).unwrap().count(), 0);
    // The server knows neither names nor contents.
    let kept = server.shelf(|shelf| {
        format!(
            "{:?}",
            shelf
                .papers
                .values()
                .map(|p| &p.envelope)
                .collect::<Vec<_>>()
        )
    });
    assert!(!kept.contains("net.log") && !kept.contains("apk"));

    a.write("日志/more.log", "more");
    a.write("日志/most.log", "most");
    run(&[&a, &b]);
    // Switched to coming by itself, whatever waits comes.
    b.engine
        .change_folder(&b.folder("日志"), None, Some(true))
        .unwrap();
    run(&[&a, &b]);
    assert_eq!(b.files(), a.files());
    assert_eq!(a.engine.view(None)["folders"][1]["auto"], true);
}

#[test]
fn changes_go_both_ways_and_nothing_is_lost() {
    let (_, a, b) = pair();
    a.write("文档/计划.txt", "1");
    run(&[&a, &b]);
    b.write("文档/计划.txt", "second");
    run(&[&a, &b]);
    assert_eq!(a.files()["文档/计划.txt"], "second");
    a.write("文档/计划.txt", "third one");
    run(&[&a, &b]);
    assert_eq!(b.files()["文档/计划.txt"], "third one");
    assert!(a.binned().is_empty() && b.binned().is_empty());

    // Changed on both sides before either heard of the other.
    a.write("文档/计划.txt", "from A");
    b.write("文档/计划.txt", "from B!");
    run(&[&a]);
    run(&[&b, &a]);
    let files = a.files();
    assert_eq!(b.files(), files);
    assert_eq!(files["文档/计划.txt"], "from A");
    assert_eq!(files["文档/计划 的副本.txt"], "from B!");
    assert!(b.note().contains("都改过"));

    // In a folder where files wait to be asked for, an older version stays until then.
    a.write("日志/x.log", "old");
    run(&[&a, &b]);
    b.fetch("日志", "x.log");
    run(&[&a, &b]);
    a.write("日志/x.log", "newer");
    run(&[&a, &b]);
    assert_eq!(b.files()["日志/x.log"], "old");
    assert_eq!(b.rows("日志"), ["x.log newer have"]);
    b.fetch("日志", "x.log");
    run(&[&a, &b]);
    assert_eq!(b.files()["日志/x.log"], "newer");
}

#[test]
fn deleting_here_is_not_deleting_everywhere() {
    let (server, a, b) = pair();
    for name in ["1.txt", "2.txt", "3.txt", "sub/4.txt", "sub/5.txt"] {
        a.write(&format!("文档/{name}"), name);
    }
    run(&[&a, &b]);

    // In the Explorer, or in the window for this computer only: the others keep it, and it can be had again.
    b.unlink("文档/1.txt");
    b.delete("文档", "2.txt", false);
    run(&[&a, &b]);
    assert_eq!((a.files().len(), b.files().len()), (5, 3));
    assert_eq!(b.binned(), ["2.txt"]);
    let rows = [
        "1.txt get have",
        "2.txt get have",
        "3.txt have have",
        "sub have have",
    ];
    assert_eq!(b.rows("文档"), rows);
    assert_eq!(b.engine.view(None)["fresh"], 0);
    assert_eq!(a.rows("文档")[0], "1.txt have none");
    b.fetch("文档", "1.txt");
    // A new version comes by itself.
    a.write("文档/2.txt", "new");
    run(&[&a, &b]);
    assert_eq!(b.files(), a.files());

    // On all computers, a folder within the folder as a whole.
    a.delete("文档", "3.txt", true);
    b.delete("文档", "sub", true);
    run(&[&a, &b]);
    let left: Vec<String> = a.files().into_keys().collect();
    assert_eq!(left, ["文档/1.txt", "文档/2.txt"]);
    assert_eq!(b.files(), a.files());
    assert_eq!(a.binned(), ["3.txt", "4.txt", "5.txt"]);
    assert_eq!(b.binned(), ["2.txt", "3.txt", "sub"]);
    assert!(!a.place("文档/sub").exists() && !b.place("文档/sub").exists());
    assert_eq!(server.shelf(|shelf| shelf.piles.len()), 2);

    // Changed here while it was deleted there: the change is worth more.
    a.write("文档/1.txt", "changed");
    b.delete("文档", "1.txt", true);
    run(&[&b]);
    run(&[&a, &b]);
    assert_eq!(a.files()["文档/1.txt"], "changed");
    assert_eq!(b.files(), a.files());

    // Not on the server yet, so there is no other copy to keep.
    a.write("文档/6.txt", "6");
    a.engine.scan();
    a.delete("文档", "6.txt", false);
    run(&[&a, &b]);
    assert_eq!(a.rows("文档").len(), 2);

    // Some program has the file open just then: it is tried again soon, and only then is anything said.
    let mut options = fs::OpenOptions::new();
    let held = options.read(true).share_mode(1);
    let held = held.open(b.place("文档/2.txt")).unwrap();
    a.delete("文档", "2.txt", true);
    run(&[&a, &b]);
    assert!(b.place("文档/2.txt").exists());
    assert_eq!(b.rows("文档"), ["1.txt have have"]);
    b.hurry();
    run(&[&b]);
    assert_eq!(b.rows("文档").len(), 2);
    assert!(b.rows("文档")[1].ends_with("正在被别的程序使用，用完后会自动继续"));
    drop(held);
    b.hurry();
    run(&[&b]);
    assert_eq!(b.files(), a.files());
    assert!(b.engine.lock().stuck.is_empty());
}

#[test]
fn renamed_files_are_not_sent_again() {
    let (server, a, b) = pair();
    let apk = noise(700_000);
    a.write("安装包/app.apk", &apk);
    a.write("文档/sub/1.txt", "one");
    a.write("文档/sub/2.txt", "two");
    run(&[&a, &b]);
    server.traffic();

    a.rename("安装包/app.apk", "文档/旧版/app-1.0.apk");
    b.rename("文档/sub", "文档/renamed");
    run(&[&a, &b]);
    let paths: Vec<String> = a.files().into_keys().collect();
    assert_eq!(
        paths,
        [
            "文档/renamed/1.txt",
            "文档/renamed/2.txt",
            "文档/旧版/app-1.0.apk"
        ]
    );
    assert_eq!(b.files(), a.files());
    assert!(!a.place("文档/sub").exists());
    assert_eq!(server.traffic(), (0, 0));
    assert!(a.binned().is_empty() && b.binned().is_empty());

    // The same content once more: one copy on the server is enough, and one download.
    a.write("临时/again.apk", &apk);
    a.write("文档/again.apk", &apk);
    run(&[&a, &b]);
    assert_eq!(server.traffic(), (0, 0));
    assert_eq!(fs::read(b.place("文档/again.apk")).unwrap(), apk);
    assert_eq!(b.rows("临时"), ["again.apk get have"]);
    a.delete("文档", "again.apk", true);
    run(&[&a, &b]);
    b.fetch("临时", "again.apk");
    run(&[&a, &b]);
    assert_eq!((b.files(), server.traffic()), (a.files(), (0, 0)));
}

#[test]
fn folders_are_shared_as_well() {
    let (_, a, b) = pair();
    // Made in the window, in the Explorer, and on both computers at once.
    let first = a.engine.make_folder(None).unwrap();
    a.engine.make_folder(None).unwrap();
    assert!(a.engine.make_folder(Some("新文件夹")).is_err());
    assert!(a.engine.make_folder(Some("a/b")).is_err());
    b.write("照片/2026/1.jpg", "jpg");
    a.write("合同/a.txt", "a");
    b.write("合同/b.txt", "b");
    run(&[&a, &b]);
    let folders = [
        "临时",
        "合同",
        "安装包",
        "文档",
        "新文件夹",
        "新文件夹 2",
        "日志",
        "照片",
    ];
    assert_eq!(
        (a.folders(), b.folders()),
        (folders.map(String::from).to_vec(), a.folders())
    );
    assert_eq!(b.files(), a.files());
    assert_eq!(a.files().len(), 3);

    // Renamed in the window on one computer, in the Explorer on the other.
    let rename = |to: &str| a.engine.change_folder(&first, Some(to), None);
    assert!(rename("合同").is_err() && rename("con").is_err() && rename(".sync").is_err());
    rename("项目").unwrap();
    b.rename("照片", "图片");
    run(&[&a, &b]);
    assert_eq!(b.folders(), a.folders());
    let folders = a.folders();
    assert!(folders.contains(&"项目".into()) && folders.contains(&"图片".into()));
    assert!(!folders.contains(&"新文件夹".into()) && !folders.contains(&"照片".into()));
    assert_eq!(a.files()["图片/2026/1.jpg"], "jpg");
    assert!(a.binned().is_empty() && b.binned().is_empty());
    assert_eq!(a.engine.view(Some(&first))["folder"], first.as_str());

    // Deleted in the Explorer it comes back empty, and the others keep everything.
    fs::remove_dir_all(b.place("合同")).unwrap();
    b.look();
    run(&[&a, &b]);
    assert!(b.place("合同").is_dir() && a.files().contains_key("合同/a.txt"));
    assert_eq!(b.rows("合同"), ["a.txt get have", "b.txt get have"]);
    b.engine.fetch(
        &b.folder("合同"),
        &[b.key("合同", "a.txt"), b.key("合同", "b.txt")],
    );
    run(&[&a, &b]);
    assert_eq!(b.files(), a.files());

    // Deleted in the window it goes everywhere, but for a file nobody else has seen.
    b.write("合同/c.txt", "c");
    a.engine.delete_folder(&a.folder("合同")).unwrap();
    a.engine.delete_folder(&a.folder("图片")).unwrap();
    run(&[&a]);
    run(&[&b, &a]);
    assert_eq!(a.binned(), ["合同", "图片"]);
    assert_eq!(b.binned(), ["1.jpg", "a.txt", "b.txt"]);
    let left: Vec<String> = a.files().into_keys().collect();
    assert_eq!(left, ["合同/c.txt"]);
    assert_eq!((b.files(), b.folders()), (a.files(), a.folders()));
    assert!(!a.folders().contains(&"图片".into()));
    // Made again under the same name it is a new folder.
    a.write("图片/new.jpg", "new");
    run(&[&a, &b]);
    assert_eq!(b.files(), a.files());
    assert_eq!(b.files().len(), 2);
}

#[test]
fn a_broken_line_costs_little() {
    let (server, mut a, mut b) = pair();
    // Six parts, of which two get through. What the server tells of the file is older than both.
    let apk = noise(3_000_000);
    a.write("安装包/app.apk", &apk);
    a.engine.round();
    while a.engine.carry() {}
    a.engine.round();
    a.engine.pull(0).unwrap();
    a.line(2);
    run(&[&a]);
    assert_eq!(server.traffic().0, 2);
    assert_eq!(a.rows("安装包"), ["app.apk up wait"]);
    // The program saves what it knows and ends, and so does the other one in the middle of its download.
    a.hurry();
    a.engine.round();
    a.restart();
    a.line(usize::MAX);
    run(&[&a]);
    a.hurry();
    run(&[&a]);
    assert_eq!(server.traffic().0, 4);
    b.line(4);
    run(&[&b]);
    b.hurry();
    b.engine.round();
    assert_eq!(server.traffic().1, 4);
    b.restart();
    b.line(usize::MAX);
    run(&[&b]);
    assert_eq!(fs::read(b.place("安装包/app.apk")).unwrap(), apk);
    assert_eq!(server.traffic().1, 2);
    run(&[&a, &b]);
    assert_eq!(a.rows("安装包"), ["app.apk have have"]);

    // What the other computer is still sending is waited for, and comes part by part.
    a.write("安装包/next.apk", noise(1_500_000));
    a.line(1);
    run(&[&a, &b]);
    b.hurry();
    run(&[&a, &b]);
    assert_eq!(b.rows("安装包")[1], "next.apk down have 等对方传完");
    assert_eq!(server.traffic(), (1, 1));
    a.line(usize::MAX);
    a.hurry();
    b.hurry();
    run(&[&a, &b]);
    assert_eq!(b.files(), a.files());

    // A file that changes on its way is sent as it is in the end.
    a.write("安装包/log.txt", noise(1_500_000));
    a.line(2);
    run(&[&a]);
    a.write("安装包/log.txt", noise(1_600_000));
    a.line(usize::MAX);
    a.hurry();
    run(&[&a, &b]);
    assert_eq!(b.files(), a.files());
    assert_eq!(server.shelf(|shelf| shelf.piles.len()), 3);
}

#[test]
fn many_files_ask_little_of_the_server() {
    let (server, a, b) = pair();
    server.asked.store(0, Relaxed);
    for n in 0..40 {
        a.write(&format!("文档/{n}.txt"), format!("text {n}"));
    }
    // The other computer hears of all of them long before they are there, and waits.
    a.line(1);
    run(&[&a, &b]);
    assert_eq!(server.traffic(), (1, 1));
    a.line(usize::MAX);
    a.hurry();
    run(&[&a, &b]);
    assert_eq!((b.files().len(), b.files()), (40, a.files()));
    assert_eq!(
        (server.traffic(), server.asked.swap(0, Relaxed)),
        ((39, 39), 0)
    );

    // Large ones come part by part, but only the first few in line are followed.
    for n in 0..10 {
        a.write(&format!("照片/{n}.raw"), noise(1_500_000));
    }
    a.line(1);
    run(&[&a, &b]);
    b.hurry();
    b.engine.round();
    while b.engine.carry() {}
    assert!(server.asked.load(Relaxed) <= 10);
    a.line(usize::MAX);
    a.hurry();
    b.hurry();
    run(&[&a, &b]);
    assert_eq!((b.files().len(), b.files()), (50, a.files()));

    // Asked too much, the server gets a pause from everything, and no file is blamed for it.
    server.busy.store(true, Relaxed);
    for n in 40..60 {
        a.write(&format!("文档/{n}.txt"), format!("text {n}"));
    }
    run(&[&a, &b]);
    assert_eq!(server.refused.load(Relaxed), 1);
    let calm = |job: &Job| job.tries == 0 && job.problem.is_none();
    assert!(a.engine.lock().jobs.values().all(calm));
    server.busy.store(false, Relaxed);
    a.hurry();
    run(&[&a, &b]);
    assert_eq!((b.files().len(), b.files()), (70, a.files()));

    // The parts that fail together when the line breaks are one failure.
    a.write("照片/last.raw", noise(1_500_000));
    a.line(1);
    run(&[&a]);
    let mut state = a.engine.lock();
    let job = state.jobs.values_mut().next().unwrap();
    job.put_off(None);
    assert_eq!(job.tries, 1);
}

#[test]
fn trouble_on_the_server_is_told_and_passes() {
    let (server, a, b) = pair();
    a.write("文档/1.txt", noise(1000));
    run(&[&a, &b]);
    // No room for more, until something is deleted.
    server.limit.store(2000, Relaxed);
    a.write("文档/2.txt", noise(1500));
    run(&[&a, &b]);
    let full = "服务器空间满了，删掉一些不用的文件后会自动继续";
    assert_eq!(
        a.rows("文档"),
        [
            "1.txt have have".to_owned(),
            format!("2.txt fail wait {full}")
        ]
    );
    b.delete("文档", "1.txt", true);
    run(&[&a, &b]);
    a.delete("文档", "2.txt", false);
    a.write("文档/2.txt", "small");
    run(&[&a, &b]);
    assert_eq!(b.files(), a.files());
    assert_eq!(a.files()["文档/2.txt"], "small");
    server.limit.store(u64::MAX, Relaxed);

    // An older copy of the server's data is put back: what is still here goes there again.
    let old = server.shelf(|shelf| shelf.clone());
    a.write("文档/3.txt", "three");
    a.write("照片/4.txt", "four");
    b.write("文档/2.txt", "changed");
    run(&[&a, &b]);
    let files = a.files();
    assert_eq!(files.len(), 3);
    server.shelf(|shelf| *shelf = old);
    run(&[&a, &b]);
    assert_eq!((a.files(), b.files()), (files.clone(), files));
    assert_eq!(server.shelf(|shelf| shelf.piles.len()), 3);

    // Content that is not what was sent never gets a place.
    a.write("日志/5.txt", "five");
    run(&[&a, &b]);
    let right = server.shelf(|shelf| {
        let pile = shelf.piles.values_mut().max_by_key(|pile| pile.size);
        assert!(pile.is_some());
        let piles = shelf.piles.clone();
        for pile in shelf.piles.values_mut() {
            pile.have.values_mut().for_each(|part| part[20] ^= 1);
        }
        piles
    });
    b.fetch("日志", "5.txt");
    run(&[&a, &b]);
    assert_eq!(
        b.rows("日志"),
        ["5.txt fail have 收到的内容不对，正在重新下载"]
    );
    assert!(!b.files().contains_key("日志/5.txt"));
    server.shelf(|shelf| shelf.piles = right);
    b.hurry();
    run(&[&a, &b]);
    assert_eq!(b.files(), a.files());

    // Without the server everything on the disk goes on, and catches up later.
    b.login(None);
    a.write("文档/6.txt", "six");
    b.rename("文档/3.txt", "文档/three.txt");
    run(&[&a, &b]);
    assert_eq!(b.engine.view(None)["text"], "Signed out");
    b.login(Some("vault"));
    assert!(b.engine.signed_anew());
    run(&[&a, &b]);
    assert_eq!(b.files(), a.files());
    assert!(a.files().contains_key("文档/three.txt") && !b.engine.signed_anew());
}

#[test]
fn a_missing_root_deletes_nothing() {
    let (server, mut a, b) = pair();
    a.write("文档/1.txt", "one");
    run(&[&a, &b]);
    let away = b.dir.path().join("away");
    fs::rename(b.place(""), &away).unwrap();
    b.look();
    a.write("文档/2.txt", "two");
    run(&[&a, &b]);
    let view = b.engine.view(None);
    assert_eq!(view["status"], "broken");
    assert!(view["text"].as_str().unwrap().starts_with("找不到文件夹"));
    // Moved in the Explorer, then pointed out in the window.
    b.engine.move_root(&away).unwrap();
    run(&[&a, &b]);
    let files = |folder: &Path| fs::read_dir(folder.join("文档")).unwrap().count();
    assert_eq!((files(&away), a.files().len()), (2, 2));
    // Moved in the window: into an empty folder, never among other things.
    let new = b.dir.path().join("new/place");
    b.engine.move_root(&new).unwrap();
    assert!(b.engine.move_root(&new.join("文档")).is_err());
    assert!(!away.exists() && files(&new) == 2);
    let busy = b.dir.path().join("busy");
    fs::create_dir_all(busy.join("other")).unwrap();
    b.engine.move_root(&busy).unwrap();
    assert_eq!(files(&busy.join("文件同步")), 2);

    // Without its notes a computer finds out by itself that all is well.
    server.traffic();
    a.engine.save();
    fs::remove_file(a.dir.path().join("files-state.json")).unwrap();
    a.restart();
    a.engine.open().unwrap();
    run(&[&a, &b]);
    assert_eq!((server.traffic(), a.files().len()), ((0, 0), 2));
    assert!(a.binned().is_empty() && b.binned().is_empty());
}

#[test]
fn files_are_put_in_by_the_window() {
    let (_, a, b) = pair();
    let from = a.dir.path().join("from");
    fs::create_dir_all(from.join("many/deep")).unwrap();
    for (name, content) in [
        ("1.txt", "one"),
        ("many/2.txt", "two"),
        ("many/deep/3.txt", "three"),
    ] {
        fs::write(from.join(name), content).unwrap();
    }
    fs::write(from.join("~$1.docx"), "").unwrap();
    let folder = a.folder("文档");
    let add = |names: &[&str], taken: Taken| {
        let paths: Vec<PathBuf> = names.iter().map(|name| from.join(name)).collect();
        let answer = a.engine.add(&folder, &paths, taken)?;
        while !a.engine.lock().copies.is_empty() {
            std::thread::sleep(Duration::from_millis(2));
        }
        Ok::<Value, String>(answer)
    };
    assert_eq!(
        add(&["1.txt", "many"], Taken::Ask).unwrap(),
        json!({"added": 3})
    );
    run(&[&a, &b]);
    let names = ["文档/1.txt", "文档/many/2.txt", "文档/many/deep/3.txt"];
    assert!(a.files().keys().eq(names.iter()));
    assert_eq!(b.files(), a.files());
    // What is dragged in is copied, not moved.
    assert!(from.join("1.txt").exists());

    // The name is taken.
    fs::write(from.join("1.txt"), "changed").unwrap();
    let asked = json!({"taken": ["1.txt"], "count": 1});
    assert_eq!(add(&["1.txt"], Taken::Ask).unwrap(), asked);
    add(&["1.txt"], Taken::Both).unwrap();
    run(&[&a, &b]);
    assert_eq!(b.files()["文档/1.txt"], "one");
    assert_eq!(b.files()["文档/1 的副本.txt"], "changed");
    // Replacing goes on top of what the others have, even of what this computer has not fetched yet.
    b.write("文档/1.txt", "from B");
    run(&[&b]);
    a.engine.pull(0).unwrap();
    add(&["1.txt"], Taken::Replace).unwrap();
    run(&[&a, &b]);
    assert_eq!(b.files()["文档/1.txt"], "changed");
    assert_eq!((b.files(), a.files().len()), (a.files(), 4));

    assert!(add(&["~$1.docx"], Taken::Ask)
        .unwrap_err()
        .contains("临时文件"));
    assert!(add(&["missing.txt"], Taken::Ask)
        .unwrap_err()
        .contains("打不开"));
    let same = a.engine.add(&folder, &[a.place("文档/1.txt")], Taken::Ask);
    assert!(same.unwrap_err().contains("本来就在"));
    assert!(a.engine.add(&folder, &[a.place("")], Taken::Ask).is_err());
    // Out again, to somewhere else.
    let target = from.join("copy.txt");
    a.engine.save_as(&a.key("文档", "1.txt"), &target).unwrap();
    assert_eq!(fs::read(target).unwrap(), b"changed");
}

#[test]
fn another_login_starts_with_nothing() {
    let (server, a, b) = pair();
    a.write("文档/1.txt", "one");
    run(&[&a, &b]);
    a.login(Some("other vault"));
    a.write("文档/2.txt", "two");
    run(&[&a, &b]);
    // The files of one are not given to the other, and stay where they are.
    assert!(server.shelves.lock().unwrap()["other vault"]
        .papers
        .is_empty());
    assert_eq!(
        (a.engine.view(None)["opened"].as_bool(), a.files().len()),
        (Some(false), 2)
    );
    assert_eq!(b.files().len(), 1);
    a.login(Some("vault"));
    run(&[&a, &b]);
    a.engine.open().unwrap();
    run(&[&a, &b]);
    assert_eq!((b.files(), b.files().len()), (a.files(), 2));
    assert!(a.binned().is_empty() && b.binned().is_empty());
}
