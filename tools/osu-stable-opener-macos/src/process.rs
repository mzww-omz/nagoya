//! macOS process observability and safe process termination.
//!
//! Processes are attributed to this laboratory by exact `WINEPREFIX`
//! environment matching where macOS exposes the environment (wineserver
//! and helper services) and by resolved working directory for PE client
//! processes (`osu!.exe`), whose environment `ps eww` does not expose on
//! macOS. Termination is always by explicit PIDs / prefix wineserver —
//! never by broad pattern kills.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessKind {
    OsuClient,
    WineServer,
    WineService,
    WineDebugger,
    WineOther,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ManagedProcess {
    pub pid: u32,
    pub ppid: u32,
    pub state: String,
    pub cpu_percent: f32,
    pub mem_percent: f32,
    pub kind: ProcessKind,
    pub summary: String,
}

impl ManagedProcess {
    pub fn kind_name(&self) -> &'static str {
        match self.kind {
            ProcessKind::OsuClient => "osu",
            ProcessKind::WineServer => "wineserver",
            ProcessKind::WineService => "wine-service",
            ProcessKind::WineDebugger => "winedbg",
            ProcessKind::WineOther => "wine",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SessionSnapshot {
    pub processes: Vec<ManagedProcess>,
    pub osu_instances: usize,
    pub has_wineserver: bool,
    pub has_debugger: bool,
    pub total_cpu_percent: f32,
    pub total_mem_percent: f32,
}

impl SessionSnapshot {
    pub fn osu_processes(&self) -> Vec<&ManagedProcess> {
        self.processes
            .iter()
            .filter(|p| p.kind == ProcessKind::OsuClient)
            .collect()
    }
    pub fn multiple_instances(&self) -> bool {
        self.osu_instances > 1
    }
}

struct PsRow {
    pid: u32,
    ppid: u32,
    state: String,
    cpu: f32,
    mem: f32,
    rest: String,
}

fn parse_ps_row(line: &str) -> Option<PsRow> {
    let mut fields = line.split_whitespace();
    let pid: u32 = fields.next()?.parse().ok()?;
    let ppid: u32 = fields.next()?.parse().ok()?;
    let state = fields.next()?.to_owned();
    let cpu: f32 = fields.next()?.parse().ok()?;
    let mem: f32 = fields.next()?.parse().ok()?;
    let rest = fields.collect::<Vec<_>>().join(" ");
    Some(PsRow {
        pid,
        ppid,
        state,
        cpu,
        mem,
        rest,
    })
}

fn env_matches_prefix(rest: &str, prefix: &Path) -> bool {
    let marker = format!("WINEPREFIX={}", prefix.display());
    rest.split_whitespace().any(|tok| tok == marker)
}

fn canonical(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn path_within_prefix(cwd: &Path, prefix: &Path) -> bool {
    canonical(cwd).starts_with(canonical(prefix))
}

fn classify_command(command: &str) -> (ProcessKind, String) {
    let lower = command.to_ascii_lowercase();
    if lower.contains("osu!.exe") {
        return (ProcessKind::OsuClient, "osu!.exe".into());
    }
    if lower.contains("wineserver") {
        return (ProcessKind::WineServer, "wineserver".into());
    }
    if lower.contains("winedbg") {
        return (ProcessKind::WineDebugger, "winedbg".into());
    }
    for svc in [
        "services.exe",
        "svchost.exe",
        "winedevice.exe",
        "plugplay.exe",
        "rpcss.exe",
        "explorer.exe",
        "conhost.exe",
        "wineboot.exe",
    ] {
        if lower.contains(svc) {
            return (ProcessKind::WineService, svc.to_owned());
        }
    }
    (ProcessKind::WineOther, "wine process".into())
}

/// True if a process line is a candidate whose working directory must be
/// checked to attribute it to a prefix (`osu!.exe`/`winedbg`).
pub fn needs_cwd_attribution(command: &str) -> bool {
    let lower = command.to_ascii_lowercase();
    lower.contains("osu!") || lower.contains("winedbg")
}

/// Resolve a process's current working directory with `lsof`.
pub fn process_cwd(pid: u32) -> Option<PathBuf> {
    let out = std::process::Command::new("lsof")
        .args(["-a", "-p", &pid.to_string(), "-d", "cwd", "-Fn"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        if let Some(path) = line.strip_prefix('n') {
            if !path.is_empty() {
                return Some(PathBuf::from(path));
            }
        }
    }
    None
}

/// Build a snapshot from `ps eww` output plus a map of known process
/// working directories (keyed by pid). This is deterministic and
/// unit-testable without touching live processes.
pub fn snapshot_from_ps_with_cwds(
    ps_output: &str,
    prefix: &Path,
    cwds: &HashMap<u32, PathBuf>,
) -> SessionSnapshot {
    let mut processes: Vec<ManagedProcess> = Vec::new();
    for line in ps_output.lines() {
        let Some(row) = parse_ps_row(line) else {
            continue;
        };
        let env_owned = env_matches_prefix(&row.rest, prefix);
        let cwd_owned = needs_cwd_attribution(&row.rest)
            && cwds
                .get(&row.pid)
                .map(|cwd| path_within_prefix(cwd, prefix))
                .unwrap_or(false);
        if !env_owned && !cwd_owned {
            continue;
        }
        let (kind, summary) = classify_command(&row.rest);
        processes.push(ManagedProcess {
            pid: row.pid,
            ppid: row.ppid,
            state: row.state,
            cpu_percent: row.cpu,
            mem_percent: row.mem,
            kind,
            summary,
        });
    }
    processes.sort_by_key(|p| p.pid);
    let osu_instances = processes
        .iter()
        .filter(|p| p.kind == ProcessKind::OsuClient)
        .count();
    let has_wineserver = processes.iter().any(|p| p.kind == ProcessKind::WineServer);
    let has_debugger = processes
        .iter()
        .any(|p| p.kind == ProcessKind::WineDebugger);
    let total_cpu_percent = processes.iter().map(|p| p.cpu_percent).sum();
    let total_mem_percent = processes.iter().map(|p| p.mem_percent).sum();
    SessionSnapshot {
        processes,
        osu_instances,
        has_wineserver,
        has_debugger,
        total_cpu_percent,
        total_mem_percent,
    }
}

/// Backwards-compatible helper used by tests/fixtures (no cwd map).
#[cfg(test)]
pub fn snapshot_from_ps(ps_output: &str, prefix: &Path) -> SessionSnapshot {
    snapshot_from_ps_with_cwds(ps_output, prefix, &HashMap::new())
}

/// Snapshot managed processes on the live host.
pub fn snapshot(prefix: &Path) -> SessionSnapshot {
    let ps_output = std::process::Command::new("ps")
        .args(["eww", "-axo", "pid=,ppid=,stat=,%cpu=,%mem=,command="])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    let mut cwds: HashMap<u32, PathBuf> = HashMap::new();
    for line in ps_output.lines() {
        let Some(row) = parse_ps_row(line) else {
            continue;
        };
        if !env_matches_prefix(&row.rest, prefix) && needs_cwd_attribution(&row.rest) {
            if let Some(cwd) = process_cwd(row.pid) {
                cwds.insert(row.pid, cwd);
            }
        }
    }
    snapshot_from_ps_with_cwds(&ps_output, prefix, &cwds)
}

/// Parent/child rendering for status output.
pub fn format_tree(processes: &[ManagedProcess]) -> Vec<String> {
    let mut lines = Vec::new();
    let roots: Vec<&ManagedProcess> = processes
        .iter()
        .filter(|p| !processes.iter().any(|q| q.pid == p.ppid))
        .collect();
    fn walk<'a>(
        p: &'a ManagedProcess,
        all: &[&'a ManagedProcess],
        depth: usize,
        out: &mut Vec<String>,
    ) {
        out.push(format!(
            "{}{} pid={} ppid={} state={} cpu={:.1}% mem={:.1}% {}",
            "  ".repeat(depth),
            p.kind_name(),
            p.pid,
            p.ppid,
            p.state,
            p.cpu_percent,
            p.mem_percent,
            p.summary
        ));
        for child in all.iter().filter(|c| c.ppid == p.pid) {
            walk(child, all, depth + 1, out);
        }
    }
    let all: Vec<&ManagedProcess> = processes.iter().collect();
    for r in roots {
        walk(r, &all, 0, &mut lines);
    }
    for p in processes {
        if !lines.iter().any(|l| l.contains(&format!("pid={} ", p.pid))) {
            lines.push(format!(
                "{} pid={} ppid={} state={}",
                p.kind_name(),
                p.pid,
                p.ppid,
                p.state
            ));
        }
    }
    lines
}

/// Terminate explicit managed PIDs with SIGTERM, then SIGKILL after the
/// grace period. Never uses pattern matching; waits quietly so a
/// disappearing process does not leak noisy kill errors.
pub fn terminate_pids(pids: &[u32], grace_secs: u64) -> (Vec<u32>, Vec<(u32, String)>) {
    let errors: Vec<(u32, String)> = Vec::new();
    for &pid in pids {
        if !pid_alive_raw(pid) {
            continue;
        }
        let _ = std::process::Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .stderr(std::process::Stdio::null())
            .status();
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(grace_secs);
    while std::time::Instant::now() < deadline {
        if pids.iter().all(|&p| !pid_alive_raw(p)) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
    }
    let mut killed = Vec::new();
    for &pid in pids {
        if pid_alive_raw(pid) {
            let _ = std::process::Command::new("kill")
                .args(["-KILL", &pid.to_string()])
                .stderr(std::process::Stdio::null())
                .status();
        }
        if !pid_alive_raw(pid) {
            killed.push(pid);
        }
    }
    (killed, errors)
}

fn pid_alive_raw(pid: u32) -> bool {
    std::process::Command::new("kill")
        .args(["-0", &pid.to_string()])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

pub fn pid_alive(pid: u32) -> bool {
    pid_alive_raw(pid)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PREFIX: &str = "/tmp/nagoya-lab/prefix";

    fn line(pid: u32, ppid: u32, state: &str, cpu: &str, mem: &str, cmd: &str) -> String {
        format!("{pid} {ppid} {state} {cpu} {mem} {cmd} WINEPREFIX={PREFIX} HOME=/Users/x")
    }

    #[test]
    fn parses_managed_processes_by_exact_prefix() {
        let ps = [
            line(100, 1, "SNs", "0.4", "0.2", "C:\\osu!\\osu!.exe"),
            line(101, 1, "SNs", "0.1", "0.1", "/opt/wine/bin/wineserver"),
            line(
                102,
                1,
                "SN",
                "0.0",
                "0.0",
                "C:\\windows\\system32\\services.exe",
            ),
            "103 1 S 0.0 0.0 unrelated WINEPREFIX=/tmp/other/prefix".to_owned(),
            "104 1 S 0.0 0.0 C:\\osu!\\osu!.exe".to_owned(),
        ]
        .join("\n");
        let snap = snapshot_from_ps(&ps, Path::new(PREFIX));
        assert_eq!(snap.osu_instances, 1);
        assert!(snap.has_wineserver);
        assert!(!snap.has_debugger);
        assert_eq!(snap.processes.len(), 3);
        assert_eq!(snap.osu_processes()[0].pid, 100);
        assert_eq!(snap.osu_processes()[0].kind, ProcessKind::OsuClient);
        assert!((snap.total_cpu_percent - 0.5).abs() < f32::EPSILON);
    }

    #[test]
    fn attributes_envless_client_processes_by_cwd() {
        // macOS `ps eww` does not expose the environment of PE child
        // processes; lsof cwd resolves them to the prefix.
        let ps = [
            "200 1 SN 2.0 0.5 C:\\osu!\\osu!.exe".to_owned(),
            "201 1 SN 0.1 0.1 /opt/wine/bin/wineserver".to_owned(),
            "202 1 SN 0.0 0.0 C:\\osu!\\osu!.exe".to_owned(),
        ]
        .join("\n");
        let mut cwds = HashMap::new();
        cwds.insert(200, PathBuf::from("/tmp/nagoya-lab/prefix/drive_c/osu!"));
        cwds.insert(
            202,
            PathBuf::from("/Applications/osu-kegworks.app/prefix/drive_c/osu!"),
        );
        let snap = snapshot_from_ps_with_cwds(&ps, Path::new(PREFIX), &cwds);
        assert_eq!(snap.osu_instances, 1);
        assert_eq!(snap.osu_processes()[0].pid, 200);
        assert!(!snap.has_wineserver);
    }

    #[test]
    fn detects_multiple_instances_and_debugger() {
        let ps = [
            line(1, 1, "S", "1", "1", "C:\\osu!\\osu!.exe"),
            line(2, 1, "S", "1", "1", "C:\\osu!\\osu!.exe"),
            line(3, 1, "S", "0", "0", "winedbg --auto 1 2"),
        ]
        .join("\n");
        let snap = snapshot_from_ps(&ps, Path::new(PREFIX));
        assert!(snap.multiple_instances());
        assert!(snap.has_debugger);
    }

    #[test]
    fn process_tree_contains_parent_child_indentation() {
        let ps = [
            line(10, 1, "S", "0", "0", "wineserver"),
            line(11, 10, "S", "0", "0", "C:\\osu!\\osu!.exe"),
        ]
        .join("\n");
        let snap = snapshot_from_ps(&ps, Path::new(PREFIX));
        let lines = format_tree(&snap.processes);
        assert_eq!(lines.len(), 2);
        assert!(lines
            .iter()
            .any(|l| l.contains("pid=11") && l.starts_with("  ")));
    }

    #[test]
    fn non_matching_and_garbage_lines_are_ignored() {
        let snap = snapshot_from_ps(
            "garbage\n105 1 S 0 0 x WINEPREFIX=/tmp/nagoya-lab/prefix-evil\n",
            Path::new(PREFIX),
        );
        assert!(snap.processes.is_empty());
    }
}
