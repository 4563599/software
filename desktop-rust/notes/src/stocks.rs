//! CLS reports. Only dates are sent to the focus service; the notes server sees ciphertext.
use calamine::{open_workbook, Data, Reader, Xlsx};
use chrono::{Duration, FixedOffset, NaiveDate, Utc};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::{blobs, files, relay::Relay, store::Store, sync::Credentials};
use axum::http::Method;

// One rolling snapshot per vault. The blob store scopes ids to the authenticated owner.
pub const BLOB: &str = "22d5f872-9c0a-48d8-99cf-a6ecf0a4ba56";

#[derive(Deserialize, Serialize, PartialEq)]
struct Stock {
    name: String,
    code: String,
    boards: String,
    gain: String,
    time: String,
    reasons: Vec<String>,
}

#[derive(Deserialize, Serialize, PartialEq)]
struct Section {
    title: String,
    attribution: String,
    rows: Vec<Stock>,
}

fn extract<'a>(rows: impl Iterator<Item = &'a [Data]>) -> Vec<Section> {
    let clock = Regex::new(r"(?:[01]?[0-9]|2[0-3])[:：][0-5][0-9]").unwrap();
    let mut sections = vec![];
    let mut group = Section {
        title: "涨停分析".into(),
        attribution: String::new(),
        rows: vec![],
    };
    let mut position = HashMap::new();
    for row in rows {
        let cell = |i: usize| {
            row.get(i)
                .map(|v| v.to_string().trim().to_owned())
                .unwrap_or_default()
        };
        let (name, raw) = (cell(0), cell(1));
        if name.is_empty() {
            continue;
        }
        // Merged title and attribution rows precede each copy of the Excel header.
        if raw.is_empty() {
            if name.starts_with("归因") {
                group.attribution = name;
            } else if name.chars().count() < 25 {
                if !group.rows.is_empty() {
                    sections.push(group);
                }
                group = Section {
                    title: name,
                    attribution: String::new(),
                    rows: vec![],
                };
                position.clear();
            }
            continue;
        }
        if raw.len() > 6 || !raw.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let code = format!("{raw:0>6}");
        let index = *position.entry(code.clone()).or_insert_with(|| {
            group.rows.push(Stock {
                name,
                code,
                boards: cell(2),
                gain: cell(3),
                time: String::new(),
                reasons: vec![],
            });
            group.rows.len() - 1
        });
        let stock = &mut group.rows[index];
        if stock.boards.is_empty() {
            stock.boards = cell(2);
        }
        if stock.gain.is_empty() {
            stock.gain = cell(3);
        }
        let reason = cell(5);
        // OCR sometimes inserts the sealing time in the middle of the reason.
        if stock.time.is_empty() {
            if let Some(t) = clock.find(&cell(4)).or_else(|| clock.find(&reason)) {
                stock.time = t.as_str().replace('：', ":");
            }
        }
        let reason = clock
            .replace_all(&reason, "")
            .split_whitespace()
            .collect::<String>();
        if !reason.is_empty() && !stock.reasons.contains(&reason) {
            stock.reasons.push(reason);
        }
    }
    if !group.rows.is_empty() {
        sections.push(group);
    }
    sections
}

fn read_book(path: &Path) -> Option<Vec<Section>> {
    if path.metadata().ok()?.len() > 8 * 1024 * 1024 {
        return None;
    }
    let mut book: Xlsx<_> = open_workbook(path).ok()?;
    let sheet = book.worksheet_range("合并股票表").ok()?;
    let stocks = extract(sheet.rows());
    (!stocks.is_empty()).then_some(stocks)
}

fn days(today: NaiveDate) -> impl Iterator<Item = String> {
    (0..7).map(move |n| (today - Duration::days(n)).format("%Y%m%d").to_string())
}

#[derive(Deserialize, Serialize, PartialEq)]
struct Report {
    date: String,
    edition: String,
    time: Option<String>,
    modified: u64,
    sections: Vec<Section>,
    focus: Option<Selection>,
}

fn china() -> FixedOffset {
    FixedOffset::east_opt(8 * 3600).unwrap()
}

fn root() -> PathBuf {
    super::env_path("TNOTES_STOCK_DIR").unwrap_or_else(|| r"C:\stock\python\涨停分析".into())
}

fn book(root: &Path, day: &str, edition: &str) -> PathBuf {
    root.join(day)
        .join(edition)
        .join(format!("涨停分析_{edition}.xlsx"))
}

fn reports(
    root: &Path,
    today: NaiveDate,
    read: impl Fn(&Path) -> Option<Vec<Section>>,
) -> Vec<Report> {
    let mut week = vec![];
    for day in days(today) {
        for edition in ["收盘", "午间"] {
            let path = book(root, &day, edition);
            if let Some(sections) = read(&path) {
                let stamp = path
                    .metadata()
                    .and_then(|m| m.modified())
                    .ok()
                    .map(chrono::DateTime::<Utc>::from);
                week.push(Report {
                    date: day,
                    edition: edition.into(),
                    sections,
                    focus: None,
                    modified: stamp.map_or(0, |t| t.timestamp_millis().max(0) as u64),
                    time: stamp.map(|t| t.with_timezone(&china()).format("%H:%M").to_string()),
                });
                break;
            }
        }
    }
    week
}

#[derive(Deserialize)]
struct Focus {
    success: bool,
    date: String,
    updated_at: Option<String>,
    groups: Groups,
}
#[derive(Deserialize)]
struct Groups {
    yi_yin_yi_yang_10d: Vec<Match>,
}
#[derive(Deserialize, Serialize, PartialEq)]
struct Match {
    code: String,
    #[serde(rename = "body_center_ma5_avg_pct_10d")]
    distance: Option<f64>,
}

#[derive(Deserialize, Serialize, PartialEq)]
struct Selection {
    date: String,
    updated: Option<String>,
    matches: Vec<Match>,
}

fn parse_matches(body: &[u8], day: &str) -> Option<Selection> {
    let focus: Focus = serde_json::from_slice(body).ok()?;
    if !focus.success || focus.date.replace('-', "") != day {
        return None;
    }
    Some(Selection {
        date: day.into(),
        updated: focus.updated_at,
        matches: focus.groups.yi_yin_yi_yang_10d,
    })
}

async fn matches(day: &str) -> Option<Selection> {
    let url = format!("http://175.24.178.113:9000/api/pz1/focus?page=3&date={day}");
    let mut response = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .ok()?
        .get(url)
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?;
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if bytes.len() + chunk.len() > 32 * 1024 * 1024 {
            return None;
        }
        bytes.extend_from_slice(&chunk);
    }
    tokio::task::spawn_blocking({
        let day = day.to_owned();
        move || parse_matches(&bytes, &day)
    })
    .await
    .ok()?
}

fn merge(today: NaiveDate, remote: Vec<Report>, local: Vec<Report>) -> Vec<Report> {
    let mut by_day: HashMap<_, Report> = HashMap::new();
    for report in remote.into_iter().chain(local) {
        let rank = |r: &Report| (r.edition == "收盘", r.modified);
        if by_day
            .get(&report.date)
            .is_none_or(|old| rank(&report) > rank(old))
        {
            by_day.insert(report.date.clone(), report);
        }
    }
    days(today)
        .filter_map(|date| by_day.remove(&date))
        .collect()
}

fn attach(report: &mut Report, mut selection: Selection) {
    let codes: HashSet<_> = report
        .sections
        .iter()
        .flat_map(|s| s.rows.iter().map(|r| r.code.as_str()))
        .collect();
    selection
        .matches
        .retain(|m| codes.contains(m.code.as_str()));
    report.focus = Some(selection);
}

fn binding(login: &Credentials) -> String {
    format!("tnotes-stocker-v1:{}", login.vault)
}

fn decode(login: &Credentials, data: &Value) -> Option<Vec<Report>> {
    use std::io::Read;
    let gzip = blobs::open_envelope(&login.key, &binding(login), &data["envelope"])?;
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(&gzip[..])
        .take(4_194_305)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > 4_194_304 {
        return None;
    }
    serde_json::from_slice(&bytes).ok()
}

fn encode(login: &Credentials, week: &[Report], base: u64) -> Result<Value, &'static str> {
    let plain = serde_json::to_vec(week).map_err(|_| "报表编码失败")?;
    let gzip = files::gzip(&plain, flate2::Compression::default()).map_err(|_| "报表压缩失败")?;
    if plain.len() > 4_194_304 || gzip.len() > blobs::SLICE {
        return Err("本周报表过大，保留上次同步版本");
    }
    let envelope =
        blobs::envelope(&login.key, &binding(login), &gzip).map_err(|_| "报表加密失败")?;
    Ok(json!({"id":BLOB,"base":base,"envelope":envelope}))
}

pub fn cloud_path() -> String {
    format!("/v1/blobs?id={BLOB}")
}

#[derive(Clone, Copy, Default, Serialize)]
pub struct Upload {
    problem: Option<&'static str>,
    revision: Option<u64>,
    pending_days: usize,
}

async fn save_week(
    relay: &Relay,
    login: &Credentials,
    token: &str,
    week: &[Report],
    base: u64,
) -> Result<u64, &'static str> {
    // On conflict the next pass reads and merges again. Never overwrite a newer revision blindly.
    let body = encode(login, week, base)?;
    let (status, response) = relay
        .call(Method::PUT, "/v1/blobs", Some(&body), Some(token))
        .await
        .map_err(|_| "上传暂时失败，稍后重试")?;
    match status {
        200 if response["id"] == BLOB => response["rev"]
            .as_u64()
            .filter(|&r| r > base)
            .ok_or("未收到同步确认"),
        409 => Err("其他电脑已更新，稍后重新合并"),
        413 => Err("同步空间不足，保留上次同步版本"),
        _ => Err("同步服务器暂不可用，稍后重试"),
    }
}

async fn publish(
    relay: &Relay,
    login: Credentials,
    today: NaiveDate,
    local: Vec<Report>,
) -> Result<Upload, &'static str> {
    let unavailable = "同步服务器暂不可用，稍后重试";
    let auth = json!({"name":login.name, "auth":login.auth});
    let (status, data) = relay
        .call(Method::POST, "/v1/login", Some(&auth), None)
        .await
        .map_err(|_| unavailable)?;
    if status != 200 {
        return Err("同步登录失败，请检查随手记登录状态");
    }
    let token = data["token"].as_str().ok_or(unavailable)?;
    let (status, remote) = relay
        .call(Method::GET, &cloud_path(), None, Some(token))
        .await
        .map_err(|_| unavailable)?;
    let (mut base, old) = match status {
        404 => (0, vec![]),
        200 if remote["id"] == BLOB => (
            remote["rev"]
                .as_u64()
                .filter(|&n| n > 0)
                .ok_or(unavailable)?,
            decode(&login, &remote).ok_or("云端报表校验失败，未覆盖")?,
        ),
        _ => return Err(unavailable),
    };
    let before = serde_json::to_vec(&old).map_err(|_| unavailable)?;
    let mut week = merge(today, old, local);
    // Make the report available even if the separate focus service is slow or down.
    if serde_json::to_vec(&week).map_err(|_| unavailable)? != before {
        base = save_week(relay, &login, token, &week, base).await?;
    }
    let mut changed = false;
    let latest = today.format("%Y%m%d").to_string();
    for report in &mut week {
        if report.focus.is_none() || report.date == latest {
            if let Some(selection) = matches(&report.date).await {
                let prior = report.focus.take();
                attach(report, selection);
                changed |= report.focus != prior;
            }
        }
    }
    if changed {
        base = save_week(relay, &login, token, &week, base).await?;
    }
    Ok(Upload {
        revision: Some(base),
        problem: None,
        pending_days: week.iter().filter(|r| r.focus.is_none()).count(),
    })
}

// Only a machine with source files publishes. No dependency on the AI archive drive or an open window.
pub fn start(store: Arc<Mutex<Store>>, relay: Arc<Relay>) -> tokio::sync::watch::Receiver<Upload> {
    let (status, reader) = tokio::sync::watch::channel(Upload::default());
    tokio::spawn(async move {
        use tokio::time::{sleep, Instant};
        let mut last = None;
        let mut next = Instant::now();
        let root = root();
        loop {
            sleep(std::time::Duration::from_secs(if last.is_none() {
                5
            } else {
                30
            }))
            .await;
            let today = Utc::now().with_timezone(&china()).date_naive();
            let mut stamps = vec![];
            for day in days(today) {
                for edition in ["收盘", "午间"] {
                    let path = book(&root, &day, edition);
                    if let Ok(meta) = path.metadata() {
                        stamps.push((path, files::stamp(&meta)));
                    }
                }
            }
            let empty = stamps.is_empty();
            let signature = (today, stamps);
            let changed = last.as_ref() != Some(&signature);
            last = Some(signature);
            if empty {
                status.send_replace(Upload::default());
                continue;
            }
            if !changed && Instant::now() < next {
                continue;
            }
            let dir = root.clone();
            let store = store.clone();
            let read = tokio::task::spawn_blocking(move || {
                let login = store
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .credentials()?;
                Ok((login, reports(&dir, today, read_book)))
            })
            .await;
            let result = match read {
                Ok(Ok((login, week))) if !week.is_empty() => {
                    publish(&relay, login, today, week).await
                }
                Ok(Err(problem)) => Err(problem),
                _ => Err("本机报表暂不可读"),
            };
            let seconds = match result {
                Ok(info) if info.pending_days == 0 => 3600,
                Ok(_) => 600,
                Err(_) => 60,
            };
            status.send_replace(result.unwrap_or_else(|problem| Upload {
                problem: Some(problem),
                ..Upload::default()
            }));
            next = Instant::now() + std::time::Duration::from_secs(seconds);
        }
    });
    reader
}

pub async fn page(query: Option<&str>, upload: Upload) -> super::ApiResult {
    let today = Utc::now().with_timezone(&china()).date_naive();
    if let Some(query) = query {
        let Some(day) = query
            .strip_prefix("date=")
            .filter(|d| days(today).any(|day| day == *d))
        else {
            return Ok(super::error(400, "日期不在最近一周内"));
        };
        return Ok(match matches(day).await {
            Some(data) => super::reply(200, &json!(data)),
            None => super::error(503, "同日选股数据暂不可用"),
        });
    }
    let root = root();
    let data = tokio::task::spawn_blocking(move || {
        json!({
            "days":reports(&root, today, read_book), "available":root.is_dir(),
            "dates":days(today).collect::<Vec<_>>(), "upload":upload
        })
    })
    .await?;
    Ok(super::reply(200, &data))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(code: &str, reason: &str) -> Vec<Data> {
        ["广东鸿图", code, "4连板", "10.01%", "", reason]
            .map(|s| Data::String(s.to_owned()))
            .to_vec()
    }

    #[test]
    fn merged_stock_keeps_code_time_and_all_reasons() {
        let rows = [
            row("代码", "上涨逻辑"),
            row("002101", "机器 09:25 人"),
            row("2101", "机器人"),
            row("002101", "电机"),
        ];
        let sections = extract(rows.iter().map(Vec::as_slice));
        let stocks = &sections[0].rows;
        assert_eq!(stocks.len(), 1);
        assert_eq!(stocks[0].code, "002101");
        assert_eq!(stocks[0].time, "09:25");
        assert_eq!(stocks[0].reasons, ["机器人", "电机"]);
    }

    #[test]
    fn preserves_sheet_titles_and_each_sections_reason() {
        let rows = [
            vec![Data::String("市场焦点股".into())],
            row("002101", "机器人"),
            vec![Data::String("汽车".into())],
            vec![Data::String("归因：行业政策".into())],
            row("002101", "汽车零部件"),
        ];
        let groups = extract(rows.iter().map(Vec::as_slice));
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].title, "市场焦点股");
        assert_eq!(groups[1].attribution, "归因：行业政策");
        assert_eq!(groups[1].rows[0].reasons, ["汽车零部件"]);
    }

    #[test]
    fn close_wins_once_and_broken_close_falls_back() {
        let data = reports(
            Path::new("."),
            NaiveDate::from_ymd_opt(2026, 12, 25).unwrap(),
            |path| {
                if path.ends_with("20261224/收盘/涨停分析_收盘.xlsx") {
                    return None;
                }
                Some(extract([row("2101", "机器人").as_slice()].into_iter()))
            },
        );
        assert_eq!(data.len(), 7);
        assert_eq!(data[0].edition, "收盘");
        assert_eq!(data[1].edition, "午间");
        assert_eq!(data[6].date, "20261219");
    }

    #[test]
    fn historical_missing_distance_is_not_zero_or_another_day() {
        let input=br#"{"success":true,"date":"2026-12-24","groups":{"yi_yin_yi_yang_10d":[{"code":"000001"}]}}"#;
        assert!(parse_matches(input, "20261225").is_none());
        let data = parse_matches(input, "20261224").unwrap();
        assert!(data.matches[0].distance.is_none());
    }

    fn report(date: &str, edition: &str, modified: u64) -> Report {
        Report {
            date: date.into(),
            edition: edition.into(),
            modified,
            time: None,
            focus: None,
            sections: extract([row("2101", "机器人").as_slice()].into_iter()),
        }
    }

    #[test]
    fn merge_keeps_cloud_only_days_and_never_replaces_close_with_noon() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 25).unwrap();
        let remote = vec![
            report("20261218", "收盘", 9),
            report("20261219", "收盘", 1),
            report("20261223", "收盘", 3),
            report("20261224", "收盘", 1),
            report("20261225", "午间", 1),
        ];
        let local = vec![
            report("20261223", "收盘", 2),
            report("20261224", "午间", 9),
            report("20261225", "收盘", 2),
        ];
        let week = merge(today, remote, local);
        assert_eq!(week.len(), 4);
        assert!(week.iter().all(|r| r.edition == "收盘"));
        assert_eq!(week[0].date, "20261225");
        assert_eq!(week[2].modified, 3);
        assert_eq!(week[3].date, "20261219");
        let week = merge(today, week, vec![report("20261225", "收盘", 4)]);
        assert_eq!(week[0].modified, 4);
    }

    #[test]
    fn snapshot_is_vault_bound_and_only_keeps_reported_picks() {
        let mut day = report("20261225", "收盘", 2);
        let focus = br#"{"success":true,"date":"20261225","groups":{"yi_yin_yi_yang_10d":[{"code":"002101","body_center_ma5_avg_pct_10d":2.5},{"code":"000001"}]}}"#;
        attach(&mut day, parse_matches(focus, "20261225").unwrap());
        let mut login = Credentials {
            key: crate::sync::tests::key(),
            auth: String::new(),
            name: String::new(),
            vault: "first".into(),
        };
        let week = vec![day];
        let data = encode(&login, &week, 5).unwrap();
        assert_eq!(data["base"], 5);
        assert!(!data.to_string().contains("机器人"));
        let copy = decode(&login, &data).unwrap();
        assert!(week == copy);
        let selected = &copy[0].focus.as_ref().unwrap().matches;
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].distance, Some(2.5));
        login.vault = "other".into();
        assert!(decode(&login, &data).is_none());
    }
}
