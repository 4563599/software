//! 题库: the rounds of Claude and Codex conversations that were marked for the question bank. The notes page takes
//! each over as an encrypted record under 待整理 (client\web\bank.js), so nothing is kept here.
//! A round is marked by saying "加入题库" in the conversation, with a category if wanted ("加入题库：Java / 集合"), about
//! the question in the same message or, without one, the answer before it; by asking with /tiku (skills\tiku), unless
//! the message says not to; or with the button in the AI records window, which lists the round in bank.json. Finished
//! questions can be written into the folder bank (Written).

use std::collections::HashMap;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

use chrono::{DateTime, Local, TimeZone};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::files::{self, pattern, trim, UNIX_TICKS};

// A message in which the words come up along the way is no request.
const LONGEST_LINE: usize = 80;
const LONGEST_MESSAGE: usize = 2000;

#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct Archive {
    session: String,
    project: Option<String>,
    source: Option<String>,
    records: Vec<Record>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct Record {
    question: Option<String>,
    answer: Option<String>,
    question_ticks: Option<f64>,
}

/// bank.json, written by the AI records window.
#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct Picked {
    items: Vec<Pick>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct Pick {
    session: String,
    question_ticks: f64,
}

/// A marked round as the notes page gets it. Its id is the same on every computer that has the conversation.
#[derive(Clone, Debug, PartialEq, Serialize)]
struct Round {
    id: String,
    question: String,
    answer: String,
    source: String,
    project: String,
    place: String,
    at: i64,
}

/// Questions written straight into the bank: a Markdown file in the bank folder, which the notes page takes apart.
/// Without text it could not be read, as when the company's encryption took the file.
#[derive(Debug, PartialEq, Serialize)]
struct Written {
    name: String,
    at: i64,
    text: Option<String>,
}

struct Scanned {
    stamp: (u64, f64),
    picked: Vec<f64>,
    rounds: Vec<Round>,
}

pub struct Bank {
    root: PathBuf,
    scanned: Mutex<HashMap<OsString, Scanned>>,
}

impl Bank {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            scanned: Mutex::default(),
        }
    }

    /// Archives are read again only when they, or the rounds picked in them, changed.
    fn rounds(&self) -> Vec<Round> {
        let mut scanned = self.scanned.lock().unwrap_or_else(|lock| lock.into_inner());
        let list: Picked = files::json(&self.root.join("bank.json")).unwrap_or_default();
        let mut picks: HashMap<String, Vec<f64>> = HashMap::new();
        for pick in list.items {
            let session = picks.entry(pick.session).or_default();
            session.push(pick.question_ticks);
        }
        let files = fs::read_dir(self.root.join("sessions"));
        for file in files.into_iter().flatten().flatten() {
            let name = file.file_name();
            let text = name.to_string_lossy();
            let Some(session) = text.strip_suffix(".json.gz") else {
                continue;
            };
            let Ok(stamp) = file.metadata().map(|meta| files::stamp(&meta)) else {
                continue;
            };
            let picked = picks.remove(session).unwrap_or_default();
            let known = scanned.get(&name);
            if known.is_some_and(|known| known.stamp == stamp && known.picked == picked) {
                continue;
            }
            // One that cannot be read now is tried again the next time.
            let rounds = fs::read(file.path()).and_then(|bytes| marked(&bytes, &picked));
            if let Ok(rounds) = rounds {
                let read = Scanned {
                    stamp,
                    picked,
                    rounds,
                };
                scanned.insert(name, read);
            }
        }
        let mut rounds: Vec<_> = scanned
            .values()
            .flat_map(|file| file.rounds.iter().cloned())
            .collect();
        rounds.sort_by(|a, b| (b.at, &a.id).cmp(&(a.at, &b.id)));
        rounds
    }

    fn written(&self) -> Vec<Written> {
        let files = fs::read_dir(self.root.join("bank"));
        let read = |file: fs::DirEntry| {
            let name = file.file_name().into_string().ok()?;
            if !name.to_lowercase().ends_with(".md") {
                return None;
            }
            let time = file.metadata().and_then(|meta| meta.modified()).ok()?;
            Some(Written {
                name,
                at: DateTime::<Local>::from(time).timestamp_millis(),
                text: fs::read_to_string(file.path()).ok(),
            })
        };
        let mut written: Vec<_> = files
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(read)
            .collect();
        written.sort_by(|a, b| a.name.cmp(&b.name));
        written
    }

    /// The answer for the notes page.
    pub fn page(&self, updating: bool) -> String {
        json!({"rounds": self.rounds(), "written": self.written(), "updating": updating})
            .to_string()
    }
}

fn marked(archive: &[u8], picked: &[f64]) -> io::Result<Vec<Round>> {
    let mut json = Vec::new();
    files::gunzip(archive, &mut json)?;
    let json = String::from_utf8(json).map_err(|_| io::ErrorKind::InvalidData)?;
    if picked.is_empty() && !json.contains("题库") {
        return Ok(Vec::new());
    }
    let archive: Archive = serde_json::from_str(&json)?;
    let mut found: Vec<(usize, Round)> = Vec::new();
    let mut add = |at: usize, question: &str, place: String| {
        let record = &archive.records[at];
        let answer = answer(record);
        let ticks = record.question_ticks.unwrap_or(0.0);
        if answer.is_empty() || ticks == 0.0 {
            return;
        }
        let known = found.iter_mut().find(|(known, _)| *known == at);
        if let Some((_, round)) = known {
            // Marked again, perhaps with another category: the later word counts.
            if !place.is_empty() {
                round.place = place;
            }
            return;
        }
        let round = Round {
            id: format!("{}|{ticks:.0}", archive.session),
            question: trim(question).to_owned(),
            answer,
            source: archive.source.clone().unwrap_or("Claude".to_owned()),
            project: archive.project.clone().unwrap_or_default(),
            place,
            at: milliseconds(ticks),
        };
        found.push((at, round));
    };
    // The round an "加入题库" on its own is about: the last one before it that was not such a request itself.
    let mut before = None;
    for (at, record) in archive.records.iter().enumerate() {
        let question = record.question.as_deref().unwrap_or("");
        if picked.contains(&record.question_ticks.unwrap_or(0.0)) {
            add(at, question, String::new());
        }
        let told = answered_place(record.answer.as_deref().unwrap_or(""));
        let Some((rest, mut place)) = asked(question, !told.is_empty()) else {
            before = Some(at);
            continue;
        };
        if place.is_empty() {
            place = told;
        }
        if meaningful(&rest) {
            add(at, &rest, place);
            before = Some(at);
        } else if let Some(at) = before {
            let question = archive.records[at].question.as_deref().unwrap_or("");
            add(at, command(question).unwrap_or(question), place);
        }
    }
    Ok(found.into_iter().map(|(_, round)| round).collect())
}

static WORDS: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?:加入|加到|加进|存入|存到|存进|收进|收入|放进|放到|记到|记入)(?:我的|到)?(?:知识|面试)?题库(?:里面|里|中)?",
    )
});

/// What a message asks for: with the words, or with /tiku alone once the answer named the place, which it does not do
/// for a question that is to stay out or was written into the bank's folder.
fn asked(message: &str, placed: bool) -> Option<(String, String)> {
    let command = command(message);
    let text = command.unwrap_or(message);
    if refused(text) {
        return None;
    }
    request(text)
        .or_else(|| (command.is_some() && placed).then(|| (trim(text).to_owned(), String::new())))
}

/// What follows /tiku. Codex writes it as [$tiku](the skill's file).
fn command(message: &str) -> Option<&str> {
    static COMMAND: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"^\s*(?:[/$]tiku(?-u:\b)|\[\$tiku\]\([^)\n]*\))\s*"));
    let command = COMMAND.find(message)?;
    Some(&message[command.end()..])
}

/// "不要加入题库", "先别把这个放进题库"; "要不加入题库吧" does ask for it.
fn refused(message: &str) -> bool {
    static NOT: LazyLock<Regex> = LazyLock::new(|| {
        pattern(
            r"(?:不(?:要|用|必|让|想|许|准|需要)|(?:^|[^要])不|无需|别|没有?|未)(?:再|把[^，。！？,!?\n]{0,12})?\s*$",
        )
    });
    let words = WORDS.find_iter(message).last();
    words.is_some_and(|words| NOT.is_match(&message[..words.start()]))
}

/// "HashMap 怎么扩容？加入题库：Java / 集合" is the question without the request, and the place named after it.
fn request(message: &str) -> Option<(String, String)> {
    // The place ends where the sentence does.
    static PLACE: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"^\s*[:：,，]?\s*(?:分类)?\s*[:：]?\s*([^。！？!?;；\n]{0,40})"));
    if message.chars().count() > LONGEST_MESSAGE {
        return None;
    }
    let message = message.replace("\r\n", "\n");
    let words = WORDS.find_iter(&message).last()?;
    // Quoted, they are talked about rather than asked for.
    let quoted = |letter: Option<char>| letter.is_some_and(|c| "\"'“”‘’「」『』`《》".contains(c));
    if quoted(message[..words.start()].chars().next_back())
        || quoted(message[words.end()..].chars().next())
    {
        return None;
    }
    let start = message[..words.start()].rfind('\n').map_or(0, |at| at + 1);
    let end = message[words.end()..]
        .find('\n')
        .map_or(message.len(), |at| words.end() + at);
    if message[start..end].chars().count() > LONGEST_LINE {
        return None;
    }
    let place = PLACE.captures(&message[words.end()..end])?;
    let named = trim(&place[1]).trim_end_matches(['吧', '呀', '哦', '，', ',']);
    let named = if filler(named) { "" } else { trim(named) };
    let after = words.end() + place.get(0).unwrap().end();
    let rest = format!("{}\n{}", &message[..words.start()], &message[after..]);
    Some((trim(&rest).to_owned(), named.to_owned()))
}

/// Whether there is a question left beside the request, or only words like "把这个回答帮我".
fn meaningful(rest: &str) -> bool {
    !filler(rest)
}

fn filler(text: &str) -> bool {
    static FILLER: LazyLock<Regex> = LazyLock::new(|| {
        pattern(
            r"(?:把|将|请|帮我|帮忙|麻烦|你|我|给|也|都|再|就|这个|那个|这条|这道|这些|这|上面|上边|上一个|上一条|刚才|刚刚|前面|回答|答案|问题|内容|题目|题|的|了|一下|直接|可以|好的?|谢谢|吧|呀|并|然后|[\s，。,.！!、：:；;~～])+",
        )
    });
    FILLER.replace_all(text, "").chars().count() < 2
}

/// The place Claude or Codex named when it took the request (skills\tiku): "题库分类：Java / 集合 · 面试题".
fn answered_place(answer: &str) -> String {
    static LINE: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"(?m)^[\s>*-]*题库分类\**\s*[:：]\**\s*(.{1,60}?)\s*$"));
    let line = LINE.captures(answer);
    line.map_or(String::new(), |line| line[1].replace(['*', '`'], ""))
}

/// The answer without its drawings and without the line that names the place.
fn answer(record: &Record) -> String {
    static MARKS: LazyLock<Regex> = LazyLock::new(|| {
        pattern(r"(?m)^[ \t]*\[\[widget:[0-9]+\]\][ \t]*\n?|^[ >*-]*题库分类\**[ ]*[:：].*\n?")
    });
    let text = record.answer.as_deref().unwrap_or("").replace("\r\n", "\n");
    trim(&MARKS.replace_all(&text, "")).to_owned()
}

/// Archives keep .NET ticks of the local wall-clock time.
fn milliseconds(ticks: f64) -> i64 {
    let clock = ((ticks - UNIX_TICKS as f64) / 10_000.0) as i64;
    let clock = DateTime::from_timestamp_millis(clock).map(|time| time.naive_utc());
    let time = clock.and_then(|clock| Local.from_local_datetime(&clock).earliest());
    time.map_or(0, |time| time.timestamp_millis())
}

#[cfg(test)]
mod tests {
    use flate2::Compression;
    use serde_json::Value;

    use super::*;

    const DAY: i64 = 639_029_952_000_000_000;

    fn round(question: &str, answer: &str, at: i64) -> Value {
        json!({"Question": question, "Answer": answer, "QuestionTicks": DAY + at * 600_000_000})
    }

    fn found(records: &[Value], picked: &[f64]) -> Vec<(String, String, String)> {
        let archive = json!({"Session": "s1", "Project": "java", "Records": records});
        let bytes = files::gzip(archive.to_string().as_bytes(), Compression::fast()).unwrap();
        let rounds = marked(&bytes, picked).unwrap().into_iter();
        rounds
            .map(|round| (round.question, round.answer, round.place))
            .collect()
    }

    fn one(question: &str, answer: &str, place: &str) -> Vec<(String, String, String)> {
        vec![(question.to_owned(), answer.to_owned(), place.to_owned())]
    }

    #[test]
    fn a_request_is_about_its_own_question_or_the_answer_before() {
        let ask = round("抽象类与接口的区别？", "## 语法区别", 0);
        for (request, reply, place) in [
            ("加入题库", "好的", ""),
            ("把这个回答加入题库吧", "", ""),
            ("帮我把上面的答案存到题库里。", "", ""),
            (
                "加入题库：Java / 面向对象、接口",
                "好的",
                "Java / 面向对象、接口",
            ),
            ("加入题库 Java", "", "Java"),
            (
                "加入面试题库",
                "已记下。\n\n题库分类：**Java / 面向对象 · 面试题**",
                "Java / 面向对象 · 面试题",
            ),
        ] {
            let rounds = found(&[ask.clone(), round(request, reply, 1)], &[]);
            assert_eq!(
                rounds,
                one("抽象类与接口的区别？", "## 语法区别", place),
                "{request}"
            );
        }
        let own = round(
            "HashMap 怎么扩容？加入题库：Java / 集合",
            "翻倍\r\n[[widget:0]]\n题库分类：Java / 集合",
            1,
        );
        assert_eq!(
            found(&[ask.clone(), own], &[]),
            one("HashMap 怎么扩容？", "翻倍", "Java / 集合")
        );
        let split = round("协程是什么\n加入题库", "挂起函数", 1);
        assert_eq!(found(&[ask, split], &[]), one("协程是什么", "挂起函数", ""));
    }

    #[test]
    fn talk_about_the_bank_is_no_request() {
        let ask = round("抽象类与接口的区别？", "## 语法区别", 0);
        for text in [
            "对话里说“加入题库”就会收进去吗",
            "我想做一个面试题库还有知识题库",
            "题库在哪里",
            &format!(
                "{}加入题库{}",
                "很长的一句话".repeat(8),
                "后面还有很多字".repeat(6)
            ),
        ] {
            assert_eq!(
                found(&[ask.clone(), round(text, "嗯", 1)], &[]),
                [],
                "{text}"
            );
        }
        assert_eq!(found(&[round("加入题库", "没有内容", 0)], &[]), []);
    }

    #[test]
    fn the_command_takes_its_question_once_the_answer_names_the_place() {
        let ask = round("抽象类与接口的区别？", "## 语法区别", 0);
        let place = "Java / 集合 · 面试题";
        let answer = &format!("翻倍\n\n题库分类：{place}");
        for command in ["/tiku", "$tiku", r"[$tiku](C:\skills\tiku\SKILL.md)"] {
            let own = round(&format!("{command} HashMap 怎么扩容？"), answer, 1);
            assert_eq!(
                found(&[ask.clone(), own], &[]),
                one("HashMap 怎么扩容？", "翻倍", place),
                "{command}"
            );
            for request in ["", " 加入题库", " 把上一个回答加入题库。"] {
                let request = format!("{command}{request}");
                let line = round(&request, &format!("题库分类：{place}"), 1);
                assert_eq!(
                    found(&[ask.clone(), line], &[]),
                    one("抽象类与接口的区别？", "## 语法区别", place),
                    "{request}"
                );
            }
        }
        let long = format!("/tiku 什么意思？\n{}", "日志\n".repeat(LONGEST_MESSAGE));
        assert_eq!(found(&[round(&long, answer, 1)], &[]).len(), 1);
        for (question, answer) in [
            ("/tiku HashMap 怎么扩容？", "翻倍"),
            ("/tiku HashMap 怎么扩容？不要加入题库", answer),
            ("/tikus HashMap 怎么扩容？", answer),
            ("HashMap 怎么扩容？", answer),
        ] {
            assert_eq!(found(&[round(question, answer, 1)], &[]), [], "{question}");
        }
        // Changed their mind: the title goes without the command.
        let out = round("/tiku HashMap 怎么扩容？", "翻倍", 1);
        assert_eq!(
            found(&[out, round("加入题库", "", 2)], &[]),
            one("HashMap 怎么扩容？", "翻倍", "")
        );
    }

    #[test]
    fn a_question_that_is_to_stay_out_is_no_request() {
        for text in [
            "不要加入题库",
            "HashMap 怎么扩容？不加入题库",
            "HashMap 怎么扩容？先别把这个放进题库",
            "默认加入，除非我说不让加入题库",
            "怎么没有加入题库",
        ] {
            assert!(refused(text), "{text}");
        }
        for text in [
            "要不加入题库吧",
            "别忘了加入题库",
            "能不能把这个加入题库",
            "HashMap 我不懂，加入题库",
        ] {
            assert!(!refused(text), "{text}");
        }
    }

    #[test]
    fn a_round_is_listed_once_and_the_later_place_counts() {
        let records = [
            round("抽象类与接口的区别？", "## 语法区别", 0),
            round("加入题库", "好的", 1),
            round("加入题库：Java / 面向对象", "好的", 2),
            round("天气", "晴", 3),
        ];
        let weather = (DAY + 3 * 600_000_000) as f64;
        let rounds = found(&records, &[weather]);
        assert_eq!(rounds.len(), 2);
        assert_eq!(rounds[0].2, "Java / 面向对象");
        assert_eq!(rounds[1].0, "天气");
    }

    #[test]
    fn picks_are_noticed_without_a_change_to_the_archive() {
        let root = std::env::temp_dir().join(format!("tnotes-bank-{}", std::process::id()));
        fs::create_dir_all(root.join("sessions")).unwrap();
        let archive =
            json!({"Session": "s1", "Source": "Codex", "Records": [round("天气", "晴", 0)]});
        let bytes = files::gzip(archive.to_string().as_bytes(), Compression::fast()).unwrap();
        fs::write(root.join("sessions/s1.json.gz"), bytes).unwrap();
        let bank = Bank::new(root.clone());
        assert_eq!(bank.rounds(), []);
        let picked = json!({"Version": 1, "Items": [{"Session": "s1", "QuestionTicks": DAY}]});
        fs::write(root.join("bank.json"), picked.to_string()).unwrap();
        let rounds = bank.rounds();
        assert_eq!(rounds.len(), 1);
        assert_eq!(rounds[0].id, format!("s1|{:.0}", DAY as f64));
        assert_eq!(rounds[0].source, "Codex");
        let page: Value = serde_json::from_str(&bank.page(true)).unwrap();
        assert_eq!(page["updating"], true);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn written_questions_are_passed_on_as_they_are() {
        let root = std::env::temp_dir().join(format!("tnotes-written-{}", std::process::id()));
        let bank = Bank::new(root.clone());
        assert_eq!(bank.written(), []);
        fs::create_dir_all(root.join("bank")).unwrap();
        for (name, bytes) in [
            ("2.md", "@@ Java / 集合\n# HashMap\n数组".as_bytes()),
            ("1.md", b"\xff\xfe%TSD"),
            ("notes.txt", b"no question"),
        ] {
            fs::write(root.join("bank").join(name), bytes).unwrap();
        }
        let written = bank.written();
        let text = Some("@@ Java / 集合\n# HashMap\n数组".to_owned());
        assert_eq!(written.len(), 2);
        assert_eq!(
            (written[0].name.as_str(), &written[0].text),
            ("1.md", &None)
        );
        assert_eq!(
            (written[1].name.as_str(), &written[1].text),
            ("2.md", &text)
        );
        assert!(written[1].at > 0);
        fs::remove_dir_all(root).unwrap();
    }
}
