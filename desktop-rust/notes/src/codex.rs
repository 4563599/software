//! Codex conversations for the AI records window. Codex (the desktop app and the CLI) keeps them in SQLite
//! under ~/.codex: the threads in state_<n>.sqlite, their messages in thread_history_<n>.sqlite. Each one the
//! user started becomes <records>\sessions\codex-<id>.json.gz, in the format of the Claude archives, so the
//! window reads, searches and syncs both alike. The databases are only read.
//! Runs before each sync, and for the window: tnotes-backend.exe export-codex <records>\sessions

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use chrono::{Local, Offset, TimeZone, Utc};
use flate2::Compression;
use regex::{Captures, Regex};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::env_path;
use crate::files::{self, pattern, trim, UNIX_TICKS};
use crate::sqlite::Database;

// Raised when the way messages are cleaned changes, so every conversation is written again.
const FORMAT: u32 = 3;

#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
struct Archive<'a> {
    session: String,
    project: String,
    title: &'a str,
    cwd: &'a str,
    transcript: &'static str,
    machine: &'a str,
    source: &'static str,
    length: u8,
    written: u8,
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
}

/// codex-export.json: what each conversation looked like when it was last written.
#[derive(Default, Serialize, Deserialize)]
struct Exported {
    version: u32,
    threads: BTreeMap<String, String>,
}

struct Thread {
    id: String,
    cwd: String,
    title: String,
    created: i64,
}

/// Exports this computer's conversations. Returns how many archives were written.
pub fn export(sessions: &Path) -> io::Result<usize> {
    let home = env_path("CODEX_HOME").filter(|dir| dir.is_absolute());
    let user = || env_path("USERPROFILE").or_else(|| env_path("HOME"));
    match home.or_else(|| Some(user()?.join(".codex"))) {
        Some(home) => {
            let machine = std::env::var("COMPUTERNAME").unwrap_or_default();
            export_from(&home, sessions, &machine)
        }
        None => Ok(0),
    }
}

fn export_from(home: &Path, sessions: &Path, machine: &str) -> io::Result<usize> {
    let databases = (latest(home, "state_"), latest(home, "thread_history_"));
    let (Some(state), Some(history)) = databases else {
        return Ok(0);
    };
    fs::create_dir_all(sessions)?;
    let memo = sessions.with_file_name("codex-export.json");
    let mut exported: Exported = files::json(&memo).unwrap_or_default();
    let before = exported.threads.clone();
    let state = Database::open(&state)?;
    let history = Database::open(&history)?;
    let progress = progress(&history)?;
    let sidebar = sidebar(home, &state);
    let mut written = 0;
    for thread in threads(&state)? {
        let Some(progress) = progress.get(&thread.id) else {
            continue;
        };
        let Thread { id, cwd, title, .. } = &thread;
        let listed = sidebar.get(id);
        let under = listed.map_or("", String::as_str);
        let signature = format!("{FORMAT}:{progress}:{title}:{cwd}:{under}");
        let file = sessions.join(format!("codex-{id}.json.gz"));
        if exported.threads.get(id) == Some(&signature) && file.exists() {
            continue;
        }
        let records = rounds(&history, &thread)?;
        if !records.is_empty() {
            // Codex stores folders as \\?\D:\...; shown without that prefix.
            let cwd = cwd.strip_prefix(r"\\?\").unwrap_or(cwd);
            let archive = Archive {
                session: format!("codex-{id}"),
                project: listed.cloned().unwrap_or_else(|| project(cwd)),
                title,
                cwd,
                transcript: "",
                machine,
                source: "Codex",
                length: 0,
                written: 0,
                records,
            };
            let json = serde_json::to_vec(&archive)?;
            files::replace(&file, &files::gzip(&json, Compression::best())?)?;
            written += 1;
        }
        exported.threads.insert(thread.id, signature);
    }
    if exported.threads != before {
        exported.version = 1;
        files::replace(&memo, &serde_json::to_vec(&exported)?)?;
    }
    Ok(written)
}

/// state_5.sqlite today; a newer Codex may number it higher.
fn latest(home: &Path, name: &str) -> Option<PathBuf> {
    let number = |file: &fs::DirEntry| {
        let file = file.file_name();
        let digits = file.to_str()?.strip_prefix(name)?.strip_suffix(".sqlite")?;
        let whole = digits.bytes().all(|byte| byte.is_ascii_digit());
        digits.parse::<u64>().ok().filter(|_| whole)
    };
    let files = fs::read_dir(home).ok()?.flatten();
    let newest = files.filter_map(|file| Some((number(&file)?, file.path())));
    newest.max().map(|(_, path)| path)
}

/// Only conversations the user started: not sub-agents, approval reviews and the like.
fn threads(state: &Database) -> io::Result<Vec<Thread>> {
    let mut threads = Vec::new();
    let sql = "SELECT id, cwd, COALESCE(NULLIF(name, ''), title), created_at_ms FROM threads \
               WHERE thread_source IN ('user','voice_chat')";
    state.query(sql, None, |row| {
        let id = row.text(0);
        let safe = id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
        if safe && (8..=80).contains(&id.len()) {
            threads.push(Thread {
                id,
                cwd: row.text(1),
                title: row.text(2),
                created: row.number(3),
            });
        }
    })?;
    Ok(threads)
}

/// How far each conversation's messages have been recorded: a cheap way to see which ones changed (counting
/// the messages themselves would read the whole 200 MB database).
fn progress(history: &Database) -> io::Result<HashMap<String, String>> {
    let recorded = "SELECT thread_id, next_rollout_ordinal, next_rollout_byte_offset \
                    FROM thread_history_projection_state";
    let counted =
        "SELECT thread_id, COUNT(*), MAX(rollout_ordinal) FROM thread_items GROUP BY thread_id";
    let mut progress = HashMap::new();
    let mut read = |sql| {
        history.query(sql, None, |row| {
            progress.insert(row.text(0), format!("{}:{}", row.number(1), row.number(2)));
        })
    };
    read(recorded).or_else(|_| read(counted))?;
    Ok(progress)
}

/// The project each conversation sits under in the Codex sidebar. The app keeps the assignment in
/// .codex-global-state.json (by older project ids) and the names in the projects table; a conversation can
/// have moved to another folder since (a worktree), so its folder is not a reliable guide.
fn sidebar(home: &Path, state: &Database) -> HashMap<String, String> {
    let mut names = HashMap::new();
    let _ = state.query("SELECT id, name FROM projects", None, |row| {
        names.insert(row.text(0), row.text(1));
    });
    let global: Value = files::json(&home.join(".codex-global-state.json")).unwrap_or_default();
    let hosts = global["app-server-project-id-by-legacy-project-id-by-host"].as_object();
    let hosts: Vec<_> = hosts.into_iter().flat_map(|hosts| hosts.values()).collect();
    let named = |assignment: &Value| {
        let id = assignment["projectId"].as_str()?;
        let current = hosts.iter().rev().find_map(|host| host[id].as_str());
        let known = |id: &str| names.get(id).filter(|name| !name.is_empty()).cloned();
        let local = || {
            global["local-projects"][id]["name"]
                .as_str()
                .map(str::to_owned)
        };
        let name = current
            .and_then(known)
            .or_else(|| known(id))
            .or_else(local)?;
        let name = trim(&name);
        // Some projects are named by their full path; the last folder reads better in the list.
        let path = Path::new(name);
        let folder = path.file_name().filter(|_| path.is_absolute());
        let name = folder.map_or(name.into(), |folder| folder.to_string_lossy());
        (!name.is_empty()).then(|| name.into_owned())
    };
    let assigned = global["thread-project-assignments"].as_object();
    let assigned = assigned.into_iter().flatten();
    assigned
        .filter_map(|(thread, assignment)| Some((thread.clone(), named(assignment)?)))
        .collect()
}

/// The repository folder the conversation ran in, as for Claude ("software", "Octopus").
fn project(cwd: &str) -> String {
    if cwd.is_empty() {
        return "Codex".to_owned();
    }
    if cwd.to_lowercase().contains("scratch-workspaces") {
        return "临时会话".to_owned();
    }
    let path = Path::new(cwd);
    let exists = path.exists();
    let repository = path
        .ancestors()
        .find(|dir| exists && dir.join(".git").exists());
    let name = repository.unwrap_or(path).file_name();
    name.map_or(cwd.to_owned(), |name| name.to_string_lossy().into_owned())
}

// The local clock, as the Claude archives store it.
fn ticks(milliseconds: i64) -> i64 {
    let time = Local.timestamp_millis_opt(milliseconds).earliest();
    let offset = time.map_or(0, |time| time.offset().fix().local_minus_utc());
    (milliseconds + i64::from(offset) * 1000) * 10_000 + UNIX_TICKS
}

/// Rounds as the Claude parser makes them: each typed message starts one; Codex's final answer of the round
/// is the answer, its other messages ("commentary", written while working) are the process.
fn rounds(history: &Database, thread: &Thread) -> io::Result<Vec<Record>> {
    let first = |times: &[i64]| times.iter().copied().find(|time| *time != 0);
    let now = Utc::now().timestamp_millis();
    let mut records: Vec<Record> = Vec::new();
    // Where the final answer of the round being read is among its texts.
    let mut last = None;
    let sql = "SELECT item_type, item_json, created_at_ms, started_at_ms, completed_at_ms \
               FROM thread_items WHERE thread_id=? AND item_type IN ('userMessage','agentMessage') \
               ORDER BY rollout_ordinal";
    history.query(sql, Some(&thread.id), |row| {
        let Ok(item) = serde_json::from_str::<Value>(&row.text(1)) else {
            return;
        };
        let [created, started, completed] = [2, 3, 4].map(|column| row.number(column));
        let time = first(&[created, completed, started, thread.created]).unwrap_or(now);
        if row.text(0) == "userMessage" {
            let (question, handed) = message(&item);
            if question.is_empty() {
                return;
            }
            settle(records.last_mut(), last.take());
            records.push(Record {
                question,
                process: Vec::new(),
                answer: String::new(),
                question_ticks: ticks(time),
                answer_ticks: 0,
                handed,
            });
        } else if let Some(round) = records.last_mut() {
            let text = trim(item["text"].as_str().unwrap_or(""));
            if text.is_empty() {
                return;
            }
            if item["phase"] == "final_answer" {
                last = Some(round.process.len());
            }
            round.process.push(text.to_owned());
            round.answer_ticks = ticks(first(&[completed, time]).unwrap_or(now));
        }
    })?;
    settle(records.last_mut(), last);
    Ok(records)
}

// Takes the answer out of the round's texts: the final one, else the last.
fn settle(round: Option<&mut Record>, last: Option<usize>) {
    if let Some(round) = round.filter(|round| !round.process.is_empty()) {
        let answer = last.unwrap_or(round.process.len() - 1);
        round.answer = round.process.remove(answer);
    }
}

fn message(item: &Value) -> (String, bool) {
    let parts = item["content"].as_array().map_or(&[][..], Vec::as_slice);
    let texts: Vec<_> = parts
        .iter()
        .filter(|part| part["type"] == "text")
        .filter_map(|part| part["text"].as_str())
        .filter(|text| !trim(text).is_empty())
        .collect();
    let pictures = parts
        .iter()
        .filter(|part| part["type"] == "localImage" || part["type"] == "image")
        .count();
    let (mut text, automated) = clean(&texts.join("\n\n"));
    if pictures > 0 {
        let gap = if text.is_empty() { "" } else { "\n\n" };
        text += &format!("{gap}[附图 {pictures} 张]");
    }
    (text, automated)
}

/// The question without what the app adds around it, and whether an automation asked it.
fn clean(raw: &str) -> (String, bool) {
    static BEAT: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"(?s)^\s*<heartbeat>.*?<instructions>(.*?)</instructions>"));
    static NOTHING: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"^\s*<no retained transcript delta entries>\s*$"));
    static REPLY: LazyLock<Regex> = LazyLock::new(|| {
        let tag = "send_user_message_question_reply>";
        pattern(&format!(r"(?s)<{tag}\s*(.*?)\s*</{tag}"))
    });
    static PAGE: LazyLock<Regex> = LazyLock::new(|| {
        let tag = "in-app-browser-context";
        pattern(&format!(r"(?s)<{tag}(?-u:\b)[^>]*>.*?</{tag}>\s*"))
    });
    static LINK: LazyLock<Regex> = LazyLock::new(|| pattern(r#"file:///[^\s<>"]+"#));

    let (text, files) = attachments(raw);
    let mut text = decode(text).into_owned();
    if !files.is_empty() {
        text += &format!("\n\n[附件：{}]", files.join("、"));
    }
    // An automation's run: its instructions stand in for the question.
    if let Some(beat) = BEAT.captures(&text) {
        return (format!("【自动化任务】{}", trim(&beat[1])), true);
    }
    if NOTHING.is_match(&text) {
        return (String::new(), false);
    }
    // The answer to a question Codex asked, and the page open in the in-app browser.
    let text = REPLY.replace_all(&text, "$1");
    let text = PAGE.replace_all(&text, "【附带了浏览器页面内容】\n");
    // file:///D:/%E5%8D… links shown as the readable path.
    let text = LINK.replace_all(&text, |link: &Captures| {
        unescape(&link[0]).unwrap_or_else(|| link[0].to_owned())
    });
    (trim(&text).to_owned(), false)
}

/// A message with attachments arrives as "# Files mentioned by the user:", one "## name: path" line per file
/// (with notes such as "Image attachment: true"), then "## My request:" or "## My request for Codex:" and what
/// was typed. Pasted pictures are counted as pictures; other files are named.
fn attachments(text: &str) -> (&str, Vec<&str>) {
    static LIST: LazyLock<Regex> = LazyLock::new(|| {
        let request = r"## My request(?: for Codex)?:[ \t]*\r?\n?";
        pattern(&format!(
            r"(?s)^\s*# Files mentioned by the user:\s*\n(.*?)\n{request}"
        ))
    });
    static FILE: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?m)^## (.+?):\s"));
    let Some(list) = LIST.captures(text) else {
        return (text, Vec::new());
    };
    let files = FILE.captures_iter(list.get(1).unwrap().as_str());
    let files = files.map(|file| trim(file.get(1).unwrap().as_str()));
    let files = files.filter(|name| !name.starts_with("codex-clipboard-"));
    (&text[list[0].len()..], files.collect())
}

// The composer stores some characters as HTML references (有 as &#x6709;, a space as &#x20;).
fn decode(text: &str) -> Cow<'_, str> {
    static ENTITY: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"&(?:#x([0-9a-fA-F]{1,6})|#([0-9]{1,7})|([a-z]+));"));
    ENTITY.replace_all(text, |entity: &Captures| {
        let letter = match (entity.get(1), entity.get(2)) {
            (Some(number), _) => u32::from_str_radix(number.as_str(), 16).ok(),
            (_, Some(number)) => number.as_str().parse().ok(),
            _ => match &entity[3] {
                "amp" => Some('&'.into()),
                "lt" => Some('<'.into()),
                "gt" => Some('>'.into()),
                "quot" => Some('"'.into()),
                "apos" => Some('\''.into()),
                "nbsp" => Some(' '.into()),
                _ => None,
            },
        };
        let letter = letter.filter(|code| *code > 0).and_then(char::from_u32);
        letter.map_or(entity[0].to_owned(), String::from)
    })
}

// decodeURIComponent: a link with anything wrong in it stays as written.
fn unescape(link: &str) -> Option<String> {
    let mut parts = link.split('%');
    let mut bytes = parts.next()?.as_bytes().to_vec();
    for part in parts {
        let code = part.get(..2).filter(|code| !code.starts_with('+'))?;
        bytes.push(u8::from_str_radix(code, 16).ok()?);
        bytes.extend(&part.as_bytes()[2..]);
    }
    String::from_utf8(bytes).ok()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn questions_lose_what_the_app_adds() {
        let text = |raw: &str| clean(raw).0;
        assert_eq!(text("<no retained transcript delta entries>"), "");
        assert_eq!(
            text("不是只&#x6709;**`CARO_MAX`&#x20;**&#x20;a &amp; b &#26159; &unknown;"),
            "不是只有**`CARO_MAX` ** a & b 是 &unknown;"
        );
        let list = "\n# Files mentioned by the user:\n\n## codex-clipboard-1a.png: C:\\T\\codex-clipboard-1a.png\n";
        assert_eq!(
            text(&format!("{list}\n## My request for Codex:\n看这个图")),
            "看这个图"
        );
        let kotlin = "## Main.kt: E:\\app\\Main.kt\nImage attachment: true\n";
        assert_eq!(
            text(&format!("{list}{kotlin}\n## My request:\n改一下")),
            "改一下\n\n[附件：Main.kt]"
        );
        let link = |path| text(&format!("see file:///D:/{path}"));
        assert_eq!(link("%E5%8D%8F%E8%AE%AE.html"), "see file:///D:/协议.html");
        assert_eq!(link("%E5%8D.html"), "see file:///D:/%E5%8D.html");
        assert_eq!(link("100%"), "see file:///D:/100%");
        assert_eq!(
            text("<in-app-browser-context source=\"a\">page</in-app-browser-context>\nwhy?"),
            "【附带了浏览器页面内容】\nwhy?"
        );
        assert_eq!(
            text("<send_user_message_question_reply> use blue </send_user_message_question_reply>"),
            "use blue"
        );
        let beat =
            "<heartbeat><id>a</id><instructions>check the build\n</instructions></heartbeat>";
        assert_eq!(
            clean(beat),
            ("【自动化任务】check the build".to_owned(), true)
        );
    }

    #[test]
    fn conversations_become_archives() {
        let dir = tempfile::tempdir().unwrap();
        let sessions = dir.path().join("records").join("sessions");
        let state = Database::create(&dir.path().join("state_5.sqlite"));
        let history = Database::create(&dir.path().join("thread_history_1.sqlite"));
        let run = |database: &Database, sql: &str| database.query(sql, None, |_| ()).unwrap();
        run(
            &state,
            "CREATE TABLE threads (id, cwd, title, name, created_at_ms, thread_source)",
        );
        run(
            &state,
            r"INSERT INTO threads VALUES
            ('0001-user-thread', '\\?\Q:\gone\my-repo', 'Fix the login page', NULL, 1790000000000, 'user'),
            ('0002-review', '', 'review', '', 1790000000000, 'guardian_review')",
        );
        run(
            &history,
            "CREATE TABLE thread_history_projection_state
            (thread_id, next_rollout_ordinal, next_rollout_byte_offset)",
        );
        run(
            &history,
            "INSERT INTO thread_history_projection_state VALUES
            ('0001-user-thread', 7, 700), ('0002-review', 1, 100)",
        );
        run(
            &history,
            "CREATE TABLE thread_items (thread_id, item_type, item_json, created_at_ms,
            started_at_ms, completed_at_ms, rollout_ordinal)",
        );
        let ordinal = std::cell::Cell::new(0);
        let add = |kind: &str, item: Value| {
            ordinal.set(ordinal.get() + 1);
            let at = ordinal.get();
            let time = 1_790_000_000_000_i64 + at * 1000;
            let sql = "INSERT INTO thread_items VALUES ('0001-user-thread', '{kind}', ?, {time}, NULL, {time}, {at})";
            let sql = sql
                .replace("{kind}", kind)
                .replace("{time}", &time.to_string());
            let sql = sql.replace("{at}", &at.to_string());
            history
                .query(&sql, Some(&item.to_string()), |_| ())
                .unwrap();
        };
        let ask = |text: &str| {
            add(
                "userMessage",
                json!({"content": [{"type": "text", "text": text}, {"type": "image"}]}),
            )
        };
        let say =
            |text: &str, phase: &str| add("agentMessage", json!({"text": text, "phase": phase}));
        say("before any question", "final_answer");
        ask("为什么是红色？");
        say("Looking.", "commentary");
        say("The border uses the error colour.", "final_answer");
        say("One more note.", "commentary");
        ask("<heartbeat><instructions>check the build</instructions></heartbeat>");

        let export = || export_from(dir.path(), &sessions, "PC-1").unwrap();
        let read = || {
            let bytes = fs::read(sessions.join("codex-0001-user-thread.json.gz")).unwrap();
            let mut json = Vec::new();
            files::gunzip(&bytes, &mut json).unwrap();
            serde_json::from_slice::<Value>(&json).unwrap()
        };
        assert_eq!(export(), 1);
        let archive = read();
        for (field, expected) in [
            ("Session", "codex-0001-user-thread"),
            ("Project", "my-repo"),
            ("Title", "Fix the login page"),
            ("Cwd", r"Q:\gone\my-repo"),
            ("Machine", "PC-1"),
            ("Source", "Codex"),
        ] {
            assert_eq!(archive[field], expected);
        }
        let time = |at: i64| ticks(1_790_000_000_000 + at * 1000);
        assert_eq!(
            archive["Records"],
            json!([
            {"Question": "为什么是红色？\n\n[附图 1 张]", "Process": ["Looking.", "One more note."],
             "Answer": "The border uses the error colour.", "QuestionTicks": time(2), "AnswerTicks": time(5), "Handed": false},
            {"Question": "【自动化任务】check the build\n\n[附图 1 张]", "Process": [], "Answer": "",
             "QuestionTicks": time(6), "AnswerTicks": 0, "Handed": true}])
        );

        // Unchanged: nothing written. More messages, or another place in the sidebar: written again.
        assert_eq!(export(), 0);
        say("Build is green.", "commentary");
        run(
            &history,
            "UPDATE thread_history_projection_state SET next_rollout_ordinal=9",
        );
        assert_eq!(export(), 1);
        assert_eq!(read()["Records"][1]["Answer"], "Build is green.");
        run(&state, "CREATE TABLE projects (id, name)");
        run(
            &state,
            "INSERT INTO projects VALUES ('new-id', 'Sidebar Name')",
        );
        let global = json!({
            "thread-project-assignments": {"0001-user-thread": {"projectId": "old-id"}},
            "local-projects": {"old-id": {"name": "old name"}},
            "app-server-project-id-by-legacy-project-id-by-host": {"local": {"old-id": "new-id"}}
        });
        fs::write(
            dir.path().join(".codex-global-state.json"),
            global.to_string(),
        )
        .unwrap();
        assert_eq!(export(), 1);
        assert_eq!(read()["Project"], "Sidebar Name");
        assert_eq!(export(), 0);
    }

    #[test]
    fn projects_and_databases_are_found() {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("my-repo").join("app");
        fs::create_dir_all(&app).unwrap();
        fs::create_dir(dir.path().join("my-repo").join(".git")).unwrap();
        assert_eq!(project(app.to_str().unwrap()), "my-repo");
        assert_eq!(project(r"Q:\gone\Octopus\"), "Octopus");
        assert_eq!(project(""), "Codex");
        for number in ["5", "12", "x"] {
            let name = format!("state_{number}.sqlite");
            fs::write(dir.path().join(name), "").unwrap();
        }
        fs::write(dir.path().join("state_99.sqlite-wal"), "").unwrap();
        let newest = dir.path().join("state_12.sqlite");
        assert_eq!(latest(dir.path(), "state_"), Some(newest));
        // No Codex on this computer: nothing to do.
        let sessions = dir.path().join("sessions");
        assert_eq!(export_from(&app, &sessions, "PC").unwrap(), 0);
        assert!(!sessions.exists());
    }
}
