use regex::Regex;
use serde_json::json;
use std::sync::LazyLock;

static SUCCESS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"is success : (?<ok>true|false)(?: - Received in: (?<ms>\d+)ms)?").unwrap()
});
static STATUS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^Status Code: (?<code>\d+)(?: / (?<message>.*))?$").unwrap());

/// Parse one reassembled HTTP request or response. Preserve repeated headers,
/// body indentation, and the difference between a missing and an empty body.
pub fn parse_box(input: &str) -> Option<String> {
    let lines = serde_json::from_str::<Vec<String>>(input).ok()?;
    let (mut url, mut method, mut code, mut message, mut ok, mut elapsed) =
        (None, None, None, None, None, None);
    let mut headers = Vec::new();
    let mut body = None;
    let mut omitted = false;
    let mut rest = lines.as_slice();
    while let Some((line, tail)) = rest.split_first() {
        rest = tail;
        if let Some(value) = line.strip_prefix("URL: ") {
            url = Some(value.trim());
        } else if let Some(value) = line.strip_prefix("Method: @") {
            method = Some(value.trim());
        } else if let Some(fields) = SUCCESS.captures(line) {
            ok = Some(&fields["ok"] == "true");
            if let Some(ms) = fields
                .name("ms")
                .and_then(|v| v.as_str().parse::<i64>().ok())
            {
                elapsed = Some(ms);
            }
        } else if let Some(fields) = STATUS.captures(line) {
            code = Some(fields["code"].parse::<i32>().ok()?);
            message = Some(fields.name("message").map_or("", |v| v.as_str().trim()));
        } else if line == "Headers:" {
            while let Some((header, tail)) = rest.split_first() {
                let Some(header) = header
                    .strip_prefix(['┌', '├', '└', '─'])
                    .and_then(|h| h.strip_prefix(' '))
                else {
                    break;
                };
                rest = tail;
                if !header.trim().is_empty() {
                    let (name, value) = header
                        .split_once(':')
                        .filter(|(key, _)| !key.is_empty())
                        .unwrap_or((header, ""));
                    headers.push(json!({"Name": name.trim(), "Value": value.trim()}));
                }
            }
        } else if line == "Body:" {
            while rest.first().is_some_and(|v| v.trim().is_empty()) {
                rest = &rest[1..];
            }
            while rest.last().is_some_and(|v| v.trim().is_empty()) {
                rest = &rest[..rest.len() - 1];
            }
            body = Some(rest.join("\n"));
            break;
        } else if line.starts_with("Omitted request body")
            || line.starts_with("Omitted response body")
        {
            omitted = true;
        }
    }
    Some(
        json!({
            "Url": url, "Method": method, "Code": code, "StatusMessage": message,
            "Ok": ok, "Elapsed": elapsed, "Headers": headers, "Body": body, "BodyOmitted": omitted
        })
        .to_string(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    #[test]
    fn preserves_header_order_and_body_whitespace() {
        let input = json!([
            "Method: @POST",
            "URL: https://example.invalid/路径",
            "Headers:",
            "┌ A: one:1",
            "├ A: two",
            "└ ",
            "Body:",
            "",
            "  payload  ",
            "",
            "尾",
            "  "
        ]);
        let part: Value = serde_json::from_str(&parse_box(&input.to_string()).unwrap()).unwrap();
        assert_eq!(part["Method"], "POST");
        assert_eq!(part["Url"], "https://example.invalid/路径");
        assert_eq!(part["Headers"][0]["Value"], "one:1");
        assert_eq!(part["Headers"][1]["Value"], "two");
        assert_eq!(part["Body"], "  payload  \n\n尾");
        assert!(part["Code"].is_null());
    }

    #[test]
    fn response_and_omitted_body() {
        let input = json!([
            "Status Code: 503 / Unavailable",
            "is success : false - Received in: 513ms",
            "Omitted response body"
        ]);
        let part: Value = serde_json::from_str(&parse_box(&input.to_string()).unwrap()).unwrap();
        assert_eq!(part["Code"], 503);
        assert_eq!(part["Elapsed"], 513);
        assert_eq!(part["Ok"], false);
        assert_eq!(part["BodyOmitted"], true);
        assert!(part["Body"].is_null());
    }
}
