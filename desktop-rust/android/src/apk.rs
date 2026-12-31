use regex::Regex;
use serde_json::{json, Value};

pub fn badging(text: &str) -> Value {
    let mut info = json!({"Package":"","VersionCode":"","VersionName":"","Label":"","MinSdk":"","Debuggable":false,"TestOnly":false});
    let sdk = Regex::new(r"^sdkVersion:'(\d+)'").unwrap();
    let test_only = Regex::new(r"^testOnly='?-?1'?|testOnly='-1'").unwrap();
    for line in text.lines().map(str::trim_end) {
        if line.starts_with("package: name='") {
            for (field, key) in [
                ("name='", "Package"),
                ("versionCode='", "VersionCode"),
                ("versionName='", "VersionName"),
            ] {
                if let Some((value, _)) = line
                    .split_once(field)
                    .and_then(|(_, rest)| rest.split_once('\''))
                {
                    info[key] = json!(value);
                }
            }
        } else if let Some(label) = line
            .strip_prefix("application-label:'")
            .and_then(|s| s.strip_suffix('\''))
        {
            if info["Label"] == "" {
                info["Label"] = json!(label);
            }
        } else if let Some(captures) = sdk.captures(line) {
            info["MinSdk"] = json!(captures[1]);
        } else if line.starts_with("application-debuggable") {
            info["Debuggable"] = json!(true);
        } else if test_only.is_match(line) {
            info["TestOnly"] = json!(true);
        }
    }
    info
}

pub fn test_only(text: &str) -> bool {
    Regex::new(r"(?i)android:testOnly\(0x[0-9a-f]+\)=\(type 0x12\)0xffffffff")
        .unwrap()
        .is_match(text)
}

pub fn installed(text: &str) -> Value {
    let Some(code) = Regex::new(r"versionCode=(\d+)").unwrap().captures(text) else {
        return Value::Null;
    };
    let name = Regex::new(r"versionName=(\S+)")
        .unwrap()
        .captures(text)
        .map(|c| c[1].to_owned())
        .unwrap_or_default();
    json!({"VersionCode":code[1],"VersionName":name})
}

pub fn arguments(flags: &str, apk: &str) -> Value {
    let mut args = vec!["install".to_owned()];
    for option in ['r', 't', 'd'] {
        if flags.contains(option) && !(option == 'r' && flags.contains('c')) {
            args.push(format!("-{option}"));
        }
    }
    args.push(apk.to_owned());
    json!(args)
}

pub fn warnings(flags: &str, apk: &Value, phone: &Value) -> Value {
    let mut missing = Vec::new();
    if apk["TestOnly"] == true && !flags.contains('t') {
        missing.push("t");
    }
    if !flags.contains('c') && !phone.is_null() {
        if !flags.contains('r') {
            missing.push("r");
        }
        let version = |data: &Value| data["VersionCode"].as_str()?.trim().parse::<i64>().ok();
        if let (Some(new), Some(existing)) = (version(apk), version(phone)) {
            if new < existing && !flags.contains('d') {
                missing.push("d");
            }
        }
    }
    json!(missing)
}

pub fn outcome(text: &str, exit_code: i32, uninstall: bool) -> Value {
    let skip = Regex::new(r"(?i)^Performing (Streamed|Push) Install").unwrap();
    let lines: Vec<_> = text
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with('*') && (uninstall || !skip.is_match(s)))
        .collect();
    let failed = Regex::new(r"(?i)failure|failed|error|exception").unwrap();
    let failure = lines.iter().find(|line| failed.is_match(line));
    let success = exit_code == 0
        && (uninstall || failure.is_none())
        && lines.iter().any(|s| s.eq_ignore_ascii_case("Success"));
    if success {
        return if uninstall {
            json!({"Result":"Removed","Code":"","Message":"Success"})
        } else {
            json!({"Success":true,"Code":"","Message":"Success"})
        };
    }
    let fallback = format!("exit code {exit_code}");
    let message = failure
        .or_else(|| lines.last())
        .copied()
        .unwrap_or(&fallback);
    if uninstall
        && Regex::new("(?i)not installed|unknown package")
            .unwrap()
            .is_match(message)
    {
        return json!({"Result":"NotInstalled","Code":"","Message":message});
    }
    let code_pattern = if uninstall {
        r"(?i)\[(DELETE_[A-Z_]+)"
    } else {
        r"(?i)\b(INSTALL_[A-Z_]+)\b"
    };
    let code = if let Some(capture) = Regex::new(code_pattern).unwrap().captures(message) {
        capture.get(1).unwrap().as_str()
    } else if Regex::new("(?i)device '.*' not found|device offline|no devices|unauthorized")
        .unwrap()
        .is_match(message)
    {
        "DEVICE"
    } else if !uninstall
        && Regex::new("(?i)no such file|cannot stat|failed to stat|does not exist")
            .unwrap()
            .is_match(message)
    {
        "NO_FILE"
    } else {
        "UNKNOWN"
    };
    if uninstall {
        json!({"Result":"Failed","Code":code,"Message":message})
    } else {
        json!({"Success":false,"Code":code,"Message":message})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parse_versions_and_flags() {
        let apk = badging("package: name='com.test' versionCode='10' versionName='1.0'\nsdkVersion:'22'\napplication-label:'项目'\napplication-debuggable\ntestOnly='-1'");
        let phone = installed("versionCode=12\nversionCode=3");
        assert_eq!(apk["Label"], "项目");
        assert_eq!(warnings("", &apk, &phone), json!(["t", "r", "d"]));
        assert_eq!(warnings("c", &apk, &phone), json!(["t"]));
        assert_eq!(
            arguments("rct", "中文 folder/app.apk"),
            json!(["install", "-t", "中文 folder/app.apk"])
        );
    }
    #[test]
    fn distinguish_success_missing_and_failure() {
        assert_eq!(
            outcome("Success\nFailure [INSTALL_FAILED_TEST_ONLY]", 1, false)["Code"],
            "INSTALL_FAILED_TEST_ONLY"
        );
        assert_eq!(
            outcome("Failure [not installed for 0]", 1, true)["Result"],
            "NotInstalled"
        );
        assert_eq!(
            outcome("adb: device 'a' not found", 1, true)["Code"],
            "DEVICE"
        );
        assert_eq!(
            outcome("Performing Streamed Install\nSuccess", 0, false)["Success"],
            true
        );
    }
}
