use regex::Regex;
use serde_json::json;
use std::sync::LazyLock;

static REDACTED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)redact|脱敏|已隐藏|\*\*|••").unwrap());
static SEPARATORS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)0x|[\s:,_-]").unwrap());

/// Inspect only plaintext already present in the capture. The UI still supplies
/// the protocol-specific descriptions, including partial and invalid frames.
pub fn inspect_frame(text: &str) -> Option<String> {
    let redacted = REDACTED.is_match(text);
    let normalized = SEPARATORS.replace_all(if redacted { "" } else { text }, "");
    let n = normalized.bytes().take_while(u8::is_ascii_hexdigit).count();
    let too_long = n > 2048;
    let mut bytes = Vec::new();
    if !too_long {
        for i in 0..(n / 2) {
            bytes.push(u8::from_str_radix(&normalized[i * 2..i * 2 + 2], 16).ok()?);
        }
    }
    let mut crc = 0u16;
    for &byte in &bytes[..bytes.len().saturating_sub(2)] {
        crc ^= byte as u16;
        for _ in 0..8 {
            crc = if crc & 1 == 0 {
                crc >> 1
            } else {
                (crc >> 1) ^ 0xa001
            };
        }
    }
    Some(
        json!({
            "Redacted": redacted, "TooLong": too_long, "Bytes": bytes, "Crc": crc,
            "Complete": !redacted && !too_long && n == normalized.len() && n % 2 == 0,
        })
        .to_string(),
    )
}

static MARKER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
    r"(?i)(?:^|\b(?:event|operation)=)(?<event>command_start|send_frame|receive_frame|",
    r"command_success|command_failed|command_failure|command_retry|command_timeout|",
    r"response_timeout|connect_failed|connect_timeout|connect_gatt_failed|connect_setup_failed|",
    r"gatt_disconnected_unexpectedly|frame_parse_error|frame_parse_failed|parse_error|",
    r"parse_failed|(?:[a-z0-9_]+_)?report_parse_failed|fault_codes_parse_failed)(?:[.\s]|$)"
)).unwrap()
});

/// The string before the NUL includes the logger's label. The string after it
/// is the message with that label removed.
pub fn event(input: &str) -> Option<String> {
    let (body, message) = input.split_once('\0')?;
    let text = message.to_ascii_lowercase();
    let marker = MARKER
        .captures(&text)
        .and_then(|m| m.name("event"))
        .map_or("", |v| v.as_str());
    let contains = |phrases: &[&str]| phrases.iter().any(|s| text.contains(s));
    let kind = if marker == "connect_timeout" || text.contains("the ble connection timed out.") {
        "connection_timeout"
    } else if matches!(
        marker,
        "connect_failed"
            | "connect_gatt_failed"
            | "connect_setup_failed"
            | "gatt_disconnected_unexpectedly"
    ) || contains(&[
        "disconnecting gatt after connection failure.",
        "the ble connection failed.",
        "the ble connection setup failed.",
        "android could not start the gatt connection.",
        "the device disconnected unexpectedly.",
    ]) {
        "connection_failed"
    } else if !marker.is_empty() {
        marker
    } else if contains(&[
        "the bluetooth command failed.",
        "the bluetooth command was rejected",
    ]) {
        "command_failed"
    } else if contains(&[
        "the bluetooth command failed and will be retried",
        "the command will be retried. retry=",
    ]) {
        "command_retry"
    } else if contains(&[
        "the received ble frame could not be parsed",
        "the received ble frame has an invalid length",
        "the received ble packet has an invalid multipart index",
    ]) {
        "frame_parse_error"
    } else if text.contains("the multipart ble response timed out") {
        "multipart_timeout"
    } else if text.contains("an unsolicited device event could not be decrypted") {
        "device_event_decrypt_failed"
    } else if ["[connect]", "[disconnect]"].iter().any(|prefix| {
        body.get(..prefix.len())
            .is_some_and(|v| v.eq_ignore_ascii_case(prefix))
    }) && contains(&[
        "the gatt link is ready",
        "gatt_connection_ready",
        "connection state changed: connected -> authenticated",
        "gatt_disconnected",
        "connection state changed: connected -> disconnected",
        "connection state changed: authenticated -> disconnected",
    ]) {
        "session_boundary"
    } else {
        ""
    };
    Some(kind.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn frame(input: &str) -> Value {
        serde_json::from_str(&inspect_frame(input).unwrap()).unwrap()
    }

    #[test]
    fn normalizes_and_checks_frame() {
        // CRC-16/ARC check vector "123456789" with the checksum in little endian.
        let data = frame("0x31 32:33,34_35-36373839 3D BB");
        assert_eq!(data["Crc"], 0xbb3d);
        assert_eq!(data["Complete"], true);
        assert_eq!(frame("FB06FFz")["Bytes"], json!([251, 6, 255]));
        assert_eq!(frame("FB06F")["Complete"], false);
        assert_eq!(frame("FB06[已隐藏]")["Redacted"], true);
        assert_eq!(frame(&"FB".repeat(1025))["TooLong"], true);
    }

    #[test]
    fn event_precedence_and_labels() {
        assert_eq!(
            event("\0operation=CONNECT_SETUP_FAILED.").unwrap(),
            "connection_failed"
        );
        assert_eq!(
            event("\0event=command_failed The BLE connection timed out.").unwrap(),
            "connection_timeout"
        );
        assert_eq!(
            event("[CONNECT]\0The GATT link is ready").unwrap(),
            "session_boundary"
        );
        assert_eq!(event("\0event=command_failed_later").unwrap(), "");
        assert_eq!(event("\0send_frame data=0xFB").unwrap(), "send_frame");
    }
}
