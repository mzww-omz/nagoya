//! Structured event logging for the stable opener.
//!
//! Every significant action is appended to a JSON-lines log so launch
//! diagnostics are machine-readable and reproducible. **Safety rule:
//! event fields never contain file contents, configuration values or
//! environment variables** — paths, sizes, counts and exit codes only —
//! because osu! configuration files store credential material
//! (password MD5s) and must never end up in logs.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::Path;

use serde::Serialize;

/// A single structured event.
#[derive(Debug, Clone, Serialize)]
pub struct Event {
    /// ISO-8601 UTC timestamp (second precision).
    pub ts: String,
    /// Event kind, e.g. `launch_started`.
    pub event: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attempt: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl Event {
    pub fn new(event: &'static str) -> Self {
        Self {
            ts: utc_now_iso(),
            event,
            attempt: None,
            pid: None,
            path: None,
            detail: None,
        }
    }

    pub fn attempt(mut self, attempt: u32) -> Self {
        self.attempt = Some(attempt);
        self
    }

    pub fn pid(mut self, pid: u32) -> Self {
        self.pid = Some(pid);
        self
    }

    pub fn path(mut self, path: &Path) -> Self {
        self.path = Some(path.display().to_string());
        self
    }

    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }
}

/// Append-only JSON-lines event log with a human-readable mirror on
/// stderr.
pub struct EventLog {
    file: File,
    mirror: bool,
}

impl EventLog {
    /// Create the log at `path` (parent directories are created).
    pub fn create(path: &Path, mirror: bool) -> std::io::Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let file = OpenOptions::new().create(true).append(true).open(path)?;
        Ok(Self { file, mirror })
    }

    /// A log that only mirrors to stderr (used for dry runs).
    pub fn stderr_only() -> Self {
        // A sink file that discards everything; dry runs must not
        // create log files on disk.
        let file = OpenOptions::new()
            .write(true)
            .open("/dev/null")
            .expect("/dev/null is writable on unix");
        Self { file, mirror: true }
    }

    pub fn record(&mut self, event: &Event) {
        let line = serde_json::to_string(event).unwrap_or_else(|_| "{}".to_owned());
        let _ = writeln!(self.file, "{line}");
        let _ = self.file.flush();
        if self.mirror {
            eprintln!("[{}] {}{}", event.ts, event.event, format_suffix(event));
        }
    }
}

fn format_suffix(event: &Event) -> String {
    let mut parts = Vec::new();
    if let Some(a) = event.attempt {
        parts.push(format!("attempt={a}"));
    }
    if let Some(p) = event.pid {
        parts.push(format!("pid={p}"));
    }
    if let Some(d) = &event.detail {
        parts.push(d.clone());
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!(" ({})", parts.join(" "))
    }
}

/// Current UTC time as `YYYY-MM-DDTHH:MM:SSZ` (no external deps).
pub fn utc_now_iso() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (year, month, day, hour, min, sec) = unix_to_civil(secs);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{min:02}:{sec:02}Z")
}

/// Days-from-epoch to civil date (Howard Hinnant's algorithm).
fn unix_to_civil(secs: u64) -> (u64, u64, u64, u64, u64, u64) {
    let days = secs / 86_400;
    let rem = secs % 86_400;
    let (hour, min, sec) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    let z = days as i64 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    (year as u64, m, d, hour, min, sec)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_epoch_is_1970() {
        assert_eq!(unix_to_civil(0), (1970, 1, 1, 0, 0, 0));
    }

    #[test]
    fn civil_known_timestamp() {
        // 2024-01-01T01:02:03Z = 1704070923
        assert_eq!(unix_to_civil(1_704_070_923), (2024, 1, 1, 1, 2, 3));
    }

    #[test]
    fn event_serializes_optional_fields() {
        let e = Event::new("launch_started").attempt(2).pid(42).detail("ok");
        let json = serde_json::to_value(&e).unwrap();
        assert_eq!(json["event"], "launch_started");
        assert_eq!(json["attempt"], 2);
        assert_eq!(json["pid"], 42);
        assert!(json.get("path").is_none());
    }

    #[test]
    fn event_log_writes_json_lines() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("events.jsonl");
        let mut log = EventLog::create(&path, false).unwrap();
        log.record(&Event::new("preflight_ok"));
        log.record(
            &Event::new("launch_crashed")
                .attempt(1)
                .detail("exit=80131506"),
        );
        let content = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = content.lines().collect();
        assert_eq!(lines.len(), 2);
        let first: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
        assert_eq!(first["event"], "preflight_ok");
        let second: serde_json::Value = serde_json::from_str(lines[1]).unwrap();
        assert_eq!(second["detail"], "exit=80131506");
    }
}
