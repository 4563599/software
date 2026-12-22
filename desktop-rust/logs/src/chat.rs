use regex::Regex;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashSet;
use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::path::Path;
use std::sync::LazyLock;

#[derive(Default, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct Transcript {
    pub title: String,
    pub cwd: String,
    pub records: Vec<Round>,
}

#[derive(Default, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct Round {
    pub question: String,
    pub question_time: String,
    pub answer_time: String,
    pub process: Vec<String>,
    pub answer: String,
    pub handed: bool,
    pub widgets: Vec<Widget>,
}

#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct Widget {
    pub name: String,
    pub code: String,
}

static ONLY_WIDGETS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*(\[\[widget:\d+\]\]\s*)+$").unwrap());

impl Round {
    fn finish(&mut self) {
        // The final text and any drawings after it belong together.
        let last = self
            .process
            .iter()
            .rposition(|s| !ONLY_WIDGETS.is_match(s))
            .unwrap_or(0);
        self.answer = self.process[last..].join("\n\n");
        self.process.truncate(last);
    }
}

fn field<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or("")
}

fn message_text(
    content: &Value,
    mut round: Option<&mut Round>,
    drawings: &mut HashSet<String>,
) -> String {
    if let Some(text) = content.as_str() {
        return text.to_owned();
    }
    let mut parts = Vec::new();
    let mut pictures = 0;
    for block in content.as_array().into_iter().flatten() {
        match field(block, "type") {
            "text" => {
                let text = field(block, "text");
                if !text.trim().is_empty() {
                    parts.push(text.to_owned());
                }
            }
            "image" if round.is_none() => pictures += 1,
            "tool_use" if field(block, "name").ends_with("show_widget") => {
                let Some(record) = round.as_deref_mut() else {
                    continue;
                };
                let code = field(&block["input"], "widget_code");
                let id = field(block, "id");
                if code.trim().is_empty() || (!id.is_empty() && !drawings.insert(id.to_owned())) {
                    continue;
                }
                parts.push(format!("[[widget:{}]]", record.widgets.len()));
                record.widgets.push(Widget {
                    name: field(&block["input"], "title").to_owned(),
                    code: code.to_owned(),
                });
            }
            _ => {}
        }
    }
    if pictures > 0 {
        parts.push(format!("[附图 {pictures} 张]"));
    }
    parts.join("\n\n")
}

/// Read only the file explicitly requested by the host. Malformed or incomplete
/// JSON lines are skipped, while an I/O failure defers to the host reader.
fn parse(reader: impl BufRead) -> io::Result<Transcript> {
    let mut archive = Transcript::default();
    let mut drawings = HashSet::new();
    for line in reader.lines() {
        let line = line?;
        if !line.contains("\"message\"") && !line.contains("\"customTitle\"") {
            continue;
        }
        if line.contains("\"type\":\"user\"")
            && line.contains("\"tool_result\"")
            && !line.contains("\"turnOrigin\"")
        {
            continue;
        }
        let Ok(entry) = serde_json::from_str::<Value>(line.trim_start_matches('\u{feff}')) else {
            continue;
        };
        let kind = field(&entry, "type");
        if kind == "custom-title" {
            let title = field(&entry, "customTitle");
            if !title.is_empty() {
                archive.title = title.to_owned();
            }
            continue;
        }
        if !matches!(kind, "user" | "assistant") || entry["isSidechain"] == true {
            continue;
        }
        if archive.cwd.is_empty() {
            archive.cwd = field(&entry, "cwd").to_owned();
        }
        let content = &entry["message"]["content"];
        let timestamp = field(&entry, "timestamp");
        if kind == "user" {
            let origin = field(&entry, "turnOrigin");
            if entry["isMeta"] == true || !matches!(origin, "human" | "host_synthetic") {
                continue;
            }
            let question = message_text(content, None, &mut drawings);
            if question.trim().is_empty() {
                continue;
            }
            if let Some(record) = archive.records.last_mut() {
                record.finish();
            }
            archive.records.push(Round {
                question,
                question_time: timestamp.to_owned(),
                handed: origin == "host_synthetic",
                ..Round::default()
            });
        } else if let Some(record) = archive.records.last_mut() {
            let text = message_text(content, Some(record), &mut drawings);
            if !text.trim().is_empty() {
                record.process.push(text.trim().to_owned());
                record.answer_time = timestamp.to_owned();
            }
        }
    }
    if let Some(record) = archive.records.last_mut() {
        record.finish();
    }
    Ok(archive)
}

/// Also used by the notes backend, which archives conversations without a window.
pub fn read(path: &Path) -> io::Result<Transcript> {
    parse(BufReader::with_capacity(256 * 1024, File::open(path)?))
}

pub fn transcript(path: &str) -> Option<String> {
    serde_json::to_string(&read(Path::new(path)).ok()?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn human_and_handed_turns_keep_last_text_and_unique_drawings() {
        let input = concat!(
            "{\"type\":\"custom-title\",\"customTitle\":\"标题\"}\n",
            "{\"type\":\"user\",\"turnOrigin\":\"human\",\"cwd\":\"/demo\",\"message\":{\"content\":[{\"type\":\"image\"}]}}\n",
            "{\"type\":\"assistant\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"途中\"}]}}\n",
            "{\"type\":\"assistant\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"回答\"}]}}\n",
            "{\"type\":\"assistant\",\"message\":{\"content\":[{\"type\":\"tool_use\",\"name\":\"show_widget\",\"id\":\"w1\",\"input\":{\"widget_code\":\"<svg/>\"}}]}}\n",
            "{\"type\":\"assistant\",\"message\":{\"content\":[{\"type\":\"tool_use\",\"name\":\"show_widget\",\"id\":\"w1\",\"input\":{\"widget_code\":\"<svg/>\"}}]}}\n",
            "{\"type\":\"assistant\",\"isSidechain\":true,\"message\":{\"content\":\"skip\"}}\n",
            "{\"type\":\"user\",\"turnOrigin\":\"host_synthetic\",\"message\":{\"content\":\"第二问\"}}\n",
            "{\"type\":\"user\",\"message\":{\"content\":[{\"type\":\"tool_result\"}]}}\n",
            "{\"type\":\"assistant\""
        );
        let archive = parse(input.as_bytes()).unwrap();
        assert_eq!(archive.records.len(), 2);
        assert_eq!(archive.title, "标题");
        assert_eq!(archive.cwd, "/demo");
        assert_eq!(archive.records[0].question, "[附图 1 张]");
        assert_eq!(archive.records[0].answer, "回答\n\n[[widget:0]]");
        assert_eq!(archive.records[0].process, ["途中"]);
        assert_eq!(archive.records[0].widgets.len(), 1);
        assert_eq!(archive.records[1].question, "第二问");
        assert!(archive.records[1].handed);
    }
}
