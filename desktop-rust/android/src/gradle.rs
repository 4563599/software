use regex::Regex;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Deserialize)]
pub struct Snapshot {
    processes: Vec<Process>,
    logs: Vec<DaemonLog>,
    excluded: HashSet<u32>,
}

#[derive(Deserialize)]
struct Process {
    pid: u32,
    parent: Option<u32>,
    name: String,
    command: String,
    created: Option<i64>,
}

#[derive(Deserialize)]
struct DaemonLog {
    pid: u32,
    version: String,
    home: String,
    created: Option<i64>,
}

fn classify_java(command: &str) -> Option<&'static str> {
    let lower = command.to_ascii_lowercase();
    for (kind, needles) in [
        (
            "Kotlin",
            ["kotlincompiledaemon", "org.jetbrains.kotlin.daemon"],
        ),
        ("Daemon", ["gradledaemon", "org.gradle.launcher.daemon"]),
        ("Wrapper", ["gradlewrappermain", "org.gradle.wrapper"]),
        (
            "Worker",
            ["gradleworkermain", "org.gradle.process.internal.worker"],
        ),
        ("Gradle", ["org.gradle.", "gradle-launcher"]),
    ] {
        if needles.iter().any(|s| lower.contains(s)) {
            return Some(kind);
        }
    }
    None
}

impl DaemonLog {
    fn matches(&self, process: &Process) -> bool {
        if self.pid != process.pid {
            return false;
        }
        // Timestamps are .NET ticks. A stale log may refer to a recycled process id.
        match (self.created, process.created) {
            (Some(log), Some(start)) => {
                (-50_000_000..=3_000_000_000).contains(&log.saturating_sub(start))
            }
            _ => true,
        }
    }
}

pub fn select(snapshot: Snapshot) -> Value {
    let versions = [
        r"(?i)GradleDaemon\s+(\d+(?:\.\d+)+)",
        r"(?i)gradle-launcher-(\d+(?:\.\d+)+)",
        r"(?i)kotlin-(?:compiler|daemon)[\w-]*?-(\d+(?:\.\d+)+)",
        r"(?i)gradle-(\d+(?:\.\d+)+)-(?:bin|all)",
    ]
    .map(|pattern| Regex::new(pattern).unwrap());
    let mut matched = HashMap::new();
    let mut result = vec![];
    for process in &snapshot.processes {
        if snapshot.excluded.contains(&process.pid) {
            continue;
        }
        let mut home = "";
        let mut log_version = "";
        let kind = match process.name.to_ascii_lowercase().as_str() {
            "gradle.exe" | "gradlew.exe" => "Gradle",
            "java.exe" | "javaw.exe" if process.command.trim().is_empty() => {
                let Some(log) = snapshot.logs.iter().find(|entry| entry.matches(process)) else {
                    continue;
                };
                home = &log.home;
                log_version = &log.version;
                "Daemon"
            }
            "java.exe" | "javaw.exe" => {
                let Some(kind) = classify_java(&process.command) else {
                    continue;
                };
                kind
            }
            _ => continue,
        };
        let version = versions
            .iter()
            .find_map(|pattern| pattern.captures(&process.command))
            .map(|captures| captures.get(1).unwrap().as_str())
            .unwrap_or(log_version);
        matched.insert(process.pid, process.created);
        result.push(json!({"ProcessId":process.pid,"Kind":kind,"Version":version,"Name":process.name,"GradleHome":home}));
    }
    // Preserve the enumeration order of each generation. Always omit shared tools.
    loop {
        let count = matched.len();
        for process in &snapshot.processes {
            let Some(parent) = process.parent else {
                continue;
            };
            let Some(&parent_time) = matched.get(&parent) else {
                continue;
            };
            if matched.contains_key(&process.pid)
                || snapshot.excluded.contains(&process.pid)
                || matches!(
                    process.name.to_ascii_lowercase().as_str(),
                    "adb.exe" | "conhost.exe" | "studio64.exe" | "studio.exe"
                )
            {
                continue;
            }
            if let (Some(child), Some(parent)) = (process.created, parent_time) {
                if child < parent {
                    continue;
                }
            }
            matched.insert(process.pid, process.created);
            result.push(json!({"ProcessId":process.pid,"Kind":"Child","Version":"","Name":process.name,"GradleHome":""}));
        }
        if count == matched.len() {
            break;
        }
    }
    Value::Array(result)
}

fn folders(directory: &Path) -> Vec<PathBuf> {
    let mut folders: Vec<_> = std::fs::read_dir(directory)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|file| file.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|file| file.path())
        .collect();
    folders.sort();
    folders
}

pub fn launcher(home: &str, version: &str) -> String {
    if home.is_empty()
        || !Regex::new(r"^[0-9]+(?:\.[0-9]+)+$")
            .unwrap()
            .is_match(version)
    {
        return String::new();
    }
    let dists = Path::new(home).join("wrapper").join("dists");
    let folder = format!("gradle-{version}");
    let prefix = format!("{folder}-");
    for distribution in folders(&dists) {
        if !distribution
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with(&prefix)
        {
            continue;
        }
        for id in folders(&distribution) {
            let script = id.join(&folder).join("bin").join("gradle.bat");
            if script.is_file() {
                return script.to_string_lossy().into_owned();
            }
        }
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn guard_against_recycled_pids_shared_services_and_unrelated_java() {
        let data = json!({
            "processes":[
                {"pid":1,"name":"java.exe","command":"","created":100000000},
                {"pid":2,"parent":1,"name":"java.exe","command":"","created":100000010},
                {"pid":3,"parent":1,"name":"adb.exe","command":"","created":100000011},
                {"pid":4,"parent":1,"name":"aapt2.exe","command":"","created":1},
                {"pid":5,"name":"java.exe","command":"java -jar test.jar"},
                {"pid":6,"name":"javaw.exe","command":"gradle-launcher-8.7.jar GradleDaemon 8.7"},
                {"pid":7,"name":"java.exe","command":"","created":10_000_000_000_i64},
                {"pid":8,"name":"gradlew.exe","command":""}
            ],
            "logs":[
                {"pid":1,"home":"test","version":"8.7","created":140000000},
                {"pid":7,"home":"test","version":"8.7","created":1}
            ],"excluded":[8]
        });
        let result = select(serde_json::from_value(data).unwrap());
        let ids: Vec<_> = result
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["ProcessId"].as_u64().unwrap())
            .collect();
        assert_eq!(ids, [1, 6, 2]);
        assert_eq!(result[1]["Version"], "8.7");
        assert_eq!(result[2]["Kind"], "Child");
    }
}
