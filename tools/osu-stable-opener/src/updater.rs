//! Updater log monitoring.
//!
//! osu!stable's self-updater writes ISO-timestamped lines to
//! `Logs/update.log` (during an update) and `Logs/update_success.log`
//! (after success), e.g.:
//!
//! ```text
//! 2026-12-19T13:59:48: Beginning update thread
//! 2026-12-19T13:59:48: Stream: Stable40
//! 2026-12-19T13:59:49: No changes to apply!
//! ```
//!
//! Lessons from the client lab (2026-12-19): a stale osu! process
//! keeps DLLs mapped, so the updater fails with sharing violations
//! and the next launch re-updates forever. This module classifies
//! log lines and detects re-update loops (many update threads begun
//! in a short window).

/// A parsed updater log line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateLogLine {
    /// Timestamp as written in the log (`YYYY-MM-DDTHH:MM:SS`).
    pub timestamp: String,
    pub message: String,
}

/// Classification of an updater log line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateEvent {
    UpdateThreadBegun,
    StreamDeclared,
    CheckingForUpdates,
    NoChanges,
    CleanupOk,
    ConfigSaved,
    UpdateApplied,
    Failure,
    Other,
}

/// Parse one log line into (timestamp, message). Lines that do not
/// match the `timestamp: message` shape return `None`.
pub fn parse_line(line: &str) -> Option<UpdateLogLine> {
    let line = line.trim_end_matches(['\r', '\n']);
    let (timestamp, message) = line.split_once(": ")?;
    // Timestamp shape: YYYY-MM-DDTHH:MM:SS (19 chars).
    if timestamp.len() != 19 || timestamp.as_bytes()[10] != b'T' {
        return None;
    }
    Some(UpdateLogLine {
        timestamp: timestamp.to_owned(),
        message: message.to_owned(),
    })
}

/// Classify a message into an updater event.
pub fn classify(message: &str) -> UpdateEvent {
    let m = message.to_ascii_lowercase();
    if m.contains("beginning update thread") {
        UpdateEvent::UpdateThreadBegun
    } else if m.starts_with("stream:") {
        UpdateEvent::StreamDeclared
    } else if m.contains("requesting update information") || m.contains("checking") {
        UpdateEvent::CheckingForUpdates
    } else if m.contains("no changes to apply") {
        UpdateEvent::NoChanges
    } else if m.contains("cleanup successful") {
        UpdateEvent::CleanupOk
    } else if m.contains("saving out global config") || m.contains("saving out config") {
        UpdateEvent::ConfigSaved
    } else if m.contains("update complete")
        || m.contains("successfully updated")
        || m.contains("applying update")
    {
        UpdateEvent::UpdateApplied
    } else if m.contains("error")
        || m.contains("fail")
        || m.contains("sharing violation")
        || m.contains("exception")
    {
        UpdateEvent::Failure
    } else {
        UpdateEvent::Other
    }
}

/// Read new lines from an updater log since a byte offset.
/// Returns (lines, new offset). Missing files yield no lines.
pub fn read_new_lines(path: &std::path::Path, offset: u64) -> (Vec<UpdateLogLine>, u64) {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut file) = std::fs::File::open(path) else {
        return (Vec::new(), offset);
    };
    let Ok(meta) = file.metadata() else {
        return (Vec::new(), offset);
    };
    let size = meta.len();
    // Log rotation/truncation: start over.
    let start = if size < offset { 0 } else { offset };
    if file.seek(SeekFrom::Start(start)).is_err() {
        return (Vec::new(), offset);
    }
    let mut buf = String::new();
    if file.read_to_string(&mut buf).is_err() {
        return (Vec::new(), offset);
    }
    let lines = buf.lines().filter_map(parse_line).collect();
    (lines, size)
}

/// Detect a re-update loop: `threshold` or more update threads begun
/// within `window_secs` seconds. Timestamps are the log's own
/// (`YYYY-MM-DDTHH:MM:SS`, treated as a monotone sequence).
pub fn detect_update_loop(lines: &[UpdateLogLine], threshold: usize, window_secs: u64) -> bool {
    let begun: Vec<&UpdateLogLine> = lines
        .iter()
        .filter(|l| classify(&l.message) == UpdateEvent::UpdateThreadBegun)
        .collect();
    if begun.len() < threshold {
        return false;
    }
    // Sliding window over the parsed timestamps (lexicographic order
    // matches chronological order for this fixed-width format).
    for (i, first) in begun.iter().enumerate() {
        let count = begun[i..]
            .iter()
            .take_while(|l| timestamp_diff_secs(&first.timestamp, &l.timestamp) <= window_secs)
            .count();
        if count >= threshold {
            return true;
        }
    }
    false
}

/// Whole seconds between two `YYYY-MM-DDTHH:MM:SS` timestamps.
/// Returns 0 for unparseable inputs (conservative: treats them as
/// simultaneous, which can only make loop detection more sensitive).
fn timestamp_diff_secs(a: &str, b: &str) -> u64 {
    match (parse_timestamp(a), parse_timestamp(b)) {
        (Some(a), Some(b)) => b.saturating_sub(a),
        _ => 0,
    }
}

fn parse_timestamp(ts: &str) -> Option<u64> {
    // YYYY-MM-DDTHH:MM:SS → days since epoch * 86400 + time.
    let bytes = ts.as_bytes();
    if bytes.len() != 19 {
        return None;
    }
    let num = |from: usize, to: usize| ts.get(from..to)?.parse::<u64>().ok();
    let (year, month, day) = (num(0, 4)?, num(5, 7)?, num(8, 10)?);
    let (hour, min, sec) = (num(11, 13)?, num(14, 16)?, num(17, 19)?);
    if month == 0 || month > 12 || day == 0 || day > 31 || hour > 23 || min > 59 || sec > 59 {
        return None;
    }
    // Days from civil (Howard Hinnant), relative to 1970-01-01.
    let y = year as i64 - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let mp = if month > 2 { month - 3 } else { month + 9 } as i64;
    let doy = (153 * mp as u64 + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = (era * 146_097 + doe as i64) - 719_468;
    Some((days.max(0) as u64) * 86_400 + hour * 3600 + min * 60 + sec)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_real_format_lines() {
        let line = parse_line("2026-12-19T13:59:48: Beginning update thread\r").unwrap();
        assert_eq!(line.timestamp, "2026-12-19T13:59:48");
        assert_eq!(line.message, "Beginning update thread");
        assert!(parse_line("not a log line").is_none());
        assert!(parse_line("2026-12-19 13:59:48: bad separator").is_none());
    }

    #[test]
    fn classifies_known_markers() {
        assert_eq!(
            classify("Beginning update thread"),
            UpdateEvent::UpdateThreadBegun
        );
        assert_eq!(classify("Stream: Stable40"), UpdateEvent::StreamDeclared);
        assert_eq!(
            classify("Requesting update information..."),
            UpdateEvent::CheckingForUpdates
        );
        assert_eq!(classify("No changes to apply!"), UpdateEvent::NoChanges);
        assert_eq!(classify("Cleanup successful!"), UpdateEvent::CleanupOk);
        assert_eq!(
            classify("Saving out global config"),
            UpdateEvent::ConfigSaved
        );
        assert_eq!(
            classify("Error: sharing violation on osu!.dll"),
            UpdateEvent::Failure
        );
        assert_eq!(classify("something else"), UpdateEvent::Other);
    }

    #[test]
    fn detects_reupdate_loop_within_window() {
        let lines: Vec<UpdateLogLine> = [
            ("2026-12-19T13:00:00", "Beginning update thread"),
            ("2026-12-19T13:01:00", "No changes to apply!"),
            ("2026-12-19T13:02:00", "Beginning update thread"),
            ("2026-12-19T13:03:00", "Beginning update thread"),
        ]
        .iter()
        .map(|(ts, msg)| UpdateLogLine {
            timestamp: ts.to_string(),
            message: msg.to_string(),
        })
        .collect();
        assert!(detect_update_loop(&lines, 3, 600));
        assert!(!detect_update_loop(&lines, 3, 60));
        assert!(!detect_update_loop(&lines, 4, 600));
    }

    #[test]
    fn timestamp_diff_spans_midnight() {
        assert_eq!(
            timestamp_diff_secs("2026-12-19T23:59:50", "2026-12-20T00:00:10"),
            20
        );
    }

    #[test]
    fn read_new_lines_respects_offset_and_truncation() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("update_success.log");
        std::fs::write(
            &log,
            "2026-12-19T13:59:48: Beginning update thread\n2026-12-19T13:59:49: No changes to apply!\n",
        )
        .unwrap();
        let size = std::fs::metadata(&log).unwrap().len();
        let (lines, offset) = read_new_lines(&log, 0);
        assert_eq!(lines.len(), 2);
        assert_eq!(offset, size);
        // No new data since offset.
        let (lines, _) = read_new_lines(&log, size);
        assert!(lines.is_empty());
        // Truncated file restarts from 0.
        std::fs::write(&log, "2026-12-19T14:00:00: Beginning update thread\n").unwrap();
        let (lines, _) = read_new_lines(&log, size);
        assert_eq!(lines.len(), 1);
    }
}
