use regex::Regex;
use serde_json::{json, Value};
use std::collections::HashMap;

pub fn devices(text: &str) -> Value {
    let mut rows = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.starts_with("List of devices") || line.starts_with('*') || line.starts_with("adb ")
        {
            continue;
        }
        let mut columns = line.split_whitespace();
        let (Some(serial), Some(state)) = (columns.next(), columns.next()) else {
            continue;
        };
        let model = columns
            .filter_map(|field| field.strip_prefix("model:"))
            .next_back()
            .unwrap_or("")
            .replace('_', " ");
        rows.push(json!({"Serial":serial,"State":state,"Model":model}));
    }
    Value::Array(rows)
}

fn full_name(package: &str, class: &str) -> String {
    if class.starts_with('.') {
        format!("{package}{class}")
    } else {
        class.to_owned()
    }
}

pub fn activity(text: &str, window_focus: bool) -> Value {
    let filter = if window_focus {
        Regex::new("(?i)mCurrentFocus|mFocusedApp").unwrap()
    } else {
        Regex::new("(?i)ResumedActivity").unwrap()
    };
    let lines: Vec<_> = text
        .lines()
        .filter(|line| filter.is_match(line))
        .map(str::trim)
        .collect();
    let record = Regex::new(r"\{\S+\s+u\d+\s+([^\s/{}]+)/([^\s{}]+)").unwrap();
    let priorities = if window_focus {
        &[".*"][..]
    } else {
        &[
            r"(?:^|[^A-Za-z])topResumedActivity\b",
            r"(?:^|[^A-Za-z])mResumedActivity\b",
            r"(?:^|[^A-Za-z])ResumedActivity\b",
        ][..]
    };
    for pattern in priorities {
        let target = Regex::new(pattern).unwrap();
        for line in lines.iter().filter(|line| target.is_match(line)) {
            if let Some(captures) = record.captures(line) {
                let (_, [package, class]) = captures.extract();
                return json!({"Lines":lines,"Activity":{
                    "Component":format!("{package}/{class}"),
                    "Package":package,
                    "ClassName":full_name(package, class)
                }});
            }
        }
    }
    json!({"Lines":lines,"Activity":null})
}

pub fn tasks(text: &str) -> Value {
    let resumed_pattern = Regex::new(
        r"(?i)(?:topResumedActivity|mResumedActivity|ResumedActivity)[=:]\s*ActivityRecord\{(\S+)",
    )
    .unwrap();
    let resumed = resumed_pattern
        .captures(text)
        .and_then(|cap| cap.get(1))
        .map(|m| m.as_str());
    let header =
        Regex::new(r"(?i)^\s*(?:\*\s+)?(?:Task|TaskRecord)\{\S+\s+#(\d+)\s*([^}]*)\}").unwrap();
    let affinity = Regex::new(r"(?:^|\s)A=(?:\d+:)?(\S+)").unwrap();
    let intent = Regex::new(r"(?:^|\s)I=([^/\s]+)").unwrap();
    let history = Regex::new(
        r"(?i)^\s*(?:\*\s+)?Hist\s+#\d+:\s+ActivityRecord\{(\S+)\s+u\d+\s+([^\s/{}]+)/([^\s{}]+)",
    )
    .unwrap();
    let mut tasks: Vec<Value> = Vec::new();
    let mut seen = HashMap::new();
    let mut current = None;
    for line in text.lines() {
        if let Some(captures) = header.captures(line) {
            let (_, [id, attributes]) = captures.extract();
            let Ok(id) = id.parse::<i32>() else {
                current = None;
                continue;
            };
            let index = *seen.entry(id).or_insert_with(|| {
                let package = affinity.captures(attributes)
                    .or_else(|| intent.captures(attributes))
                    .map(|cap| cap[1].to_owned()).unwrap_or_default();
                let kind = attributes.split_whitespace()
                    .find_map(|part| part.strip_prefix("type=")).unwrap_or("");
                tasks.push(json!({
                    "Id":id,"Type":kind,"Affinity":package,
                    "Visible":attributes.split_whitespace().any(|field| field.eq_ignore_ascii_case("visible=true")),
                    "Activities":[]
                }));
                tasks.len()-1
            });
            current = Some(index);
            continue;
        }
        let (Some(index), Some(captures)) = (current, history.captures(line)) else {
            continue;
        };
        let (_, [record, package, class]) = captures.extract();
        let class_name = full_name(package, class);
        let activities = tasks[index]["Activities"].as_array_mut().unwrap();
        // Some devices repeat the complete hierarchy in the same dump.
        if !activities.iter().any(|item| item["Record"] == record) {
            activities.push(json!({
                "Record":record, "Package":package, "ClassName":class_name,
                "ShortName":class_name.rsplit('.').next().unwrap(),
                "Resumed":resumed.is_some_and(|id| id.eq_ignore_ascii_case(record))
            }));
        }
    }
    tasks.retain(|task| !task["Activities"].as_array().unwrap().is_empty());
    Value::Array(tasks)
}

pub fn secure_windows(text: &str) -> Value {
    let header = Regex::new(r"^\s*Window #\d+ Window\{\S+ u\d+ ([^}]+)\}").unwrap();
    let mut names = Vec::new();
    let mut current = None;
    let mut secure = false;
    for line in text.lines().map(str::trim) {
        if let Some(capture) = header.captures(line) {
            current = Some(capture.get(1).unwrap().as_str().trim());
            secure = false;
        } else if let Some(flags) = line.strip_prefix("fl=") {
            secure = flags.split_whitespace().any(|flag| flag == "SECURE");
        } else if secure && line.contains("isOnScreen=true") {
            if let Some(name) = current {
                if !names.contains(&name) {
                    names.push(name);
                }
            }
        }
    }
    json!(names)
}

pub fn file_listing(text: &str, directory: &str, recursive: bool) -> Value {
    let prefix = format!("{}/", directory.trim_end_matches('/'));
    let stat = Regex::new(r"^(\d+)\s+(\d+)\s+(\S.*)$").unwrap();
    let mut entries = vec![];
    for line in text.lines().map(str::trim_end) {
        let (is_folder, size, modified, filename) = if recursive {
            let Some(cap) = stat.captures(line) else {
                continue;
            };
            let (_, [size, modified, path]) = cap.extract();
            (false, size, modified, path)
        } else {
            let mut fields = line.splitn(4, '|');
            let (Some(kind), Some(size), Some(modified), Some(name)) =
                (fields.next(), fields.next(), fields.next(), fields.next())
            else {
                continue;
            };
            let Some(name) = name.strip_prefix("./") else {
                continue;
            };
            (kind == "directory", size, modified, name)
        };
        let (Ok(size), Ok(modified)) = (size.parse::<i64>(), modified.parse::<i64>()) else {
            continue;
        };
        if size < 0 || !(0..=253402300799).contains(&modified) || filename.is_empty() {
            continue;
        }
        let name = if recursive {
            filename.strip_prefix(&prefix).unwrap_or(filename)
        } else {
            filename
        };
        let path = if recursive {
            filename.to_owned()
        } else {
            format!("{prefix}{name}")
        };
        let mut row = json!({"Name":name,"Path":path,"Size":size,"Modified":modified});
        if recursive {
            row["Leaf"] = json!(name.rsplit('/').next().unwrap());
        } else {
            row["IsDirectory"] = json!(is_folder);
        }
        entries.push(row);
    }
    Value::Array(entries)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn phone_states_and_short_names() {
        let devices = devices("* daemon started\nList of devices attached\nABC device model:Mi_10\nxyz unauthorized\n");
        assert_eq!(devices[0]["Model"], "Mi 10");
        assert_eq!(devices[1]["State"], "unauthorized");
        let state = activity("mResumedActivity: ActivityRecord{a u0 old/.B}\ntopResumedActivity=ActivityRecord{b u10 cn.test/.Main}",false);
        assert_eq!(state["Activity"]["ClassName"], "cn.test.Main");
        assert!(activity("mCurrentFocus=null", true)["Activity"].is_null());
    }
    #[test]
    fn old_and_repeated_tasks() {
        let dump="* TaskRecord{aa #78 A=100:com.example U=0}\n* Hist #1: ActivityRecord{ab u0 com.example/.One t78}\nmResumedActivity: ActivityRecord{ab u0 com.example/.One t78}\n";
        let list = tasks(&format!("{dump}{dump}* Task{{zz #99 type=home}}"));
        assert_eq!(list.as_array().unwrap().len(), 1);
        assert_eq!(list[0]["Activities"].as_array().unwrap().len(), 1);
        assert_eq!(list[0]["Activities"][0]["Resumed"], true);
        assert_eq!(list[0]["Affinity"], "com.example");
    }
    #[test]
    fn hidden_secure_window_does_not_block() {
        let dump = "Window #1 Window{a u0 InputMethod}\nfl=SECURE\nisOnScreen=true\nWindow #2 Window{b u0 hidden}\nfl=SECURE\nisOnScreen=false";
        assert_eq!(secure_windows(dump), json!(["InputMethod"]));
    }
}
