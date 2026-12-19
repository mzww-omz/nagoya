//! Stale process detection and cleanup via `/proc`.
//!
//! Lesson from the client lab (2026-12-19): pattern-based kills
//! (`pkill -f …`) match the invoking shell itself and kill it.
//! This module therefore matches **exact process names** read from
//! `/proc/<pid>/comm` and kills by PID, never by command-line pattern.

use std::path::Path;

/// A process found on the system.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcInfo {
    pub pid: u32,
    /// Exact process name from `/proc/<pid>/comm`.
    pub name: String,
}

/// Exact process names that indicate a stale osu!stable instance or
/// its Wine server. Matching is exact — never a substring or pattern.
pub const STALE_PROCESS_NAMES: &[&str] = &["osu!.exe", "wineserver"];

/// Scan `/proc` for processes whose exact name is in `names`.
pub fn find_processes(named: &[&str]) -> Vec<ProcInfo> {
    find_processes_in(Path::new("/proc"), named)
}

/// Scan an arbitrary procfs-like directory (testable with fixtures).
pub fn find_processes_in(proc_root: &Path, names: &[&str]) -> Vec<ProcInfo> {
    let mut found = Vec::new();
    let Ok(entries) = std::fs::read_dir(proc_root) else {
        return found;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(pid_str) = name.to_str() else {
            continue;
        };
        let Ok(pid) = pid_str.parse::<u32>() else {
            continue;
        };
        let comm_path = entry.path().join("comm");
        let Ok(comm) = std::fs::read_to_string(&comm_path) else {
            continue;
        };
        // comm holds the name plus a trailing newline.
        let comm = comm.trim_end_matches('\n');
        if names.contains(&comm) {
            found.push(ProcInfo {
                pid,
                name: comm.to_owned(),
            });
        }
    }
    found.sort_by_key(|p| p.pid);
    found
}

/// Send SIGKILL to the given PIDs via the `kill` utility. Returns the
/// PIDs that were signalled. Errors for individual PIDs are collected
/// in the returned vector of (pid, error) pairs.
pub fn kill_pids(pids: &[u32]) -> (Vec<u32>, Vec<(u32, String)>) {
    let mut killed = Vec::new();
    let mut errors = Vec::new();
    for &pid in pids {
        match std::process::Command::new("kill")
            .args(["-9", &pid.to_string()])
            .status()
        {
            Ok(status) if status.success() => killed.push(pid),
            Ok(status) => errors.push((pid, format!("kill exited {status}"))),
            Err(e) => errors.push((pid, e.to_string())),
        }
    }
    (killed, errors)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_proc(root: &Path, pid: u32, comm: &str) {
        let dir = root.join(pid.to_string());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("comm"), format!("{comm}\n")).unwrap();
    }

    #[test]
    fn exact_name_matching_only() {
        let dir = tempfile::tempdir().unwrap();
        write_proc(dir.path(), 100, "osu!.exe");
        write_proc(dir.path(), 101, "wineserver");
        write_proc(dir.path(), 102, "osu!");
        write_proc(dir.path(), 103, "my-osu!.exe-wrapper");
        write_proc(dir.path(), 104, "wineserver64");
        let found = find_processes_in(dir.path(), STALE_PROCESS_NAMES);
        let pids: Vec<u32> = found.iter().map(|p| p.pid).collect();
        assert_eq!(pids, vec![100, 101], "substring matches must not kill");
    }

    #[test]
    fn non_numeric_entries_are_ignored() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("self"), "x").unwrap();
        write_proc(dir.path(), 7, "osu!.exe");
        let found = find_processes_in(dir.path(), STALE_PROCESS_NAMES);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].pid, 7);
    }

    #[test]
    fn missing_proc_root_yields_no_processes() {
        let found = find_processes_in(Path::new("/nonexistent/proc"), STALE_PROCESS_NAMES);
        assert!(found.is_empty());
    }
}
