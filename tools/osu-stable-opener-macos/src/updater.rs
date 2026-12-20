//! Updater log parsing and re-update loop detection.

use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateLogLine {
    pub timestamp: String,
    pub message: String,
}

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

pub fn parse_line(line: &str) -> Option<UpdateLogLine> {
    let line = line.trim_end_matches(['\r', '\n']);
    let (timestamp, message) = line.split_once(": ")?;
    if timestamp.len() != 19 || timestamp.as_bytes()[10] != b'T' {
        return None;
    }
    Some(UpdateLogLine {
        timestamp: timestamp.to_owned(),
        message: message.to_owned(),
    })
}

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
        || m.contains("ending update thread with result: noupdate")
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

pub fn read_new_lines(path: &Path, offset: u64) -> (Vec<UpdateLogLine>, u64) {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut file) = std::fs::File::open(path) else {
        return (Vec::new(), offset);
    };
    let Ok(meta) = file.metadata() else {
        return (Vec::new(), offset);
    };
    let size = meta.len();
    let start = if size < offset { 0 } else { offset };
    if file.seek(SeekFrom::Start(start)).is_err() {
        return (Vec::new(), offset);
    }
    let mut buf = String::new();
    if file.read_to_string(&mut buf).is_err() {
        return (Vec::new(), offset);
    }
    (buf.lines().filter_map(parse_line).collect(), size)
}

pub fn detect_update_loop(lines: &[UpdateLogLine], threshold: usize, window_secs: u64) -> bool {
    // Deduplicate identical (timestamp, message) pairs: updater logs are
    // rotated between update.log/update_success.log and an offset reset
    // must not fabricate additional update threads.
    let mut seen: Vec<(&str, &str)> = Vec::new();
    let mut begun: Vec<&UpdateLogLine> = Vec::new();
    for l in lines {
        if classify(&l.message) != UpdateEvent::UpdateThreadBegun {
            continue;
        }
        let key = (l.timestamp.as_str(), l.message.as_str());
        if seen.contains(&key) {
            continue;
        }
        seen.push(key);
        begun.push(l);
    }
    if begun.len() < threshold {
        return false;
    }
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

fn timestamp_diff_secs(a: &str, b: &str) -> u64 {
    match (parse_timestamp(a), parse_timestamp(b)) {
        (Some(a), Some(b)) => b.saturating_sub(a),
        _ => 0,
    }
}

fn parse_timestamp(ts: &str) -> Option<u64> {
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
    let y = year as i64 - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let mp = if month > 2 { month - 3 } else { month + 9 } as i64;
    let doy = (153 * mp as u64 + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = (era * 146_097 + doe as i64) - 719_468;
    Some((days.max(0) as u64) * 86_400 + hour * 3600 + min * 60 + sec)
}

/// Summary of the tail of the updater logs for status output.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UpdaterSummary {
    pub lines: usize,
    pub update_threads: usize,
    pub no_changes: usize,
    pub failures: usize,
    pub loop_detected: bool,
}

pub fn summarize(lines: &[UpdateLogLine]) -> UpdaterSummary {
    let mut s = UpdaterSummary {
        lines: lines.len(),
        ..Default::default()
    };
    for l in lines {
        match classify(&l.message) {
            UpdateEvent::UpdateThreadBegun => s.update_threads += 1,
            UpdateEvent::NoChanges => s.no_changes += 1,
            UpdateEvent::Failure => s.failures += 1,
            _ => {}
        }
    }
    s.loop_detected = detect_update_loop(lines, 3, 600);
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_classifies_real_lines() {
        let line = parse_line("2026-12-19T13:59:48: Beginning update thread\r").unwrap();
        assert_eq!(line.timestamp, "2026-12-19T13:59:48");
        assert_eq!(classify(&line.message), UpdateEvent::UpdateThreadBegun);
        assert_eq!(classify("Stream: Stable40"), UpdateEvent::StreamDeclared);
        assert_eq!(classify("No changes to apply!"), UpdateEvent::NoChanges);
        assert_eq!(classify("Error: sharing violation"), UpdateEvent::Failure);
        assert!(parse_line("not a log line").is_none());
    }

    #[test]
    fn detects_update_loop_window() {
        let mk = |ts: &str, msg: &str| UpdateLogLine {
            timestamp: ts.into(),
            message: msg.into(),
        };
        let lines = vec![
            mk("2026-12-19T13:00:00", "Beginning update thread"),
            mk("2026-12-19T13:01:00", "No changes to apply!"),
            mk("2026-12-19T13:02:00", "Beginning update thread"),
            mk("2026-12-19T13:03:00", "Beginning update thread"),
        ];
        assert!(detect_update_loop(&lines, 3, 600));
        assert!(!detect_update_loop(&lines, 3, 60));
        let s = summarize(&lines);
        assert_eq!(s.update_threads, 3);
        assert!(s.loop_detected);
        // Duplicate reads of the same timestamped line are not new threads.
        let dup = vec![lines[0].clone(), lines[0].clone(), lines[0].clone()];
        assert!(!detect_update_loop(&dup, 3, 600));
    }

    #[test]
    fn read_new_lines_handles_offset_and_truncation() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("update_success.log");
        std::fs::write(
            &p,
            "2026-12-19T13:59:48: Beginning update thread\n2026-12-19T13:59:49: No changes to apply!\n",
        )
        .unwrap();
        let size = std::fs::metadata(&p).unwrap().len();
        let (lines, off) = read_new_lines(&p, 0);
        assert_eq!(lines.len(), 2);
        assert_eq!(off, size);
        let (lines, _) = read_new_lines(&p, size);
        assert!(lines.is_empty());
        std::fs::write(&p, "2026-12-19T14:00:00: Beginning update thread\n").unwrap();
        let (lines, _) = read_new_lines(&p, size);
        assert_eq!(lines.len(), 1);
    }
}
