//! Copies new Claude conversations into the records folder, one gzip file per session.
//! The AI records window (AiRecords.cs.txt) reads and writes the same files, so the text
//! clean-up, the clock and the fields here follow it. No PowerShell and no .NET is started.

use std::collections::HashMap;
use std::fs::{self, File, Metadata};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, UNIX_EPOCH};

use chrono::{DateTime, Local};
use desktop_logs::chat;
use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use regex::{Captures, Regex};
use serde::{de::IgnoredAny, Deserialize, Serialize};

use crate::env_path;

// ChatArchive.ArchiveFormat in AiRecords.cs.txt.
const FORMAT: i32 = 2;
// .NET counts 100 ns ticks from the year 1.
const UNIX_TICKS: i64 = 621_355_968_000_000_000;

#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
struct Archive<'a> {
    session: &'a str,
    project: String,
    title: String,
    cwd: String,
    transcript: &'a Path,
    machine: &'a str,
    source: &'static str,
    length: u64,
    written: i64,
    format: i32,
    records: Vec<Record>,
}

#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
struct Record {
    question: String,
    process: Vec<String>,
    answer: String,
    question_ticks: i64,
    answer_ticks: i64,
    handed: bool,
    widgets: Vec<Widget>,
}

#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
struct Widget {
    name: String,
    caption: String,
    code: String,
}

// What an existing archive says about the transcript it was made from.
#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct Known {
    length: u64,
    written: i64,
    format: i32,
    records: Vec<IgnoredAny>,
}

/// The same folder as ChatArchive.RecordsRoot and recordsRoot in ai-sync.cjs.
pub fn records_root() -> Option<PathBuf> {
    if let Some(custom) = env_path("TNOTES_AI_RECORDS").filter(|path| path.is_absolute()) {
        return Some(custom);
    }
    if cfg!(windows) && Path::new(r"E:\").exists() {
        return Some(PathBuf::from(r"E:\AIRecords"));
    }
    env_path("LOCALAPPDATA").map(|dir| dir.join("TNotes").join("ai-records"))
}

pub struct Archiver {
    projects: PathBuf,
    sessions: PathBuf,
    machine: String,
    // Size and time of every transcript already in the archive, so an unchanged one costs a single file query.
    seen: HashMap<PathBuf, (u64, i64)>,
}

impl Archiver {
    pub fn new(projects: PathBuf, sessions: PathBuf) -> Self {
        Self {
            projects,
            sessions,
            machine: std::env::var("COMPUTERNAME").unwrap_or_default(),
            seen: HashMap::new(),
        }
    }

    /// Transcripts that are new or have grown since they were last looked at.
    pub fn changed(&self) -> Vec<PathBuf> {
        let folders = fs::read_dir(&self.projects).into_iter().flatten().flatten();
        folders
            .filter_map(|folder| fs::read_dir(folder.path()).ok())
            .flat_map(|files| files.flatten())
            .filter(|file| {
                file.path().extension().is_some_and(|ext| ext == "jsonl")
                    && file
                        .metadata()
                        .is_ok_and(|meta| self.seen.get(&file.path()) != Some(&stamp(&meta)))
            })
            .map(|file| file.path())
            .collect()
    }

    /// Archives the changed transcripts and returns how many archives were written.
    /// One that cannot be read now is tried again the next time.
    pub fn run(&mut self) -> usize {
        let mut names = HashMap::new();
        let mut written = 0;
        for transcript in self.changed() {
            let Ok(stamp) = fs::metadata(&transcript).map(|meta| stamp(&meta)) else {
                continue;
            };
            if let Ok(changed) = self.archive(&transcript, stamp, &mut names) {
                written += usize::from(changed);
                self.seen.insert(transcript, stamp);
            }
        }
        written
    }

    fn archive(
        &self,
        transcript: &Path,
        (length, time): (u64, i64),
        names: &mut HashMap<String, String>,
    ) -> io::Result<bool> {
        let session = transcript.file_stem().and_then(|name| name.to_str());
        let session = session.ok_or(io::ErrorKind::InvalidData)?;
        let target = self.sessions.join(format!("{session}.json.gz"));
        let known = known(&target).unwrap_or_default();
        if known.length == length && known.written == time && known.format >= FORMAT {
            return Ok(false);
        }
        let parsed = chat::read(transcript)?;
        let records: Vec<_> = parsed.records.into_iter().filter_map(record).collect();
        // A transcript cut short by Claude never replaces the rounds archived earlier.
        if records.is_empty() && !known.records.is_empty() {
            return Ok(false);
        }
        let folder = if parsed.cwd.is_empty() {
            let parent = transcript.parent().and_then(Path::file_name);
            parent.unwrap_or_default().to_string_lossy().into_owned()
        } else {
            parsed.cwd.clone()
        };
        let archive = Archive {
            session,
            project: names
                .entry(folder)
                .or_insert_with_key(|folder| project(folder))
                .clone(),
            title: parsed.title,
            cwd: parsed.cwd,
            transcript,
            machine: &self.machine,
            source: "",
            length,
            written: time,
            format: FORMAT,
            records,
        };
        write(&target, &serde_json::to_vec(&archive)?)?;
        Ok(true)
    }
}

fn stamp(meta: &Metadata) -> (u64, i64) {
    let time = meta.modified().ok();
    let time = time.and_then(|time| time.duration_since(UNIX_EPOCH).ok());
    let ticks = time.map_or(0, |time| (time.as_nanos() / 100) as i64 + UNIX_TICKS);
    (meta.len(), ticks)
}

fn known(file: &Path) -> io::Result<Known> {
    let mut json = Vec::new();
    GzDecoder::new(File::open(file)?).read_to_end(&mut json)?;
    Ok(serde_json::from_slice(&json)?)
}

// Written beside the target and swapped in, so the sync never picks up half a file.
fn write(target: &Path, json: &[u8]) -> io::Result<()> {
    let mut temp = target.as_os_str().to_owned();
    temp.push(format!(".{}.tmp", std::process::id()));
    let temp = PathBuf::from(temp);
    let result = (|| {
        let mut output = GzEncoder::new(File::create(&temp)?, Compression::default());
        output.write_all(json)?;
        output.finish()?;
        // The records window may be reading the old file for a moment.
        for _ in 0..8 {
            if fs::rename(&temp, target).is_ok() {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(150));
        }
        fs::rename(&temp, target)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

fn record(round: chat::Round) -> Option<Record> {
    let question = clean(&round.question);
    if question.is_empty() {
        return None;
    }
    let widgets = round.widgets.into_iter().map(|widget| Widget {
        caption: caption(&widget.code),
        name: widget.name,
        code: widget.code,
    });
    Some(Record {
        question,
        process: round.process,
        answer: round.answer,
        question_ticks: ticks(&round.question_time),
        answer_ticks: ticks(&round.answer_time),
        handed: round.handed,
        widgets: widgets.collect(),
    })
}

// Local clock time, as the window shows it.
fn ticks(timestamp: &str) -> i64 {
    DateTime::parse_from_rfc3339(timestamp).map_or(0, |time| {
        let local = time.with_timezone(&Local).naive_local().and_utc();
        local.timestamp() * 10_000_000
            + i64::from(local.timestamp_subsec_nanos() / 100)
            + UNIX_TICKS
    })
}

fn pattern(text: &str) -> Regex {
    Regex::new(text).unwrap()
}

/// ChatArchive.Clean: the question as it was typed, without the tags wrapped around it.
fn clean(question: &str) -> String {
    static NAME: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"(?s)<command-name>(.*?)</command-name>"));
    static ARGS: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"(?s)<command-args>(.*?)</command-args>"));
    static REMINDER: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"(?s)<system-reminder>.*?</system-reminder>"));
    static TAG: LazyLock<Regex> = LazyLock::new(|| {
        pattern(r"</?(?:command-message|command-name|command-args|local-command-stdout)>")
    });
    static PASTE: LazyLock<Regex> = LazyLock::new(|| pattern(r"<pasted_content[^>]*>\s*"));
    static PASTE_END: LazyLock<Regex> = LazyLock::new(|| pattern(r"\s*</pasted_content[^>]*>"));
    static LINK: LazyLock<Regex> = LazyLock::new(|| pattern(r#"file:///[^\s<>"]+"#));

    let command = NAME.captures(question).map(|name| {
        let args = ARGS.captures(question);
        let args = args.map_or(String::new(), |args| format!(" {}", args[1].trim()));
        name[1].trim().to_owned() + &args
    });
    let text = REMINDER.replace_all(command.as_deref().unwrap_or(question), "");
    let text = TAG.replace_all(&text, "");
    let text = PASTE.replace_all(&text, "【粘贴的内容】\n");
    let text = PASTE_END.replace_all(&text, "\n【粘贴结束】");
    let text = LINK.replace_all(&text, |link: &Captures| unescape(&link[0]));
    text.trim().to_owned()
}

// %E5%8D… becomes readable; whatever is not valid UTF-8 stays as written.
fn unescape(link: &str) -> String {
    static ESCAPES: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?:%[0-9A-Fa-f]{2})+"));
    let decoded = ESCAPES.replace_all(link, |run: &Captures| {
        let run = &run[0];
        let bytes: Vec<u8> = (0..run.len() / 3)
            .map(|i| u8::from_str_radix(&run[i * 3 + 1..i * 3 + 3], 16).unwrap())
            .collect();
        let mut text = String::new();
        let mut at = 0;
        for chunk in bytes.utf8_chunks() {
            text.push_str(chunk.valid());
            at += chunk.valid().len();
            let end = at + chunk.invalid().len();
            text.push_str(&run[at * 3..end * 3]);
            at = end;
        }
        text
    });
    decoded.into_owned()
}

/// ChatWidget.CaptionOf: an SVG's title, or the first heading of an HTML drawing.
fn caption(code: &str) -> String {
    static TITLE: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?is)<title>(.*?)</title>"));
    static HEADING: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"(?is)<h[1-6][^>]*>(.*?)</h[1-6]>"));
    static TAG: LazyLock<Regex> = LazyLock::new(|| pattern(r"<[^>]+>"));
    static ENTITY: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"&(?:#(\d+)|#[xX]([0-9a-fA-F]+)|([A-Za-z]+));"));

    let Some(title) = TITLE.captures(code).or_else(|| HEADING.captures(code)) else {
        return String::new();
    };
    let text = TAG.replace_all(&title[1], "");
    let text = ENTITY.replace_all(&text, |entity: &Captures| {
        let number = match (entity.get(1), entity.get(2)) {
            (Some(number), _) => number.as_str().parse().ok(),
            (_, Some(number)) => u32::from_str_radix(number.as_str(), 16).ok(),
            _ => named(&entity[3]),
        };
        let letter = number.and_then(char::from_u32);
        letter.map_or(entity[0].to_owned(), String::from)
    });
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn named(entity: &str) -> Option<u32> {
    let letter = match entity {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => '\u{a0}',
        "middot" => '·',
        "times" => '×',
        "copy" => '©',
        "deg" => '°',
        "ndash" => '–',
        "mdash" => '—',
        "hellip" => '…',
        "bull" => '•',
        "larr" => '←',
        "uarr" => '↑',
        "rarr" => '→',
        "darr" => '↓',
        "le" => '≤',
        "ge" => '≥',
        "ne" => '≠',
        _ => return None,
    };
    Some(letter.into())
}

/// ChatArchive.ProjectName: the repository a conversation ran in, else the folder's own name.
fn project(folder: &str) -> String {
    let lower = folder.to_lowercase();
    if lower.contains("scratch-workspaces") || lower.contains("scratch--workspaces") {
        return "临时会话".to_owned();
    }
    let path = Path::new(folder);
    let name = |path: &Path| {
        let name = path.file_name().unwrap_or(path.as_os_str());
        name.to_string_lossy().into_owned()
    };
    if path.is_dir() {
        let repository = path.ancestors().find(|dir| dir.join(".git").exists());
        return name(repository.unwrap_or(path));
    }
    // A transcript folder name such as "E--code-encode-Octopus": its last part.
    let last = folder
        .rsplit(['\\', '/', '-'])
        .find(|part| !part.is_empty());
    last.unwrap_or(folder).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn archived(file: &Path) -> Value {
        let mut json = String::new();
        let mut input = GzDecoder::new(File::open(file).unwrap());
        input.read_to_string(&mut json).unwrap();
        serde_json::from_str(&json).unwrap()
    }

    #[test]
    fn questions_lose_their_wrapping() {
        assert_eq!(
            clean("<command-message>x</command-message>\n<command-name>/kte</command-name>\n<command-args> a b </command-args>"),
            "/kte a b"
        );
        assert_eq!(
            clean("看 <system-reminder>hidden\n</system-reminder>file:///E:/%E5%8D%95%FF.txt"),
            "看 file:///E:/单%FF.txt"
        );
        assert_eq!(
            clean("<pasted_content id=\"1\">\n日志\n</pasted_content id=\"1\"> 修一下"),
            "【粘贴的内容】\n日志\n【粘贴结束】 修一下"
        );
    }

    #[test]
    fn captions_and_clock() {
        let code = "<svg><Title> A &amp;\n B &#26085;&#x672c; &unknown; <b>x</b></Title></svg>";
        assert_eq!(caption(code), "A & B 日本 &unknown; x");
        assert_eq!(caption("<h2 class=\"sr\">流程</h2><h3>no</h3>"), "流程");
        assert_eq!(caption("<div/>"), "");
        assert_eq!(ticks("not a time"), 0);
        let whole = ticks("2026-11-01T10:00:00Z");
        assert_eq!(ticks("2026-11-01T10:00:00.1234567Z") - whole, 1_234_567);
        assert_eq!(ticks("2026-11-01T18:00:00+08:00"), whole);
    }

    #[test]
    fn only_changed_transcripts_are_written() {
        let dir = tempfile::tempdir().unwrap();
        let projects = dir.path().join("projects");
        let sessions = dir.path().join("sessions");
        let folder = projects.join("E--code-demo");
        fs::create_dir_all(&folder).unwrap();
        fs::create_dir_all(&sessions).unwrap();
        let transcript = folder.join("one.jsonl");
        let ask = |text: &str| {
            format!("{{\"type\":\"user\",\"turnOrigin\":\"human\",\"timestamp\":\"2026-11-01T10:00:00Z\",\"message\":{{\"content\":\"{text}\"}}}}\n")
        };
        fs::write(&transcript, ask("first")).unwrap();
        fs::write(folder.join("notes.txt"), "ignored").unwrap();

        let mut archiver = Archiver::new(projects.clone(), sessions.clone());
        assert_eq!(archiver.changed(), std::slice::from_ref(&transcript));
        assert_eq!(archiver.run(), 1);
        assert!(archiver.changed().is_empty());
        let archive = archived(&sessions.join("one.json.gz"));
        assert_eq!(archive["Project"], "demo");
        assert_eq!(archive["Format"], FORMAT);
        assert_eq!(archive["Records"][0]["Question"], "first");
        assert_eq!(archive["Records"][0]["AnswerTicks"], 0);

        // Another start knows the archive from its own fields.
        let mut again = Archiver::new(projects, sessions.clone());
        assert_eq!(again.changed().len(), 1);
        assert_eq!(again.run(), 0);

        fs::write(&transcript, ask("first") + &ask("second")).unwrap();
        assert_eq!(again.run(), 1);
        let file = sessions.join("one.json.gz");
        assert_eq!(archived(&file)["Records"].as_array().unwrap().len(), 2);

        // A transcript emptied by Claude keeps the archived rounds.
        fs::write(&transcript, "").unwrap();
        assert_eq!(again.run(), 0);
        assert_eq!(archived(&file)["Records"].as_array().unwrap().len(), 2);
        assert_eq!(fs::read_dir(&sessions).unwrap().count(), 1);
    }
}
