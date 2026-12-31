use regex::Regex;
use std::sync::LazyLock;

// threadtime, epoch and Android Studio layouts share the same capture names.
// Network tags accept missing package names and spaces after the first colon.
static NETWORK: LazyLock<[(&str, Regex); 4]> = LazyLock::new(|| {
    [
    ("epoch", Regex::new(r"^\s*(?<stamp>\d{9,12}\.\d+)\s+(?:\S+\s+)??(?<pid>\d+)\s+(?<tid>\d+)\s+[VDIWEFA]\s+(?<tag>[^:]*?)\s*:(?: (?<msg>.*))?$").unwrap()),
    ("thread", Regex::new(r"^\s*(?<day>\d\d-\d\d)\s+(?<stamp>\d\d:\d\d:\d\d\.\d+)\s+(?:\S+\s+)??(?<pid>\d+)\s+(?<tid>\d+)\s+[VDIWEFA]\s+(?<tag>[^:]*?)\s*:(?: (?<msg>.*))?$").unwrap()),
    ("studio", Regex::new(r"^\s*(?<day>\d{4}-\d\d-\d\d)\s+(?<stamp>\d\d:\d\d:\d\d\.\d+)\s+(?<pid>\d+)-(?<tid>\d+)\s+(?<tag>\S+)\s+(?:\S+\s+)?[VDIWEFA]\s+(?<msg>.*)$").unwrap()),
    ("brief", Regex::new(r"^\s*[VDIWEFA]/(?<tag>[^(]*?)\(\s*(?<pid>\d+)\):\s?(?<msg>.*)$").unwrap()),
]
});
static ANY_HTTP_TAG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:-[ARMS]-)?HttpLog-(?:Request|Response)-[0-9a-fA-F]*").unwrap()
});

// The message is last so it can contain arbitrary delimiters without escaping.
pub fn network_line(line: &str) -> Option<String> {
    for (kind, pattern) in NETWORK.iter() {
        let Some(fields) = pattern.captures(line) else {
            continue;
        };
        let get = |key| fields.name(key).map_or("", |v| v.as_str());
        let stamp = format!("{} {}", get("day"), get("stamp"));
        let mut tag = get("tag").trim();
        let mut message = get("msg");
        if tag == "Http Error" {
            if let Some(rest) = message.strip_prefix("%s") {
                tag = "Http Error: %s";
                message = rest.trim_start_matches([':', ' ']);
            }
        }
        if tag.contains('\0') {
            return None;
        }
        return Some([*kind, stamp.trim(), get("pid"), get("tid"), tag, message].join("\0"));
    }
    let tag = ANY_HTTP_TAG.find(line)?;
    let rest = &line[tag.end()..];
    let msg = match rest.find(':') {
        Some(pos) if pos < 3 => rest[pos + 1..].trim_start_matches(' '),
        _ => rest.trim_start_matches([' ', '\t']),
    };
    Some(["raw", "", "", "", tag.as_str(), msg].join("\0"))
}

static FILE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*\[(?<stamp>\d{4}-\d\d-\d\d\s+\d\d:\d\d:\d\d(?:\.\d+)?)\]\s+\[(?<label>[A-Za-z_]+)\]\s*(?<body>.*)$").unwrap()
});
static BLE: LazyLock<[(&str, Regex); 3]> = LazyLock::new(|| {
    [
    ("epoch", Regex::new(r"(?i)^\s*(?<stamp>\d{9,12}\.\d+)\s+(?:\S+\s+)?(?<pid>\d+)\s+(?<tid>\d+)\s+[VDIWEAFS]\s+[^:]+:\s?(?<body>.*)$").unwrap()),
    ("studio", Regex::new(r"(?i)^\s*(?<stamp>\d{4}-\d\d-\d\d\s+\d\d:\d\d:\d\d\.\d+)\s+(?<pid>\d+)-(?<tid>\d+)\s+\S+\s+\S+\s+[VDIWEAFS]\s+(?<body>.*)$").unwrap()),
    ("thread", Regex::new(r"(?i)^\s*(?<stamp>(?:\d{4}-)?\d\d-\d\d\s+\d\d:\d\d:\d\d\.\d+)\s+(?:\S+\s+)?(?<pid>\d+)\s+(?<tid>\d+)\s+[VDIWEAFS]\s+[^:]+:\s?(?<body>.*)$").unwrap()),
]
});

pub fn ble_line(line: &str) -> Option<String> {
    if let Some(fields) = FILE.captures(line) {
        let label = fields["label"].to_ascii_uppercase();
        let value = &fields["body"];
        let body = match value.chars().next() {
            Some(first @ ('│' | '┃')) => {
                format!("{first}[{label}] {}", &value[first.len_utf8()..])
            }
            Some('┌' | '├' | '└') | None => value.to_owned(),
            _ => format!("[{label}] {value}"),
        };
        return Some(["file", &fields["stamp"], "file", "file", &body].join("\0"));
    }
    for (kind, pattern) in BLE.iter() {
        if let Some(fields) = pattern.captures(line) {
            return Some(
                [
                    *kind,
                    &fields["stamp"],
                    &fields["pid"],
                    &fields["tid"],
                    &fields["body"],
                ]
                .join("\0"),
            );
        }
    }
    Some(["raw", "", "", "", line].join("\0"))
}

static BLE_TAG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*(?:\d{9,12}\.\d+|(?:\d{4}-)?\d\d-\d\d\s+\d\d:\d\d:\d\d\.\d+)\s+(?:\S+\s+)??\d+\s+\d+\s+[VDIWEFA]\s+(?:lib-log|BLE_[A-Z_]+)\s*:").unwrap()
});

pub fn route(line: &str) -> &'static str {
    if line.contains("HttpLog-") || line.contains("Http Error") {
        "net"
    } else if BLE_TAG.is_match(line) {
        "ble"
    } else {
        "other"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epoch_and_studio_preserve_threads() {
        let raw = "  1764806401.123456 u0_a152 888 12 D Http Error: %s: timeout";
        assert_eq!(
            network_line(raw).unwrap(),
            [
                "epoch",
                "1764806401.123456",
                "888",
                "12",
                "Http Error: %s",
                "timeout"
            ]
            .join("\0")
        );
        let raw = "2026-12-04 10:00:01.001 888-12 HttpLog-Request-bb cn.example D │ 文";
        let line = network_line(raw).unwrap();
        assert_eq!(
            line,
            [
                "studio",
                "2026-12-04 10:00:01.001",
                "888",
                "12",
                "HttpLog-Request-bb",
                "│ 文"
            ]
            .join("\0")
        );
        assert_eq!(route(raw), "net");
    }

    #[test]
    fn mixed_log_and_file_labels() {
        let raw = "[2026-12-04 01:02:03.456] [send] │0xFB";
        assert_eq!(
            ble_line(raw).unwrap(),
            [
                "file",
                "2026-12-04 01:02:03.456",
                "file",
                "file",
                "│[SEND] 0xFB"
            ]
            .join("\0")
        );
        let raw = "12-04 01:02:03.456 11 12 D BLE_TAG : │data=FB";
        assert_eq!(route(raw), "ble");
        assert!(ble_line(raw).unwrap().ends_with("│data=FB"));
        assert_eq!(route("logcat: unrelated"), "other");
    }
}
