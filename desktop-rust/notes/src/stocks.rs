//! Local CLS reports. Only the selected date is sent to the focus service.
use calamine::{open_workbook, Data, Reader, Xlsx};
use chrono::{Duration, Local, NaiveDate};
use regex::Regex;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;

#[derive(serde::Serialize)]
struct Stock {
    name: String,
    code: String,
    boards: String,
    gain: String,
    time: String,
    reasons: Vec<String>,
}

#[derive(serde::Serialize)]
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

fn reports(root: &Path, today: NaiveDate, read: impl Fn(&Path) -> Option<Vec<Section>>) -> Value {
    let mut week = vec![];
    for day in days(today) {
        for edition in ["收盘", "午间"] {
            let path = root
                .join(&day)
                .join(edition)
                .join(format!("涨停分析_{edition}.xlsx"));
            if let Some(sections) = read(&path) {
                let time = path.metadata().and_then(|m| m.modified()).ok().map(|v| {
                    chrono::DateTime::<Local>::from(v)
                        .format("%H:%M")
                        .to_string()
                });
                week.push(json!({"date":day,"edition":edition,"time":time,"sections":sections}));
                break;
            }
        }
    }
    json!({"days":week,"available":root.is_dir()})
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
#[derive(Deserialize, serde::Serialize)]
struct Match {
    code: String,
    #[serde(rename = "body_center_ma5_avg_pct_10d")]
    distance: Option<f64>,
}

fn parse_matches(body: &[u8], day: &str) -> Option<Value> {
    let focus: Focus = serde_json::from_slice(body).ok()?;
    if !focus.success || focus.date.replace('-', "") != day {
        return None;
    }
    Some(json!({"date":day,"updated":focus.updated_at,"matches":focus.groups.yi_yin_yi_yang_10d}))
}

async fn matches(day: &str) -> Option<Value> {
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

pub async fn page(query: Option<&str>) -> super::ApiResult {
    let today = Local::now().date_naive();
    if let Some(query) = query {
        let Some(day) = query
            .strip_prefix("date=")
            .filter(|d| days(today).any(|day| day == *d))
        else {
            return Ok(super::error(400, "日期不在最近一周内"));
        };
        return Ok(match matches(day).await {
            Some(data) => super::reply(200, &data),
            None => super::error(503, "同日选股数据暂不可用"),
        });
    }
    let root =
        super::env_path("TNOTES_STOCK_DIR").unwrap_or_else(|| r"C:\stock\python\涨停分析".into());
    let data = tokio::task::spawn_blocking(move || reports(&root, today, read_book)).await?;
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
        let days = data["days"].as_array().unwrap();
        assert_eq!(days.len(), 7);
        assert_eq!(days[0]["edition"], "收盘");
        assert_eq!(days[1]["edition"], "午间");
        assert_eq!(days[6]["date"], "20261219");
    }

    #[test]
    fn historical_missing_distance_is_not_zero_or_another_day() {
        let input=br#"{"success":true,"date":"2026-12-24","groups":{"yi_yin_yi_yang_10d":[{"code":"000001"}]}}"#;
        assert!(parse_matches(input, "20261225").is_none());
        let data = parse_matches(input, "20261224").unwrap();
        assert!(data["matches"][0]["body_center_ma5_avg_pct_10d"].is_null());
    }
}
