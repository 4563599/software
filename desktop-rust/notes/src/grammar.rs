//! 语法学习: the grammar lessons the kte skill ends its answers with (the "## 语法学习" section), shown day by
//! day in the notes window and on the phone.
//! Lessons are taken from the AI conversation archives, so every kte answer in Claude or Codex, on any
//! computer, becomes one without anything to do by hand. For the phone they are published as one book per month
//! in the server's blob store. A book is merged with the server's copy before it is written, so a computer that
//! has not seen some lessons yet never removes them.
//! Computers compare books by a digest of their JSON: the fields, their order and every character of a lesson
//! have to come out the same everywhere, or two computers would keep writing over each other.

use std::borrow::Cow;
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

use chrono::{DateTime, Datelike, Local, TimeZone, Timelike};
use flate2::Compression;
use regex::Regex;
use serde::{de::IgnoredAny, Deserialize, Serialize};
use serde_json::{json, value::RawValue};

use crate::blobs::{self, grammar_id, sha256, Key, SLICE};
use crate::files::{self, pattern, trim, UNIX_TICKS};
use crate::sync::{Session, Stop};

const FORMAT: &str = "grammar-1";
// Raised when lessons are taken out differently; a lesson from a newer version replaces an older copy of it.
const VERSION: u64 = 2;
// Books are looked for from this year on (the phone does the same, see client\web\grammar.js).
const FIRST_YEAR: i32 = 2026;
const MAX_PARTS: usize = 16;

#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct Archive {
    session: String,
    project: Option<String>,
    source: Option<String>,
    machine: Option<String>,
    records: Vec<Record>,
}

// JavaScript reads the ticks as doubles, and the lessons' ids are made from what it then sees.
#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct Record {
    question: Option<String>,
    process: Option<Vec<String>>,
    answer: Option<String>,
    question_ticks: Option<f64>,
    answer_ticks: Option<f64>,
}

#[derive(Serialize)]
struct NewLesson<'a> {
    id: &'a str,
    v: u64,
    day: String,
    time: String,
    at: i64,
    skill: &'a str,
    project: &'a str,
    source: &'a str,
    machine: &'a str,
    feature: String,
    files: String,
    syntax: Vec<Syntax>,
    text: &'a str,
}

#[derive(Serialize)]
struct Syntax {
    n: u64,
    name: String,
    kind: String,
}

/// A lesson as it is kept and published, with what is needed to sort it.
#[derive(Clone)]
struct Lesson {
    id: String,
    version: u64,
    day: String,
    at: i64,
    // Day, tool and class: a later lesson with the same three replaces an earlier one.
    place: String,
    json: Box<RawValue>,
}

/// grammar.json: the lessons of the books last seen, and which version of each book that was.
#[derive(Serialize, Deserialize)]
struct Kept {
    version: u32,
    vault: Option<String>,
    lessons: BTreeMap<String, Box<RawValue>>,
    months: BTreeMap<String, Month>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Month {
    rev: u64,
    digest: String,
    parts: usize,
}

struct Book {
    lessons: Vec<Lesson>,
    digest: String,
    parts: usize,
}

struct Scanned {
    stamp: (u64, f64),
    lessons: Vec<Lesson>,
}

pub struct Grammar {
    root: PathBuf,
    scanned: Mutex<HashMap<OsString, Scanned>>,
}

impl Kept {
    fn new(vault: Option<String>) -> Self {
        Self {
            version: 1,
            vault,
            lessons: BTreeMap::new(),
            months: BTreeMap::new(),
        }
    }
}

impl Lesson {
    fn read(json: Box<RawValue>) -> Option<Self> {
        #[derive(Deserialize)]
        struct Fields {
            id: String,
            #[serde(default)]
            v: u64,
            day: String,
            #[serde(default)]
            at: i64,
            source: Option<String>,
            files: Option<String>,
            feature: Option<String>,
            project: Option<String>,
            #[serde(rename = "text")]
            _text: String,
            #[serde(rename = "syntax")]
            _syntax: Vec<IgnoredAny>,
        }
        let fields: Fields = serde_json::from_str(json.get()).ok()?;
        let hex = |byte: u8| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte);
        let dated = |(at, byte): (usize, u8)| match at {
            4 | 7 => byte == b'-',
            _ => byte.is_ascii_digit(),
        };
        let valid = fields.id.len() == 24
            && fields.id.bytes().all(hex)
            && fields.day.len() == 10
            && fields.day.bytes().enumerate().all(dated);
        if !valid {
            return None;
        }
        // The class is what the list shows (client\web\grammar.js): the files explained, else the title.
        let filled = |text: Option<String>| text.filter(|text| !text.is_empty());
        let class = filled(fields.files).or(filled(fields.feature));
        let project = filled(fields.project).map(|project| project + " 的修改");
        let class = class.or(project).unwrap_or("语法课".to_owned());
        let source = fields.source.unwrap_or_default().to_lowercase();
        let tool = if source.contains("codex") {
            "Codex"
        } else {
            "Claude"
        };
        Some(Self {
            id: fields.id,
            version: fields.v,
            place: format!("{}|{tool}|{class}", fields.day),
            day: fields.day,
            at: fields.at,
            json,
        })
    }

    fn month(&self) -> &str {
        &self.day[..7]
    }
}

impl Grammar {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            scanned: Mutex::default(),
        }
    }

    /// Archives are read again only when they changed; most hold no lesson and are skipped before parsing.
    fn scan(&self, all: &mut HashMap<String, Lesson>) {
        let mut scanned = self.scanned.lock().unwrap_or_else(|lock| lock.into_inner());
        let files = fs::read_dir(self.root.join("sessions"));
        for file in files.into_iter().flatten().flatten() {
            let name = file.file_name();
            if !name.to_string_lossy().ends_with(".json.gz") {
                continue;
            }
            let Ok(stamp) = file.metadata().map(|meta| files::stamp(&meta)) else {
                continue;
            };
            if scanned.get(&name).is_some_and(|known| known.stamp == stamp) {
                continue;
            }
            // One that cannot be read now is tried again the next time.
            if let Ok(lessons) = fs::read(file.path()).and_then(|bytes| lessons(&bytes)) {
                scanned.insert(name, Scanned { stamp, lessons });
            }
        }
        for lesson in scanned.values().flat_map(|file| &file.lessons) {
            let known = all.get(&lesson.id);
            if known.is_none_or(|known| known.version <= lesson.version) {
                all.insert(lesson.id.clone(), lesson.clone());
            }
        }
    }

    fn kept(&self) -> Kept {
        let kept = files::json(&self.root.join("grammar.json"));
        kept.filter(|kept: &Kept| kept.version == 1)
            .unwrap_or_else(|| Kept::new(None))
    }

    /// Lessons from this computer's archives and those learnt from the server, newest first, without the ones a
    /// later lesson replaced (Claude and Codex keep one each). The books are written from this, so the phone
    /// shows the same.
    fn lessons(&self, kept: &Kept) -> Vec<Lesson> {
        let known = kept.lessons.values().cloned().filter_map(Lesson::read);
        let mut all = known.map(|lesson| (lesson.id.clone(), lesson)).collect();
        self.scan(&mut all);
        let mut lessons: Vec<_> = all.into_values().collect();
        lessons.sort_by(|a, b| (Reverse(a.at), &a.id).cmp(&(Reverse(b.at), &b.id)));
        let mut places = HashSet::new();
        lessons.retain(|lesson| places.insert(lesson.place.clone()));
        lessons
    }

    /// The answer for the notes window.
    pub fn page(&self, updating: bool) -> String {
        let lessons = array(&self.lessons(&self.kept()));
        format!("{{\"lessons\":{lessons},\"updating\":{updating}}}")
    }

    /// Merges the books on the server with the lessons here. Returns whether any was written.
    pub fn sync(&self, server: &mut Session) -> Result<bool, Stop> {
        let mut kept = self.kept();
        let vault = server.vault().to_owned();
        if kept.vault.as_ref() != Some(&vault) {
            kept = Kept::new(Some(vault));
        }
        let mut changed = false;
        let mut published = false;
        let mut blocked = HashSet::new();

        // 1. Books other computers wrote since this one last looked: their lessons join the kept ones.
        for month in months() {
            let Some(rev) = server.rev(&grammar_id(server.key(), &month, 0)) else {
                continue;
            };
            if kept
                .months
                .get(&month)
                .is_some_and(|known| known.rev == rev)
            {
                continue;
            }
            // One that is still being written, or damaged, is neither merged nor written over.
            let Some(book) = download(server, &month)? else {
                blocked.insert(month);
                continue;
            };
            for lesson in book.lessons {
                let known = kept.lessons.get(&lesson.id).cloned();
                let known = known.and_then(Lesson::read);
                let newer = known.is_none_or(|known| lesson.version > known.version);
                if newer && lesson.month() == month {
                    kept.lessons.insert(lesson.id, lesson.json);
                }
            }
            let Book { digest, parts, .. } = book;
            kept.months.insert(month, Month { rev, digest, parts });
            changed = true;
        }

        // 2. Books whose lessons differ from what the server holds are written again, each part one blob.
        let mut books: BTreeMap<String, Vec<Lesson>> = BTreeMap::new();
        for lesson in self.lessons(&kept) {
            let month = lesson.month().to_owned();
            books.entry(month).or_default().push(lesson);
        }
        for (month, mut lessons) in books {
            if blocked.contains(&month) || month < format!("{FIRST_YEAR}-01") {
                continue;
            }
            lessons.sort_by(|a, b| a.id.cmp(&b.id));
            let json = array(&lessons);
            let digest = sha256(json.as_bytes());
            let known = kept.months.get(&month).cloned().unwrap_or_default();
            let current = server.rev(&grammar_id(server.key(), &month, 0));
            if known.digest == digest && current == Some(known.rev) {
                continue;
            }
            let bytes = files::gzip(json.as_bytes(), Compression::default())?;
            let hash = sha256(&bytes);
            let parts = bytes.chunks(SLICE).count();
            if parts > MAX_PARTS {
                continue;
            }
            let mut rev = 0;
            for (part, slice) in bytes.chunks(SLICE).enumerate() {
                let header = json!({"format": FORMAT, "month": month, "part": part, "parts": parts,
                    "hash": hash, "digest": digest, "size": bytes.len()});
                let id = grammar_id(server.key(), &month, part);
                let written = server.put(&id, &blobs::pack(&header, slice)?)?;
                if part == 0 {
                    rev = written;
                }
            }
            // Parts left from a longer earlier book are emptied so they stop taking space.
            for part in parts..known.parts {
                let header = json!({"format": FORMAT, "month": month, "part": part, "parts": 0});
                let id = grammar_id(server.key(), &month, part);
                server.put(&id, &blobs::pack(&header, &[])?)?;
            }
            kept.months.insert(month, Month { rev, digest, parts });
            let lessons = lessons.into_iter().map(|lesson| (lesson.id, lesson.json));
            kept.lessons.extend(lessons);
            changed = true;
            published = true;
        }
        if changed {
            let json = serde_json::to_vec(&kept).map_err(io::Error::from)?;
            files::replace(&self.root.join("grammar.json"), &json)?;
        }
        Ok(published)
    }
}

fn array(lessons: &[Lesson]) -> String {
    let lessons: Vec<_> = lessons.iter().map(|lesson| lesson.json.get()).collect();
    format!("[{}]", lessons.join(","))
}

fn months() -> Vec<String> {
    let now = Local::now();
    let years = FIRST_YEAR..=now.year();
    years
        .flat_map(|year| (1..=12).map(move |month| (year, month)))
        .take_while(|month| *month <= (now.year(), now.month()))
        .map(|(year, month)| format!("{year}-{month:02}"))
        .collect()
}

/// Every id a book may use, so the AI records sync leaves them alone.
pub fn ids(key: &Key) -> HashSet<String> {
    let mut ids = HashSet::new();
    for month in months() {
        ids.extend((0..MAX_PARTS).map(|part| grammar_id(key, &month, part)));
    }
    ids
}

fn download(server: &mut Session, month: &str) -> Result<Option<Book>, Stop> {
    let mut bytes = Vec::new();
    let mut hash = String::new();
    let mut digest = String::new();
    let mut parts = 1;
    let mut part = 0;
    while part < parts {
        let id = grammar_id(server.key(), month, part);
        let blob = server.fetch(&id)?.and_then(|(_, plain)| plain);
        let Some((header, slice)) = blob.as_deref().and_then(blobs::unpack) else {
            return Ok(None);
        };
        let text = |name: &str| header[name].as_str().unwrap_or("").to_owned();
        if part == 0 {
            parts = header["parts"].as_u64().unwrap_or(0) as usize;
            hash = text("hash");
            digest = text("digest");
            let expected = text("format") == FORMAT && text("month") == month;
            if !expected || !(1..=MAX_PARTS).contains(&parts) {
                return Ok(None);
            }
        } else if text("hash") != hash {
            return Ok(None);
        }
        bytes.extend(slice);
        part += 1;
    }
    let mut json = Vec::new();
    if sha256(&bytes) != hash || files::gunzip(&bytes, &mut json).is_err() {
        return Ok(None);
    }
    let lessons = serde_json::from_slice::<Vec<Box<RawValue>>>(&json);
    Ok(lessons.ok().map(|lessons| Book {
        lessons: lessons.into_iter().filter_map(Lesson::read).collect(),
        digest,
        parts,
    }))
}

fn lessons(archive: &[u8]) -> io::Result<Vec<Lesson>> {
    let mut json = Vec::new();
    files::gunzip(archive, &mut json)?;
    let json = String::from_utf8(json).map_err(|_| io::ErrorKind::InvalidData)?;
    if !json.contains("语法学习") {
        return Ok(Vec::new());
    }
    let archive: Archive = serde_json::from_str(&json)?;
    let records = archive.records.iter();
    Ok(records
        .filter_map(|record| lesson(&archive, record))
        .collect())
}

fn lesson(archive: &Archive, record: &Record) -> Option<Lesson> {
    static HEADING: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?m)^##\s+语法学习"));
    // The answer first, then what was written on the way, latest first.
    let process = record.process.iter().flatten().rev();
    let texts = record.answer.iter().chain(process);
    let texts: Vec<_> = texts.map(|text| lines(text)).collect();
    let source = texts.iter().find(|text| HEADING.is_match(&matched(text)))?;
    let text = section(source)?;
    let syntax = syntax(&text);
    if syntax.is_empty() {
        return None;
    }
    let ticks = [record.answer_ticks, record.question_ticks];
    let ticks = ticks.into_iter().flatten().find(|ticks| *ticks != 0.0)?;
    // Archives keep .NET ticks of the local wall-clock time.
    let clock = ((ticks - UNIX_TICKS as f64) / 10_000.0) as i64;
    let clock = DateTime::from_timestamp_millis(clock)?.naive_utc();
    let clock = clock.with_nanosecond(0)?;
    let filled = |text: &'_ Option<String>| text.clone().unwrap_or_default();
    let tool = filled(&archive.source);
    let id = sha256(format!("{}:{ticks}", archive.session).as_bytes());
    let lesson = NewLesson {
        id: &id[..24],
        v: VERSION,
        day: clock.format("%Y-%m-%d").to_string(),
        time: clock.format("%H:%M").to_string(),
        at: Local
            .from_local_datetime(&clock)
            .earliest()?
            .timestamp_millis(),
        skill: skill(record.question.as_deref().unwrap_or("")),
        project: &filled(&archive.project),
        source: if tool.is_empty() { "Claude" } else { &tool },
        machine: &filled(&archive.machine),
        feature: cut(&field(&texts, "功能"), 120),
        files: explained(source, &texts),
        syntax,
        text: &text,
    };
    Lesson::read(serde_json::value::to_raw_value(&lesson).ok()?)
}

fn lines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

// Two more characters end a line for JavaScript's patterns. For matching only: the lesson keeps them.
fn matched(text: &str) -> Cow<'_, str> {
    if text.contains(['\u{2028}', '\u{2029}']) {
        text.replace(['\u{2028}', '\u{2029}'], "\n").into()
    } else {
        text.into()
    }
}

// String.prototype.slice counts UTF-16 units.
fn cut(text: &str, length: usize) -> String {
    let mut used = 0;
    let fits = |letter: &char| {
        used += letter.len_utf16();
        used <= length
    };
    text.chars().take_while(fits).collect()
}

// Without the marks of code and bold text.
fn plain(text: &str) -> String {
    trim(&text.replace('`', "").replace("**", "")).to_owned()
}

/// The lines outside code blocks, with their places.
fn prose<'a>(lines: impl Iterator<Item = &'a str>) -> impl Iterator<Item = (usize, &'a str)> {
    static FENCE: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\s*(`{3,}|~{3,})"));
    let mut open = None;
    lines.enumerate().filter(move |(_, line)| {
        let Some(mark) = FENCE.captures(line) else {
            return open.is_none();
        };
        let mark = mark[1].as_bytes()[0];
        match open {
            None => open = Some(mark),
            Some(fence) if fence == mark => open = None,
            _ => {}
        }
        false
    })
}

/// The lesson part of an answer: from the "## 语法学习" heading to the next "## " heading or the "---" before
/// kte's summary, whichever comes first outside code blocks.
fn section(text: &str) -> Option<String> {
    static START: LazyLock<Regex> = LazyLock::new(|| pattern(r"^##\s+语法学习"));
    static END: LazyLock<Regex> = LazyLock::new(|| pattern(r"^##\s|^\s*-{3,}\s*$"));
    let lines: Vec<_> = text.split('\n').collect();
    let start = lines.iter().position(|line| START.is_match(line))? + 1;
    let body = &lines[start..];
    let end = prose(body.iter().copied()).find(|(_, line)| END.is_match(line));
    let end = end.map_or(body.len(), |(at, _)| at);
    Some(trim(&body[..end].join("\n")).to_owned())
}

/// "#### 3. 伴生对象 `companion object`（和 Java 不同）" is number 3, "伴生对象 companion object", "和 Java 不同".
fn syntax(section: &str) -> Vec<Syntax> {
    static ITEM: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?m)^####\s+([0-9]+)\.\s+(.+?)\s*$"));
    static KIND: LazyLock<Regex> = LazyLock::new(|| pattern(r"[（(]([^（）()]+)[）)]\s*$"));
    let mut found = Vec::new();
    for item in ITEM.captures_iter(&matched(section)) {
        let title = item.get(2).unwrap().as_str();
        let kind = KIND.captures(title);
        let end = kind.as_ref().and_then(|kind| kind.get(0));
        let name = plain(&title[..end.map_or(title.len(), |kind| kind.start())]);
        let kind = kind.map_or(String::new(), |kind| trim(&kind[1]).to_owned());
        if let (false, Ok(n)) = (name.is_empty(), item[1].parse()) {
            found.push(Syntax { n, name, kind });
        }
    }
    found
}

/// kte's first lines: "> **功能**：网络配置页" and "> **范围**：DeviceCaroActivity.kt 的未提交修改 · 共 2 个文件 …".
fn field(texts: &[String], label: &str) -> String {
    let pattern = pattern(&format!(r"\*\*{label}\*\*\s*[：:]\s*(.+)"));
    let found = |text: &String| Some(plain(&pattern.captures(&matched(text))?[1]));
    texts.iter().find_map(found).unwrap_or_default()
}

/// The files an answer explains, from its headings "## 1 / 2　DeviceCaroActivity.kt" (Claude and Codex both
/// write them), else from the scope line.
fn explained(text: &str, texts: &[String]) -> String {
    static FILE: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"^##\s+[0-9]+\s*/\s*[0-9]+\s+(.+?)\s*$"));
    static REST: LazyLock<Regex> = LazyLock::new(|| pattern(r"\s+的未提交|\s*·"));
    let mut names: Vec<String> = Vec::new();
    for (_, line) in prose(text.split('\n')) {
        let name = FILE.captures(&matched(line)).map(|file| plain(&file[1]));
        names.extend(name.filter(|name| !name.is_empty() && !names.contains(name)));
    }
    if !names.is_empty() {
        return cut(&names.join("、"), 200);
    }
    let scope = field(texts, "范围");
    cut(trim(REST.split(&scope).next().unwrap_or("")), 200)
}

fn skill(question: &str) -> &str {
    static SLASH: LazyLock<Regex> = LazyLock::new(|| pattern(r"^/([A-Za-z][A-Za-z0-9_:-]*)"));
    static DOLLAR: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"(?:^|\s)\$([A-Za-z][A-Za-z0-9_-]*)"));
    let named = SLASH.captures(question);
    let named = named.or_else(|| DOLLAR.captures(question));
    named.map_or("kte", |named| named.get(1).unwrap().as_str())
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;
    use serde_json::Value;

    use super::*;
    use crate::sync::tests::{key, Computer, Server};

    fn ticks(month: u32, day: u32, hour: u32, minute: u32) -> i64 {
        let day = NaiveDate::from_ymd_opt(2026, month, day).unwrap();
        let time = day.and_hms_opt(hour, minute, 7).unwrap().and_utc();
        time.timestamp() * 10_000_000 + UNIX_TICKS
    }

    fn answer(feature: &str, names: &[&str]) -> String {
        let items = names.iter().enumerate().map(|(i, name)| {
            format!(
                "#### {}. {name}（Kotlin 独有）\n\n```kotlin\nval a = b\n---\nprintln(a)   // 输出\n```\n\n",
                i + 1
            )
        });
        format!(
            "> **功能**：{feature}\n> **范围**：`Demo.kt`、strings.xml 的未提交修改 · 共 2 个文件\n\n\
             ## 1 / 2　Demo.kt\n代码\n\n## 2 / 2　strings.xml\n资源\n\n---\n\n## 语法学习（按主题分组）\n\n\
             ### 一、空安全\n\n{}---\n\n收尾总结",
            items.collect::<String>()
        )
    }

    fn found(archive: &Value) -> Vec<Value> {
        let bytes = files::gzip(archive.to_string().as_bytes(), Compression::fast()).unwrap();
        let lessons = lessons(&bytes).unwrap();
        let read = |lesson: Lesson| serde_json::from_str(lesson.json.get()).unwrap();
        lessons.into_iter().map(read).collect()
    }

    fn features(computer: &Computer) -> Vec<String> {
        let page: Value = serde_json::from_str(&computer.grammar.page(false)).unwrap();
        let lessons = page["lessons"].as_array().unwrap();
        let feature = |lesson: &Value| lesson["feature"].as_str().unwrap().to_owned();
        lessons.iter().map(feature).collect()
    }

    #[test]
    fn lessons_are_taken_out_of_answers() {
        let text = answer("网络配置页", &["安全调用 `?.`", "Elvis 操作符 `?:`"]);
        let lessons = found(
            &json!({"Session": "s1", "Project": "evchargo", "Source": "Codex", "Machine": null,
            "Records": [
                {"Question": "/kte DeviceCaroActivity", "Answer": text.replace('\n', "\r\n"), "AnswerTicks": ticks(11, 30, 9, 17)},
                // Answered in two texts: the lesson sits in the earlier one.
                {"Question": "解释一下 $lyycode", "Process": [answer("设备列表", &["伴生对象"])], "Answer": "还有问题告诉我",
                 "QuestionTicks": ticks(11, 29, 20, 40), "AnswerTicks": 0},
                {"Question": "普通问题", "Answer": "普通回答", "QuestionTicks": ticks(11, 29, 8, 0)},
                {"Question": "/kte", "Answer": "## 语法学习\n\n这次没有用到需要讲的语法", "QuestionTicks": ticks(11, 28, 8, 0)},
            ]}),
        );
        assert_eq!(lessons.len(), 2);
        let first = &lessons[0];
        for (field, expected) in [
            ("day", "2026-11-30"),
            ("time", "09:17"),
            ("skill", "kte"),
            ("feature", "网络配置页"),
            ("files", "Demo.kt、strings.xml"),
            ("source", "Codex"),
            ("machine", ""),
        ] {
            assert_eq!(first[field], expected);
        }
        let syntax = json!([{"n": 1, "name": "安全调用 ?.", "kind": "Kotlin 独有"},
            {"n": 2, "name": "Elvis 操作符 ?:", "kind": "Kotlin 独有"}]);
        assert_eq!(first["syntax"], syntax);
        let text = first["text"].as_str().unwrap();
        assert!(text.starts_with("### 一、空安全"));
        assert!(text.contains("println(a)") && !text.contains("收尾总结"));
        assert_eq!(lessons[1]["time"], "20:40");
        assert_eq!(lessons[1]["skill"], "lyycode");

        // Codex may write the scope line without a colon; headings inside code name no file.
        let codex = "> **范围**　`Earthing.kt`\n\n## 1 / 1　`Earthing.kt`\n```kotlin\n## 2 / 2 Fake.kt\n```\n\n\
                     ## 语法学习\n\n#### 1. 枚举类（Kotlin 独有）\n讲解\n---";
        let record = json!({"Answer": codex, "QuestionTicks": ticks(11, 30, 11, 10)});
        let lessons = found(&json!({"Session": "s2", "Records": [record]}));
        assert_eq!(lessons[0]["files"], "Earthing.kt");
        assert_eq!(lessons[0]["source"], "Claude");
        assert_eq!(cut("一😀二", 2), "一");
        let split = "**功能**：列表\u{2028}页".to_owned();
        assert_eq!(field(&[split], "功能"), "列表");
    }

    #[test]
    fn a_later_lesson_about_the_same_class_replaces_the_earlier_one() {
        let computer = Computer::new();
        let record = |file: &str, feature: &str, day, hour| {
            let answer = answer(feature, &["枚举类"]);
            let answer = answer.replace("Demo.kt\n", &format!("{file}\n"));
            json!({"Answer": answer, "QuestionTicks": ticks(11, day, hour, 0)})
        };
        computer.write(
            "claude",
            &json!({"Session": "claude", "Records": [
            record("Earthing.kt", "旧讲解", 28, 9), record("Earthing.kt", "新讲解", 28, 15),
            record("Device.kt", "设备页", 28, 10), record("Earthing.kt", "第二天", 29, 9)]}),
        );
        computer.write(
            "codex",
            &json!({"Session": "codex", "Source": "Codex",
            "Records": [record("Earthing.kt", "Codex 讲解", 28, 11)]}),
        );
        let expected = ["第二天", "新讲解", "Codex 讲解", "设备页"];
        assert_eq!(features(&computer), expected);
    }

    #[test]
    fn computers_merge_their_books() {
        let server = Server::default();
        let (a, b, c) = (Computer::new(), Computer::new(), Computer::new());
        let write = |computer: &Computer, session: &str, feature: &str, ticks: i64| {
            let record = json!({"Answer": answer(feature, &["枚举类"]), "QuestionTicks": ticks});
            computer.write(session, &json!({"Session": session, "Records": [record]}));
        };
        write(&a, "session-a", "网络配置页", ticks(11, 30, 9, 17));
        write(&b, "session-b", "接地检测页", ticks(12, 1, 14, 5));
        b.sync(&server);
        let november = grammar_id(&key(), "2026-11", 0);
        assert!(server
            .blobs
            .borrow()
            .contains_key(&grammar_id(&key(), "2026-12", 0)));
        assert!(!server.blobs.borrow().contains_key(&november));
        a.sync(&server);
        // Books are never written into the sessions folder.
        assert_eq!(a.sessions(), ["session-a.json.gz", "session-b.json.gz"]);
        b.sync(&server);
        let both = ["接地检测页", "网络配置页"];
        assert_eq!(features(&a), both);
        assert_eq!(features(&b), both);

        // Nothing new: nothing written again.
        let before = server.blobs.borrow().clone();
        a.sync(&server);
        b.sync(&server);
        assert_eq!(*server.blobs.borrow(), before);

        // Without its archive a computer still keeps the lesson it learnt.
        fs::remove_file(a.file("session-a")).unwrap();
        assert_eq!(features(&a), both);

        // A book another computer is still writing is neither merged nor written over.
        let (rev, whole) = before[&november].clone();
        let header = json!({"format": FORMAT, "month": "2026-11", "part": 0, "parts": 2,
            "hash": "f".repeat(64), "digest": "x", "size": 10});
        let half = blobs::pack(&header, b"half").unwrap();
        let half = blobs::seal(&key(), "vault", &november, &half).unwrap();
        let place = |rev, blob| {
            server
                .blobs
                .borrow_mut()
                .insert(november.clone(), (rev, blob))
        };
        place(rev + 1, half);
        write(&c, "session-c", "充电记录", ticks(11, 3, 10, 0));
        assert_eq!(c.sync(&server)["state"], "ok");
        assert_eq!(server.blobs.borrow()[&november].0, rev + 1);
        place(rev + 2, whole);
        c.sync(&server);
        assert_eq!(server.blobs.borrow()[&november].0, rev + 3);
        assert_eq!(features(&c), ["接地检测页", "网络配置页", "充电记录"]);
    }
}
