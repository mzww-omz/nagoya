//! Launch orchestration: preflight, config backup/integrity, bounded
//! attempts, updater monitoring, explicit readiness checks and safe
//! lifecycle cleanup.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::backup;
use crate::certs;
use crate::eventlog::{append_event, Event};
use crate::manifest::Manifest;
use crate::paths::LabPaths;
use crate::process::{self, SessionSnapshot};
use crate::runtime::RuntimeCandidate;
use crate::updater;
use crate::window::{self, ClientWindowState};

#[derive(Debug, Clone)]
pub struct LaunchOptions {
    pub attempts: u32,
    pub timeout_secs: u64,
    pub backoff_secs: u64,
    pub auto_restore: bool,
    pub keep_backups: usize,
    pub allow_multiple: bool,
    pub dry_run: bool,
    pub detach: bool,
    pub wine_debug: String,
    pub devserver_override: Option<String>,
}

impl Default for LaunchOptions {
    fn default() -> Self {
        Self {
            attempts: 4,
            timeout_secs: 150,
            backoff_secs: 2,
            auto_restore: true,
            keep_backups: 10,
            allow_multiple: false,
            dry_run: false,
            detach: false,
            wine_debug: "-all".into(),
            devserver_override: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct SessionState {
    #[serde(default)]
    pub active: bool,
    #[serde(default)]
    pub phase: String,
    #[serde(default)]
    pub attempt: u32,
    #[serde(default)]
    pub started_at: String,
    #[serde(default)]
    pub launch_dir: String,
    #[serde(default)]
    pub pids: Vec<u32>,
    #[serde(default)]
    pub devserver: Option<String>,
    #[serde(default)]
    pub outcome: Option<String>,
}

pub fn load_session(paths: &LabPaths) -> SessionState {
    std::fs::read_to_string(paths.session_file())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

pub fn save_session(paths: &LabPaths, state: &SessionState) -> Result<(), String> {
    std::fs::create_dir_all(paths.state_dir()).map_err(|e| e.to_string())?;
    let tmp = paths.session_file().with_extension("json.tmp");
    std::fs::write(
        &tmp,
        serde_json::to_string_pretty(state).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, paths.session_file()).map_err(|e| e.to_string())?;
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaunchOutcome {
    Ready {
        attempt: u32,
        pid: u32,
        phase: String,
        launch_dir: PathBuf,
    },
    Detached {
        pid: u32,
        launch_dir: PathBuf,
    },
    Exhausted {
        attempts: u32,
        reason: String,
    },
    PreflightFailed {
        reason: String,
    },
    DryRun {
        summary: String,
    },
}

fn emit(paths: &LabPaths, event: &str, detail: Option<String>) {
    let _ = append_event(&paths.events_file(), &Event::new(event, detail));
}

/// Convert `<prefix>/drive_c/osu!/osu!.exe` into `C:\osu!\osu!.exe`.
pub fn windows_path_for_prefix(prefix: &Path, target: &Path) -> Option<String> {
    let drive_c = prefix.join("drive_c");
    let rel = target.strip_prefix(&drive_c).ok()?;
    let parts: Vec<String> = rel
        .components()
        .filter_map(|c| match c {
            std::path::Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    if parts.is_empty() {
        return None;
    }
    Some(format!("C:\\{}", parts.join("\\")))
}

fn runtime_from_manifest(wine: &str) -> RuntimeCandidate {
    RuntimeCandidate::from_wine("manifest", "manifest", PathBuf::from(wine))
}

fn updater_offsets(osu_dir: &Path) -> Vec<(PathBuf, u64)> {
    let logs = osu_dir.join("Logs");
    ["update.log", "update_success.log"]
        .iter()
        .map(|n| {
            let p = logs.join(n);
            let size = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
            (p, size)
        })
        .collect()
}

fn read_updater(
    offsets: &mut [(PathBuf, u64)],
    paths: &LabPaths,
    attempt: u32,
    session_lines: &mut Vec<updater::UpdateLogLine>,
) {
    for (path, offset) in offsets.iter_mut() {
        let (lines, new_offset) = updater::read_new_lines(path, *offset);
        *offset = new_offset;
        for line in &lines {
            let class = updater::classify(&line.message);
            emit(
                paths,
                "updater_event",
                Some(format!("attempt={attempt} {class:?}: {}", line.message)),
            );
            session_lines.push(line.clone());
        }
    }
    if updater::detect_update_loop(session_lines, 3, 600) {
        emit(
            paths,
            "updater_loop_detected",
            Some(format!("attempt={attempt} >=3 update threads within 600s")),
        );
    }
}

/// Gracefully stop every process belonging to this isolated prefix.
pub fn stop_prefix(
    paths: &LabPaths,
    runtime_wine: Option<&Path>,
    grace_secs: u64,
) -> Result<(Vec<u32>, Vec<String>), String> {
    let before = process::snapshot(&paths.prefix());
    if before.processes.is_empty() {
        let mut session = load_session(paths);
        session.active = false;
        session.phase = "stopped".into();
        let _ = save_session(paths, &session);
        return Ok((Vec::new(), Vec::new()));
    }
    emit(
        paths,
        "stop_requested",
        Some(format!(
            "pids={}",
            before
                .processes
                .iter()
                .map(|p| p.pid.to_string())
                .collect::<Vec<_>>()
                .join(",")
        )),
    );
    let mut notes = Vec::new();
    if let Some(wine) = runtime_wine {
        let wineserver = wine
            .parent()
            .map(|p| p.join("wineserver"))
            .unwrap_or_else(|| PathBuf::from("wineserver"));
        if wineserver.is_file() {
            let status = Command::new(&wineserver)
                .arg("-k")
                .env("WINEPREFIX", paths.prefix())
                .env("WINEDEBUG", "-all")
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            match status {
                Ok(s) if s.success() => notes.push("wineserver -k sent".to_owned()),
                Ok(s) => notes.push(format!("wineserver -k exited {s}")),
                Err(e) => notes.push(format!("wineserver -k unavailable: {e}")),
            }
        }
        let deadline = Instant::now() + Duration::from_secs(grace_secs);
        while Instant::now() < deadline {
            if process::snapshot(&paths.prefix()).processes.is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }
    let after = process::snapshot(&paths.prefix());
    let remaining: Vec<u32> = after.processes.iter().map(|p| p.pid).collect();
    let (terminated, errors) = if remaining.is_empty() {
        (Vec::new(), Vec::new())
    } else {
        process::terminate_pids(&remaining, grace_secs.max(1))
    };
    let mut killed = terminated;
    killed.extend(
        before
            .processes
            .iter()
            .map(|p| p.pid)
            .filter(|pid| !process::pid_alive(*pid)),
    );
    killed.sort_unstable();
    killed.dedup();
    for (pid, err) in errors {
        notes.push(format!("pid {pid}: {err}"));
    }
    emit(
        paths,
        "stop_completed",
        Some(format!("stopped={:?} notes={}", killed, notes.join("; "))),
    );
    let mut session = load_session(paths);
    session.active = false;
    session.phase = "stopped".into();
    session.outcome = Some("stopped".into());
    let _ = save_session(paths, &session);
    Ok((killed, notes))
}

/// Remove transient force-repair marker left by a crashed/aborted
/// updater run. An empty `.require_update` makes osu!stable enter its
/// repair/updater mode, which discards `-devserver` and connects to the
/// official Bancho endpoint. Clearing the marker in the isolated prefix
/// restores the configured laboratory endpoint; it does not modify the
/// client binary or disable any online restriction.
pub fn remove_stale_repair_marker(osu_dir: &Path) -> bool {
    let marker = osu_dir.join(".require_update");
    if marker.is_file() {
        std::fs::remove_file(&marker).is_ok()
    } else {
        false
    }
}

/// Execute one launch run. Returns the outcome while leaving a ready
/// client running (or cleaning failed attempts up).
pub fn launch(paths: &LabPaths, options: &LaunchOptions) -> LaunchOutcome {
    let manifest = match Manifest::load(paths) {
        Ok(m) => m,
        Err(e) => return LaunchOutcome::PreflightFailed { reason: e },
    };
    let profile = &manifest.profile_snapshot;
    let runtime = runtime_from_manifest(&manifest.runtime.wine);
    if !runtime.wine.is_file() {
        return LaunchOutcome::PreflightFailed {
            reason: format!("Wine runtime missing at {}", runtime.wine.display()),
        };
    }
    if !paths.drive_c().is_dir() {
        return LaunchOutcome::PreflightFailed {
            reason: format!("Wine prefix missing at {}", paths.prefix().display()),
        };
    }
    let osu_dir = paths.osu_dir();
    let exe = osu_dir.join("osu!.exe");
    if !exe.is_file() {
        return LaunchOutcome::PreflightFailed {
            reason: format!("osu!.exe missing at {}", exe.display()),
        };
    }
    if profile.endpoint.trust_lab_ca && profile.endpoint.ca_cert.is_some() {
        let ca = profile.ca_cert_path(&paths.root).unwrap_or_default();
        if !ca.is_file() {
            return LaunchOutcome::PreflightFailed {
                reason: format!("laboratory CA certificate missing: {}", ca.display()),
            };
        }
        if !certs::ca_trusted_in_prefix(paths) {
            return LaunchOutcome::PreflightFailed {
                reason: "laboratory CA is not trusted in the isolated prefix; run `repair`".into(),
            };
        }
    }
    let existing = process::snapshot(&paths.prefix());
    if existing.osu_instances > 0 && !options.allow_multiple {
        return LaunchOutcome::PreflightFailed {
            reason: format!(
                "a managed osu!stable instance is already running ({}); stop it first or pass --allow-multiple",
                existing
                    .osu_processes()
                    .iter()
                    .map(|p| p.pid.to_string())
                    .collect::<Vec<_>>()
                    .join(",")
            ),
        };
    }
    if existing.multiple_instances() {
        emit(
            paths,
            "multi_instance_detected",
            Some(format!("existing_osu_instances={}", existing.osu_instances)),
        );
    }
    let devserver = options
        .devserver_override
        .clone()
        .or_else(|| profile.endpoint.devserver.clone());
    let endpoint_listening = if profile.endpoint.trust_lab_ca {
        std::net::TcpStream::connect_timeout(
            &format!("127.0.0.1:{}", profile.endpoint.tls_port)
                .parse()
                .unwrap_or_else(|_| "127.0.0.1:443".parse().unwrap()),
            Duration::from_millis(400),
        )
        .is_ok()
    } else {
        true
    };
    if options.dry_run {
        let summary = format!(
            "dry run: wine={} prefix={} osu_dir={} devserver={:?} attempts={} timeout_secs={} tls_proxy_listening={}",
            runtime.wine.display(),
            paths.prefix().display(),
            osu_dir.display(),
            devserver,
            options.attempts,
            options.timeout_secs,
            endpoint_listening
        );
        emit(paths, "launch_dry_run", Some(summary.clone()));
        return LaunchOutcome::DryRun { summary };
    }
    emit(
        paths,
        "launch_preflight",
        Some(format!(
            "profile={} devserver={:?} tls_proxy_listening={} existing_osu={}",
            profile.name, devserver, endpoint_listening, existing.osu_instances
        )),
    );
    if profile.endpoint.trust_lab_ca && !endpoint_listening {
        emit(
            paths,
            "endpoint_proxy_not_listening",
            Some(format!(
                "no listener on 127.0.0.1:{} (start the lab TLS proxy before expecting server contact)",
                profile.endpoint.tls_port
            )),
        );
    }
    if existing.osu_instances > 0 && options.allow_multiple {
        emit(
            paths,
            "multi_instance_launch_allowed",
            Some(format!("existing_osu_instances={}", existing.osu_instances)),
        );
    }

    // Config backup and integrity.
    let id = backup::backup_id_now();
    match backup::create_backup(&osu_dir, &paths.backups_dir(), &id) {
        Ok(b) => {
            emit(
                paths,
                "backup_created",
                Some(format!("id={} files={}", b.id, b.files.len())),
            );
            match backup::prune_backups(&paths.backups_dir(), options.keep_backups) {
                Ok(removed) => {
                    for rid in removed {
                        emit(paths, "backup_pruned", Some(rid));
                    }
                }
                Err(e) => emit(paths, "backup_prune_failed", Some(e.to_string())),
            }
        }
        Err(e) => emit(paths, "backup_failed", Some(e.to_string())),
    }
    for cfg in backup::cfg_files(&osu_dir) {
        match backup::check_integrity(&cfg) {
            Ok(i) if !i.intact => {
                emit(
                    paths,
                    "cfg_integrity_failed",
                    Some(format!(
                        "{} reason={}",
                        cfg.file_name().unwrap_or_default().to_string_lossy(),
                        i.reason.unwrap_or_default()
                    )),
                );
                if options.auto_restore {
                    let mut restored = false;
                    for b in backup::list_backups(&paths.backups_dir()) {
                        if backup::restore_backup(&osu_dir, &b).is_ok() {
                            emit(paths, "cfg_restored", Some(format!("from backup {}", b.id)));
                            restored = true;
                            break;
                        }
                    }
                    if !restored {
                        emit(paths, "cfg_restore_unavailable", None);
                    }
                }
            }
            Ok(_) => emit(
                paths,
                "cfg_integrity_ok",
                Some(
                    cfg.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                ),
            ),
            Err(e) => emit(paths, "cfg_integrity_unknown", Some(e.to_string())),
        }
    }

    let total_attempts = options.attempts.max(1);
    let mut last_reason = String::from("no attempt executed");
    for attempt in 1..=total_attempts {
        if remove_stale_repair_marker(&osu_dir) {
            emit(
                paths,
                "stale_repair_marker_removed",
                Some(format!(
                    "attempt={attempt} removed .require_update (force-repair mode would discard -devserver)"
                )),
            );
        }
        let launch_id = format!(
            "{}-attempt{attempt}",
            crate::eventlog::utc_now_iso()
                .replace(':', "")
                .replace('T', "-")
        );
        let launch_dir = paths.launches_dir().join(&launch_id);
        if let Err(e) = std::fs::create_dir_all(&launch_dir) {
            return LaunchOutcome::PreflightFailed {
                reason: format!("cannot create launch directory: {e}"),
            };
        }
        let stdout_path = launch_dir.join("wine.stdout.log");
        let stderr_path = launch_dir.join("wine.stderr.log");
        let mut offsets = updater_offsets(&osu_dir);
        let mut updater_lines: Vec<updater::UpdateLogLine> = Vec::new();
        let stdout = match std::fs::File::create(&stdout_path) {
            Ok(f) => f,
            Err(e) => {
                return LaunchOutcome::PreflightFailed {
                    reason: format!("cannot create launch log: {e}"),
                }
            }
        };
        let stderr = match std::fs::File::create(&stderr_path) {
            Ok(f) => f,
            Err(e) => {
                return LaunchOutcome::PreflightFailed {
                    reason: format!("cannot create launch log: {e}"),
                }
            }
        };
        let mut cmd = Command::new(&runtime.wine);
        let exe_arg = windows_path_for_prefix(&paths.prefix(), &exe)
            .unwrap_or_else(|| exe.display().to_string());
        cmd.arg(exe_arg)
            .current_dir(&osu_dir)
            .env("WINEPREFIX", paths.prefix())
            .env("WINEDEBUG", &options.wine_debug)
            .env_remove("WINEARCH")
            .stdin(Stdio::null())
            .stdout(Stdio::from(stdout))
            .stderr(Stdio::from(stderr));
        for (k, v) in &runtime.env {
            cmd.env(k, v);
        }
        for (k, v) in &profile.wine_env {
            cmd.env(k, v);
        }
        if let Some(host) = &devserver {
            if !host.is_empty() {
                cmd.arg("-devserver").arg(host);
            }
        }
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                emit(
                    paths,
                    "spawn_failed",
                    Some(format!("attempt={attempt} {e}")),
                );
                return LaunchOutcome::PreflightFailed {
                    reason: format!("failed to spawn Wine: {e}"),
                };
            }
        };
        let launcher_pid = child.id();
        let started_at = crate::eventlog::utc_now_iso();
        emit(
            paths,
            "launch_started",
            Some(format!(
                "attempt={attempt} pid={launcher_pid} devserver={:?} launch_dir={}",
                devserver,
                launch_dir.display()
            )),
        );
        let meta = serde_json::json!({
            "attempt": attempt,
            "launcher_pid": launcher_pid,
            "started_at": started_at,
            "wine": manifest.runtime.wine,
            "wine_version": manifest.runtime.wine_version,
            "profile": profile.name,
            "devserver": devserver,
            "liveaudio_ready": false,
            "args": ["-devserver", devserver.clone().unwrap_or_default()],
        });
        let _ = std::fs::write(
            launch_dir.join("launch.json"),
            serde_json::to_string_pretty(&meta).unwrap_or_default(),
        );
        if options.detach {
            let state = SessionState {
                active: true,
                phase: "spawned".into(),
                attempt,
                started_at,
                launch_dir: launch_dir.display().to_string(),
                pids: vec![launcher_pid],
                devserver,
                outcome: Some("detached".into()),
            };
            let _ = save_session(paths, &state);
            emit(
                paths,
                "launch_detached",
                Some(format!("pid={launcher_pid}")),
            );
            return LaunchOutcome::Detached {
                pid: launcher_pid,
                launch_dir,
            };
        }

        let deadline = Instant::now() + Duration::from_secs(options.timeout_secs);
        let mut last_phase = String::new();
        let mut window_state = ClientWindowState::default();
        let mut child_status = None;
        let started = Instant::now();
        let reason_for_attempt = loop {
            std::thread::sleep(Duration::from_millis(500));
            if child_status.is_none() {
                if let Ok(Some(st)) = child.try_wait() {
                    child_status = Some(st);
                    emit(
                        paths,
                        "launcher_exited",
                        Some(format!("attempt={attempt} {st}")),
                    );
                }
            }
            let snap: SessionSnapshot = process::snapshot(&paths.prefix());
            let managed_pids: Vec<u32> = snap.processes.iter().map(|p| p.pid).collect();
            read_updater(&mut offsets, paths, attempt, &mut updater_lines);
            let probe = window::probe_windows(&paths.root);
            if let Ok(out) = &probe {
                window_state = window::classify_client_windows(out, &managed_pids);
                let phase = window_state.phase().to_owned();
                if phase != last_phase {
                    emit(
                        paths,
                        "client_phase",
                        Some(format!(
                            "attempt={attempt} phase={phase} updater={} loading={} main={} modal={} focused={}",
                            window_state.updater.len(),
                            window_state.loading.len(),
                            window_state.main_menu.len(),
                            window_state.modal.len(),
                            window_state.client_focused
                        )),
                    );
                    if window_state.modal_blocking() {
                        emit(
                            paths,
                            "client_modal_detected",
                            Some(format!(
                                "attempt={attempt} title={:?} (waiting for normal GUI acknowledgement; readiness blocked)",
                                window_state.modal.first().cloned().unwrap_or_default()
                            )),
                        );
                    }
                    last_phase = phase;
                }
            }
            if window_state.ready() && snap.osu_instances >= 1 {
                let pid = snap
                    .osu_processes()
                    .first()
                    .map(|p| p.pid)
                    .unwrap_or(launcher_pid);
                let state = SessionState {
                    active: true,
                    phase: "main_menu".into(),
                    attempt,
                    started_at: started_at.clone(),
                    launch_dir: launch_dir.display().to_string(),
                    pids: managed_pids.clone(),
                    devserver: devserver.clone(),
                    outcome: Some("ready".into()),
                };
                let _ = save_session(paths, &state);
                emit(
                    paths,
                    "client_ready",
                    Some(format!(
                        "attempt={attempt} pid={pid} main_windows={} focused={} elapsed_secs={}",
                        window_state.main_menu.len(),
                        window_state.client_focused,
                        started.elapsed().as_secs()
                    )),
                );
                return LaunchOutcome::Ready {
                    attempt,
                    pid,
                    phase: "main_menu".into(),
                    launch_dir,
                };
            }
            if snap.osu_instances == 0 {
                let grace = Duration::from_secs(6);
                if started.elapsed() >= grace {
                    let status_text = child_status
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| "no managed osu process".into());
                    let reason = format!(
                        "client exited during startup ({status_text}); last_phase={}",
                        if last_phase.is_empty() {
                            "none"
                        } else {
                            &last_phase
                        }
                    );
                    emit(
                        paths,
                        "launch_crashed",
                        Some(format!(
                            "attempt={attempt} reason={} stdout={} stderr={}",
                            reason,
                            stdout_path.display(),
                            stderr_path.display()
                        )),
                    );
                    break reason;
                }
            }
            if updater::detect_update_loop(&updater_lines, 3, 600) {
                emit(
                    paths,
                    "updater_loop_abort",
                    Some(format!("attempt={attempt}")),
                );
                break "updater re-update loop detected".to_owned();
            }
            if Instant::now() >= deadline {
                let phase = if last_phase.is_empty() {
                    "no_window".to_owned()
                } else {
                    last_phase.clone()
                };
                let reason = format!(
                    "timed out after {}s waiting for main menu (phase={phase}, modal_blocked={}, updater={}, loading={}, main={})",
                    options.timeout_secs,
                    window_state.modal_blocking(),
                    window_state.updater.len(),
                    window_state.loading.len(),
                    window_state.main_menu.len()
                );
                emit(
                    paths,
                    "launch_timeout",
                    Some(format!(
                        "attempt={attempt} phase={phase} modal_blocking={} updater_only={} loading_only={}",
                        window_state.modal_blocking(),
                        window_state.updater_only(),
                        window_state.loading_only()
                    )),
                );
                break reason;
            }
        };
        last_reason = reason_for_attempt;
        // Clean up failed attempt processes for this prefix only.
        let _ = stop_prefix(paths, Some(&runtime.wine), 3);
        let state = SessionState {
            active: false,
            phase: "failed".into(),
            attempt,
            started_at,
            launch_dir: launch_dir.display().to_string(),
            pids: Vec::new(),
            devserver: devserver.clone(),
            outcome: Some(last_reason.clone()),
        };
        let _ = save_session(paths, &state);
        if attempt < total_attempts {
            emit(
                paths,
                "launch_retry",
                Some(format!(
                    "attempt={attempt} backoff_secs={} reason={}",
                    options.backoff_secs, last_reason
                )),
            );
            std::thread::sleep(Duration::from_secs(options.backoff_secs));
        }
    }
    emit(
        paths,
        "launch_exhausted",
        Some(format!("attempts={total_attempts} reason={last_reason}")),
    );
    LaunchOutcome::Exhausted {
        attempts: total_attempts,
        reason: last_reason,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_path_maps_drive_c() {
        let prefix = Path::new("/tmp/root/prefix");
        let target = Path::new("/tmp/root/prefix/drive_c/osu!/osu!.exe");
        assert_eq!(
            windows_path_for_prefix(prefix, target).as_deref(),
            Some("C:\\osu!\\osu!.exe")
        );
        assert!(windows_path_for_prefix(prefix, Path::new("/tmp/other/osu!.exe")).is_none());
    }

    #[test]
    fn session_round_trips_and_stop_handles_empty_prefix() {
        let dir = tempfile::tempdir().unwrap();
        let paths = LabPaths::new(dir.path());
        let s = SessionState {
            active: true,
            phase: "main_menu".into(),
            attempt: 2,
            started_at: "t".into(),
            launch_dir: "/x".into(),
            pids: vec![1, 2],
            devserver: Some("localhost".into()),
            outcome: Some("ready".into()),
        };
        save_session(&paths, &s).unwrap();
        assert_eq!(load_session(&paths), s);
        let (killed, _) = stop_prefix(&paths, None, 1).unwrap();
        assert!(killed.is_empty());
        assert!(!load_session(&paths).active);
    }

    #[test]
    fn stale_repair_marker_is_removed_only_inside_osu_dir() {
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join(".require_update");
        std::fs::write(&marker, b"").unwrap();
        assert!(remove_stale_repair_marker(dir.path()));
        assert!(!marker.exists());
        assert!(!remove_stale_repair_marker(dir.path()));
    }

    #[test]
    fn default_launch_options_are_bounded() {
        let o = LaunchOptions::default();
        assert!(o.attempts >= 1 && o.attempts <= 10);
        assert!(o.timeout_secs >= 1);
        assert!(!o.allow_multiple);
        assert!(!o.detach);
    }
}
