//! Structured observability for the macOS laboratory: JSON-lines event
//! logs and conservative redaction of credentials, session tokens and
//! other sensitive values.

use std::path::Path;

const SENSITIVE_KEYS: &[&str] = &[
    "authorization",
    "refresh_token",
    "access_token",
    "set-cookie",
    "osu-token",
    "cho-token",
    "credential",
    "password",
    "passwd",
    "secret",
    "cookie",
    "token",
    "pwd",
    "session",
];

const LINE_VALUE_KEYS: &[&str] = &[
    "authorization",
    "set-cookie",
    "osu-token",
    "cho-token",
    "cookie",
];

/// Redact sensitive key/value material from a log line. Used for all
/// human-facing log output and whenever external logs are copied into an
/// experiment directory. The function is intentionally conservative: it
/// never attempts to preserve raw secrets.
pub fn redact_line(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    while i < bytes.len() {
        let rest = &input[i..];
        let lower = rest.to_ascii_lowercase();
        let mut matched: Option<&str> = None;
        for key in SENSITIVE_KEYS {
            if lower.starts_with(key) {
                let prev = if i == 0 {
                    None
                } else {
                    input[..i].chars().next_back()
                };
                let prev_boundary = match prev {
                    Some(c) => !(c.is_ascii_alphanumeric() || c == '_' || c == '-'),
                    None => true,
                };
                if prev_boundary {
                    matched = Some(key);
                    break;
                }
            }
        }
        let Some(key) = matched else {
            let ch = rest.chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
            continue;
        };
        let after_key = i + key.len();
        let mut j = after_key;
        // Optional closing quote of a JSON key or whitespace before the
        // separator (`"password": "..."`, `Password = ...`).
        let tail = &input[j..];
        let tail_trim_start = tail.trim_start_matches([' ', '\t']);
        let mut consumed_ws = 0usize;
        if tail_trim_start.starts_with(['"', '\'']) {
            let quote = tail_trim_start.chars().next().unwrap();
            if tail_trim_start[quote.len_utf8()..]
                .trim_start()
                .starts_with([':', '='])
            {
                let quote_pos = tail.len() - tail_trim_start.len();
                j += quote_pos + quote.len_utf8();
            }
        }
        let rest2 = &input[j..];
        let ws = rest2.len() - rest2.trim_start_matches([' ', '\t']).len();
        j += ws;
        consumed_ws += ws;
        let _ = consumed_ws;
        let sep = input[j..].chars().next();
        if !matches!(sep, Some('=') | Some(':')) {
            // Not a key/value construct; copy one character.
            let ch = rest.chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }
        j += 1;
        let rest3 = &input[j..];
        let ws2 = rest3.len() - rest3.trim_start_matches([' ', '\t']).len();
        j += ws2;
        // Keep key + separator + whitespace, then redact the value.
        out.push_str(&input[i..j]);
        let value_rest = &input[j..];
        let first = value_rest.chars().next();
        if matches!(first, Some('"') | Some('\'')) {
            let quote = first.unwrap();
            let start = j + quote.len_utf8();
            let mut k = start;
            let mut escaped = false;
            for ch in input[start..].chars() {
                if escaped {
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == quote {
                    break;
                }
                k += ch.len_utf8();
            }
            out.push_str(&input[j..start]);
            out.push_str("<redacted>");
            if k < input.len() {
                out.push_str(&input[k..k + quote.len_utf8()]);
                i = k + quote.len_utf8();
            } else {
                i = k;
            }
        } else if LINE_VALUE_KEYS.contains(&key) {
            let end = input[j..]
                .find(['\n', '\r'])
                .map(|n| j + n)
                .unwrap_or(input.len());
            let trimmed = input[j..end].trim_end().len();
            out.push_str("<redacted>");
            out.push_str(&input[j + trimmed..end]);
            i = end;
        } else {
            let end = input[j..]
                .find(|c: char| {
                    c.is_whitespace() || matches!(c, '&' | ',' | ';' | ')' | '"' | '\'')
                })
                .map(|n| j + n)
                .unwrap_or(input.len());
            out.push_str("<redacted>");
            i = end;
        }
    }
    out
}

/// A structured event line for `events.jsonl`.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct Event {
    pub ts: String,
    pub event: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl Event {
    pub fn new(event: impl Into<String>, detail: Option<String>) -> Self {
        Self {
            ts: utc_now_iso(),
            event: event.into(),
            detail: detail.map(|d| redact_line(&d)),
        }
    }
}

/// Append a structured event. The detail is redacted before writing.
pub fn append_event(path: &Path, event: &Event) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    let safe = Event {
        ts: event.ts.clone(),
        event: event.event.clone(),
        detail: event.detail.as_deref().map(redact_line),
    };
    let line = serde_json::to_string(&safe).unwrap_or_else(|_| "{}".to_owned());
    writeln!(file, "{line}")?;
    file.flush()
}

/// Current UTC timestamp without external dependencies
/// (`YYYY-MM-DDTHH:MM:SSZ`).
pub fn utc_now_iso() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (y, m, d, hh, mm, ss) = unix_to_civil(secs);
    format!("{y:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}Z")
}

fn unix_to_civil(secs: u64) -> (i64, u64, u64, u64, u64, u64) {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let (hh, mm, ss) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    (year, m, d, hh, mm, ss)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_headers_and_query_parameters() {
        let line =
            "POST /?password=secret123&user=bob osu-token: abcdef Authorization: Bearer xyz\n";
        let red = redact_line(line);
        assert!(!red.contains("secret123"), "{red}");
        assert!(!red.contains("abcdef"), "{red}");
        assert!(!red.contains("xyz"), "{red}");
        assert!(red.contains("user=bob"), "{red}");
    }

    #[test]
    fn redacts_json_and_config_style_values() {
        let line = r#"{"password":"hunter2","access_token":"tok123","username":"alice"}"#;
        let red = redact_line(line);
        assert!(!red.contains("hunter2"), "{red}");
        assert!(!red.contains("tok123"), "{red}");
        assert!(red.contains("alice"), "{red}");
        assert!(red.contains("\"password\":\"<redacted>\""), "{red}");
        let cfg = "Password = 5f4dcc3b5aa765d61d8327deb882cf99\nUsername = alice\n";
        let red2 = redact_line(cfg);
        assert!(!red2.contains("5f4dcc3b5aa765d61d8327deb882cf99"), "{red2}");
        assert!(red2.contains("Username = alice"), "{red2}");
        assert!(red2.contains("Password = <redacted>"), "{red2}");
    }

    #[test]
    fn redacts_authorization_line_regardless_of_prefix() {
        let red = redact_line("08:00:01 header Authorization: Bearer xyz.abc\nnext line ok");
        assert!(!red.contains("xyz.abc"), "{red}");
        assert!(red.contains("next line ok"), "{red}");
    }

    #[test]
    fn leaves_benign_text_intact() {
        assert_eq!(redact_line("hello user=bob"), "hello user=bob");
        assert_eq!(redact_line("a tokenizer"), "a tokenizer");
        assert_eq!(redact_line("osu! (loading)"), "osu! (loading)");
    }

    #[test]
    fn event_log_redacts_detail() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("events.jsonl");
        append_event(
            &path,
            &Event {
                ts: "2026-01-01T00:00:00Z".into(),
                event: "test".into(),
                detail: Some("password=topsecret".into()),
            },
        )
        .unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("topsecret"));
        let parsed: Event = serde_json::from_str(text.trim()).unwrap();
        assert_eq!(parsed.event, "test");
    }

    #[test]
    fn utc_timestamp_shape() {
        let ts = utc_now_iso();
        assert_eq!(ts.len(), 20);
        assert!(ts.ends_with('Z'));
        assert_eq!(unix_to_civil(0), (1970, 1, 1, 0, 0, 0));
    }
}
