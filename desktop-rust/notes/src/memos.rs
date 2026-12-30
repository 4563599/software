//! Memos that Claude or Codex wrote for the notes (skills\mem): each a Markdown file in the folder memo of the AI
//! records. The notes page takes one over as an encrypted memo and then has the file deleted here, so that no plain copy
//! stays.

use std::fs;
use std::io;
use std::path::PathBuf;

use axum::http::Method;
use axum::response::Response;
use chrono::Local;
use serde_json::{json, Value};

use crate::bank::{written, Written};
use crate::{error, reply};

pub const ROUTE: &str = "/api/memos";
// A file changed this short a time ago may still be on its way to the disk.
const SETTLED: i64 = 1500;

/// The folder with the files, if this backend reads the AI records at all.
pub struct Memos(Option<PathBuf>);

impl Memos {
    pub fn new(records: Option<PathBuf>) -> Self {
        Self(records.map(|root| root.join("memo")))
    }

    /// `GET` gives the files; `POST` with the name and time of one says that it was taken over.
    pub fn request(&self, method: &Method, input: &Value) -> io::Result<Response> {
        match *method {
            Method::GET => Ok(reply(200, &json!({"memos": self.waiting()}))),
            Method::POST => {
                let (Some(name), Some(at)) = (input["name"].as_str(), input["at"].as_i64()) else {
                    return Ok(error(400, "Invalid memo"));
                };
                Ok(reply(200, &json!({"deleted": self.taken(name, at)?})))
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
    fn taken(&self, name: &str, at: i64) -> io::Result<bool> {
        let Some(folder) = &self.0 else {
            return Ok(false);
        };
        let same = |file: &Written| file.name == name && file.at == at && file.text.is_some();
        if !written(folder).iter().any(same) {
            return Ok(false);
        }
        fs::remove_file(folder.join(name))?;
        Ok(true)
    }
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
        assert!(!memos.taken("../bank.md", at).unwrap());
        assert!(!memos.taken("b.md", unread).unwrap());
        assert!(!memos.taken("a.md", at - 1).unwrap());
        write("a.md", "改过了".as_bytes(), 30);
        assert!(!memos.taken("a.md", at).unwrap());
        assert!(folder.join("a.md").is_file());
        let at = memos.waiting()[0].at;
        assert!(memos.taken("a.md", at).unwrap());
        assert!(!folder.join("a.md").exists());
        assert!(!memos.taken("a.md", at).unwrap());
        assert!(root.path().join("bank.md").is_file());

        // A backend with a data folder of its own leaves the AI records alone.
        let none = Memos::new(None);
        assert_eq!(none.waiting(), []);
        assert!(!none.taken("b.md", unread).unwrap());
    }
}
