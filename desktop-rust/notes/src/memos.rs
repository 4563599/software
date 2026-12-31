//! Memos that Claude or Codex wrote for the notes (skills\mem): each a Markdown file in the folder memo of the AI
//! records. The notes page takes one over as an encrypted memo and then has the file deleted here, so that no plain copy
//! stays. A file can also ask for a memo that is to be brought up to date: the page's answer lies in the folder read inside,
//! under the same name, until the new text comes back in a file of that name, or for ten minutes.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use axum::http::Method;
use axum::response::Response;
use chrono::Local;
use serde_json::{json, Value};

use crate::bank::{written, Written};
use crate::{error, reply};

pub const ROUTE: &str = "/api/memos";
// A file changed this short a time ago may still be on its way to the disk.
const SETTLED: i64 = 1500;
// How long an answer can be read.
const KEPT: Duration = Duration::from_secs(600);

/// The folder with the files, if this backend reads the AI records at all.
pub struct Memos(Option<PathBuf>);

impl Memos {
    pub fn new(records: Option<PathBuf>) -> Self {
        let folder = records.map(|root| root.join("memo"));
        if let Some(folder) = &folder {
            forget(&folder.join("read"), Duration::ZERO);
        }
        Self(folder)
    }

    /// `GET` gives the files; `POST` with the name and time of one says that it was taken over, or brings the `reply` to it.
    pub fn request(&self, method: &Method, input: &Value) -> io::Result<Response> {
        match *method {
            Method::GET => Ok(reply(200, &json!({"memos": self.waiting()}))),
            Method::POST => {
                let (Some(name), Some(at)) = (input["name"].as_str(), input["at"].as_i64()) else {
                    return Ok(error(400, "Invalid memo"));
                };
                let deleted = self.taken(name, at, input["reply"].as_str())?;
                Ok(reply(200, &json!({"deleted": deleted})))
            }
            _ => Ok(error(405, "Method not allowed")),
        }
    }

    fn waiting(&self) -> Vec<Written> {
        let now = Local::now().timestamp_millis();
        let mut files = self.0.as_deref().map(written).unwrap_or_default();
        files.retain(|file| !(now - SETTLED..=now).contains(&file.at));
        files
    }

    /// Only a file that is in the folder and still as it was read: one written again since is another memo.
    fn taken(&self, name: &str, at: i64, answer: Option<&str>) -> io::Result<bool> {
        let Some(folder) = &self.0 else {
            return Ok(false);
        };
        let same = |file: &Written| file.name == name && file.at == at && file.text.is_some();
        if !written(folder).iter().any(same) {
            return Ok(false);
        }
        let answers = folder.join("read");
        if let Some(text) = answer {
            // Whole under its name at once. With a mark, as Windows PowerShell takes UTF-8 for GBK otherwise.
            let part = answers.join(format!("{name}.part"));
            fs::create_dir_all(&answers)?;
            fs::write(&part, format!("\u{feff}{text}"))?;
            fs::rename(part, answers.join(name))?;
            thread::spawn(move || {
                thread::sleep(KEPT + Duration::from_secs(1));
                forget(&answers, KEPT);
            });
        } else if fs::remove_file(answers.join(name)).is_ok() {
            forget(&answers, KEPT);
        }
        fs::remove_file(folder.join(name))?;
        Ok(true)
    }
}

/// Deletes the answers that are this old, and their folder with the last one.
fn forget(answers: &Path, age: Duration) {
    for file in fs::read_dir(answers).into_iter().flatten().flatten() {
        let written = file.metadata().and_then(|meta| meta.modified());
        if written.is_ok_and(|time| time.elapsed().unwrap_or_default() >= age) {
            let _ = fs::remove_file(file.path());
        }
    }
    let _ = fs::remove_dir(answers);
}

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::time::{Duration, SystemTime};

    use super::*;

    #[test]
    fn a_memo_goes_once_it_was_taken_over_and_not_before() {
        let root = tempfile::tempdir().unwrap();
        let memos = Memos::new(Some(root.path().to_owned()));
        assert_eq!(memos.waiting(), []);
        let folder = root.path().join("memo");
        fs::create_dir_all(&folder).unwrap();
        let write = |name: &str, bytes: &[u8], age: u64| {
            fs::write(folder.join(name), bytes).unwrap();
            let time = SystemTime::now() - Duration::from_secs(age);
            let file = File::options().write(true).open(folder.join(name));
            file.unwrap().set_modified(time).unwrap();
        };
        write("a.md", "文件夹：工作\n标题：甲\n\n正文".as_bytes(), 60);
        write("b.md", b"\xff\xfe%TSD", 60);
        write("c.md", "还在写".as_bytes(), 0);
        write("d.txt", b"not a memo", 60);
        let waiting = memos.waiting();
        let names: Vec<_> = waiting.iter().map(|file| file.name.as_str()).collect();
        assert_eq!(names, ["a.md", "b.md"]);
        assert_eq!(
            waiting[0].text.as_deref(),
            Some("文件夹：工作\n标题：甲\n\n正文")
        );

        // Nothing outside the folder, nothing unreadable, and nothing that changed since goes.
        fs::write(root.path().join("bank.md"), "题库").unwrap();
        let (at, unread) = (waiting[0].at, waiting[1].at);
        assert!(!memos.taken("../bank.md", at, None).unwrap());
        assert!(!memos.taken("b.md", unread, None).unwrap());
        assert!(!memos.taken("a.md", at - 1, None).unwrap());
        write("a.md", "改过了".as_bytes(), 30);
        assert!(!memos.taken("a.md", at, None).unwrap());
        assert!(folder.join("a.md").is_file());
        let at = memos.waiting()[0].at;
        assert!(memos.taken("a.md", at, None).unwrap());
        assert!(!folder.join("a.md").exists());
        assert!(!memos.taken("a.md", at, None).unwrap());
        assert!(root.path().join("bank.md").is_file());

        // A backend with a data folder of its own leaves the AI records alone.
        let none = Memos::new(None);
        assert_eq!(none.waiting(), []);
        assert!(!none.taken("b.md", unread, None).unwrap());
    }

    #[test]
    fn an_answer_can_be_read_until_the_update_came_or_its_time_is_over() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("memo");
        let answers = folder.join("read");
        fs::create_dir_all(&folder).unwrap();
        let aged = |path: PathBuf, age: u64| {
            let time = SystemTime::now() - Duration::from_secs(age);
            let file = File::options().write(true).open(path);
            file.unwrap().set_modified(time).unwrap();
        };
        let ask = |name: &str| {
            fs::write(folder.join(name), "取出：甲").unwrap();
            aged(folder.join(name), 60);
        };
        let memos = Memos::new(Some(root.path().to_owned()));
        ask("a.md");
        let at = memos.waiting()[0].at;

        // Only an answer to a file that is there, under the same name; the request goes.
        assert!(!memos.taken("../a.md", at, Some("乙")).unwrap());
        assert!(!memos.taken("b.md", at, Some("乙")).unwrap());
        assert!(!answers.exists());
        assert!(memos.taken("a.md", at, Some("标题：甲\n\n正文")).unwrap());
        assert!(!folder.join("a.md").exists());
        let text = fs::read_to_string(answers.join("a.md")).unwrap();
        assert_eq!(text, "\u{feff}标题：甲\n\n正文");
        assert_eq!(memos.waiting(), []);

        // The update has the same name: with it the answer goes, another one stays.
        ask("c.md");
        let at = memos.waiting()[0].at;
        assert!(memos.taken("c.md", at, Some("丙")).unwrap());
        ask("a.md");
        let at = memos.waiting()[0].at;
        assert!(memos.taken("a.md", at, None).unwrap());
        assert!(!answers.join("a.md").exists() && answers.join("c.md").is_file());

        // An old answer goes by itself, and after a new start none is left.
        forget(&answers, KEPT);
        assert!(answers.join("c.md").is_file());
        aged(answers.join("c.md"), 601);
        forget(&answers, KEPT);
        assert!(!answers.exists());
        ask("d.md");
        let at = memos.waiting()[0].at;
        assert!(memos.taken("d.md", at, Some("丁")).unwrap());
        Memos::new(Some(root.path().to_owned()));
        assert!(!answers.exists() && folder.is_dir());
    }
}
