//! Safe, reproducible launch orchestration.
//!
//! Pipeline (each step logged as a structured event):
//!
//! ```text
//! preflight → stale cleanup → config backup (+integrity/auto-restore)
//! → attempts loop { spawn → danger window → survival check
//! → updater monitoring } → optional watch
//! ```
//!
//! Lessons encoded here (client lab, 2026-12-19):
//! - ~50% of Wine launches die inside the first ~45 s with a CLR
//!   fatal error (80131506); retrying past this "danger window" is
//!   the standard recovery.
//! - Stale processes keep DLLs mapped and send the updater into
//!   re-update loops; they are cleaned by exact name before launch.
//! - Killed instances truncate `osu!.cfg`; configs are backed up
//!   before every launch and corrupt configs are restored.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use crate::backup;
use crate::eventlog::{Event, EventLog};
use crate::paths::Install;
use crate::procfs;
use crate::updater;

/// Launch configuration.
#[derive(Debug, Clone)]
pub struct LaunchOptions {
    pub prefix: PathBuf,
    pub osu_dir_override: Option<PathBuf>,
    pub wine_override: Option<PathBuf>,
    /// `-devserver <host>` argument (the client's own documented
    /// development connection mechanism).
    pub devserver: Option<String>,
    /// Maximum launch attempts (danger-window retry).
    pub attempts: u32,
    /// Seconds to wait before declaring a launch survived.
    pub danger_window_secs: u64,
    /// Backoff between attempts.
    pub backoff_secs: u64,
    /// Monitor updater logs and the child for this many seconds
    /// after survival (0 = return immediately after survival).
    pub watch_secs: u64,
    /// Restore a corrupt cfg from the latest intact backup
    /// automatically.
    pub auto_restore: bool,
    /// Backup retention count.
    pub keep_backups: usize,
    /// Print the plan without executing anything.
    pub dry_run: bool,
}

impl Default for LaunchOptions {
    fn default() -> Self {
        Self {
            prefix: PathBuf::from("."),
            osu_dir_override: None,
            wine_override: None,
            devserver: None,
            attempts: 8,
            danger_window_secs: 45,
            backoff_secs: 5,
            watch_secs: 0,
            auto_restore: true,
            keep_backups: 10,
            dry_run: false,
        }
    }
}

/// Outcome of a launch run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaunchOutcome {
    /// A launch survived the danger window.
    Survived { attempt: u32, pid: u32 },
    /// All attempts crashed inside the danger window.
    Exhausted { attempts: u32 },
    /// Preflight failed; nothing was launched.
    PreflightFailed { reason: String },
}

/// A single preflight check result (shared with `status`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub name: &'static str,
    pub ok: bool,
    pub detail: String,
}

/// Run the preflight checks without side effects.
pub fn preflight(options: &LaunchOptions) -> (Option<Install>, Vec<Check>) {
    let mut checks = Vec::new();

    let wine = crate::paths::resolve_wine(options.wine_override.as_deref());
    match &wine {
        Some(w) if w.is_file() => checks.push(Check {
            name: "wine",
            ok: true,
            detail: format!(
                "{} ({})",
                w.display(),
                crate::paths::wine_version(w).unwrap_or_else(|| "version unknown".to_owned())
            ),
        }),
        Some(w) => checks.push(Check {
            name: "wine",
            ok: false,
            detail: format!("{} not found", w.display()),
        }),
        None => checks.push(Check {
            name: "wine",
            ok: false,
            detail: "no wine binary found (set WINE_BIN or --wine)".to_owned(),
        }),
    }

    let prefix_ok = Install::prefix_looks_valid(&options.prefix);
    checks.push(Check {
        name: "prefix",
        ok: prefix_ok,
        detail: format!(
            "{} (drive_c present: {prefix_ok})",
            options.prefix.display()
        ),
    });

    let osu_dir = Install::locate_osu_dir(&options.prefix, options.osu_dir_override.as_deref());
    match &osu_dir {
        Some(dir) => {
            let exe = dir.join("osu!.exe");
            checks.push(Check {
                name: "osu_dir",
                ok: exe.is_file(),
                detail: format!("{} (osu!.exe present: {})", dir.display(), exe.is_file()),
            });
        }
        None => checks.push(Check {
            name: "osu_dir",
            ok: false,
            detail: "no osu! directory found under drive_c/users/*/AppData/Local/osu!".to_owned(),
        }),
    }

    let install = match (wine, osu_dir) {
        (Some(wine), Some(osu_dir)) if prefix_ok => Some(Install {
            // Wine rejects a relative WINEPREFIX; canonicalize.
            prefix: crate::paths::absolutize(&options.prefix),
            osu_dir: crate::paths::absolutize(&osu_dir),
            wine: crate::paths::absolutize(&wine),
        }),
        _ => None,
    };
    (install, checks)
}

/// Execute the full launch pipeline.
pub fn launch(options: &LaunchOptions, log: &mut EventLog) -> LaunchOutcome {
    let (install, checks) = preflight(options);
    for check in &checks {
        log.record(
            &Event::new(if check.ok {
                "preflight_ok"
            } else {
                "preflight_failed"
            })
            .detail(format!("{}: {}", check.name, check.detail)),
        );
    }
    let Some(install) = install else {
        let reason = checks
            .iter()
            .filter(|c| !c.ok)
            .map(|c| format!("{}: {}", c.name, c.detail))
            .collect::<Vec<_>>()
            .join("; ");
        log.record(&Event::new("launch_aborted").detail("preflight failed"));
        return LaunchOutcome::PreflightFailed { reason };
    };

    if options.dry_run {
        log.record(&Event::new("dry_run").detail("plan printed; nothing executed"));
        print_plan(options, &install);
        return LaunchOutcome::Survived { attempt: 0, pid: 0 };
    }

    // Stale process cleanup (exact names only).
    let stale = procfs::find_processes(procfs::STALE_PROCESS_NAMES);
    for proc in &stale {
        log.record(
            &Event::new("stale_process_found")
                .pid(proc.pid)
                .detail(&proc.name),
        );
    }
    if !stale.is_empty() {
        let pids: Vec<u32> = stale.iter().map(|p| p.pid).collect();
        let (killed, errors) = procfs::kill_pids(&pids);
        for pid in killed {
            log.record(&Event::new("stale_process_killed").pid(pid));
        }
        for (pid, err) in errors {
            log.record(&Event::new("stale_process_kill_failed").pid(pid).detail(err));
        }
        // Give wineserver a moment to release mapped DLLs.
        std::thread::sleep(Duration::from_secs(2));
    }

    // Config backup + integrity.
    let backups_root = install.backups_dir();
    let id = backup::backup_id_now();
    match backup::create_backup(&install.osu_dir, &backups_root, &id) {
        Ok(b) => {
            log.record(
                &Event::new("backup_created")
                    .path(&b.dir)
                    .detail(format!("files={}", b.files.len())),
            );
            if let Ok(removed) = backup::prune_backups(&backups_root, options.keep_backups) {
                for rid in removed {
                    log.record(&Event::new("backup_pruned").detail(rid));
                }
            }
        }
        Err(e) => log.record(&Event::new("backup_failed").detail(e.to_string())),
    }
    for cfg in backup::cfg_files(&install.osu_dir) {
        match backup::check_integrity(&cfg) {
            Ok(integrity) if !integrity.intact => {
                log.record(
                    &Event::new("cfg_integrity_failed")
                        .path(&cfg)
                        .detail(integrity.reason.unwrap_or_default()),
                );
                if options.auto_restore {
                    try_auto_restore(&install, &cfg, log);
                }
            }
            Ok(_) => log.record(&Event::new("cfg_integrity_ok").path(&cfg)),
            Err(e) => log.record(
                &Event::new("cfg_integrity_unknown")
                    .path(&cfg)
                    .detail(e.to_string()),
            ),
        }
    }

    // Attempts loop.
    let mut session_update_lines: Vec<updater::UpdateLogLine> = Vec::new();
    for attempt in 1..=options.attempts {
        let offsets = updater_offsets(&install);
        let mut child = match spawn_client(&install, options, log, attempt) {
            Ok(child) => child,
            Err(e) => {
                log.record(
                    &Event::new("spawn_failed")
                        .attempt(attempt)
                        .detail(e.to_string()),
                );
                return LaunchOutcome::PreflightFailed {
                    reason: format!("spawn failed: {e}"),
                };
            }
        };

        // Danger window: poll for early exit.
        let deadline = Instant::now() + Duration::from_secs(options.danger_window_secs);
        let mut early_exit = None;
        while Instant::now() < deadline {
            std::thread::sleep(Duration::from_secs(1));
            match child.try_wait() {
                Ok(Some(status)) => {
                    early_exit = Some(status);
                    break;
                }
                Ok(None) => {}
                Err(e) => {
                    log.record(
                        &Event::new("wait_failed")
                            .attempt(attempt)
                            .detail(e.to_string()),
                    );
                    break;
                }
            }
        }

        match early_exit {
            Some(status) => {
                log.record(
                    &Event::new("launch_crashed")
                        .attempt(attempt)
                        .pid(child.id())
                        .detail(describe_status(status)),
                );
                collect_updater_events(&offsets, &mut session_update_lines, log, attempt);
                if attempt < options.attempts {
                    std::thread::sleep(Duration::from_secs(options.backoff_secs));
                }
                continue;
            }
            None => {
                let pid = child.id();
                log.record(&Event::new("launch_survived").attempt(attempt).pid(pid));
                probe_window(log, attempt);
                collect_updater_events(&offsets, &mut session_update_lines, log, attempt);

                if options.watch_secs > 0 {
                    watch_child(
                        &install,
                        &mut child,
                        options,
                        log,
                        attempt,
                        &mut session_update_lines,
                    );
                }
                return LaunchOutcome::Survived { attempt, pid };
            }
        }
    }

    log.record(&Event::new("launch_exhausted").detail(format!("attempts={}", options.attempts)));
    LaunchOutcome::Exhausted {
        attempts: options.attempts,
    }
}

fn describe_status(status: std::process::ExitStatus) -> String {
    match status.code() {
        Some(code) => format!("exit={code}"),
        None => "terminated by signal".to_owned(),
    }
}

fn spawn_client(
    install: &Install,
    options: &LaunchOptions,
    log: &mut EventLog,
    attempt: u32,
) -> std::io::Result<Child> {
    let tool_dir = install.tool_dir();
    std::fs::create_dir_all(&tool_dir)?;
    let output = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(tool_dir.join("wine-output.log"))?;
    let stderr = output.try_clone()?;

    let mut cmd = Command::new(&install.wine);
    cmd.arg(install.osu_dir.join("osu!.exe"))
        .current_dir(&install.osu_dir)
        .env("WINEPREFIX", &install.prefix)
        .env("WINEARCH", "win32")
        .stdout(Stdio::from(output))
        .stderr(Stdio::from(stderr));
    if let Some(host) = &options.devserver {
        cmd.arg("-devserver").arg(host);
    }
    // DISPLAY and the rest of the environment are inherited.
    let child = cmd.spawn()?;
    log.record(
        &Event::new("launch_started")
            .attempt(attempt)
            .pid(child.id())
            .detail(match &options.devserver {
                Some(host) => format!("devserver={host}"),
                None => "no devserver".to_owned(),
            }),
    );
    Ok(child)
}

/// Best-effort main-window probe via `xdotool` (when available).
/// Records the method used; absence of xdotool is not an error.
fn probe_window(log: &mut EventLog, attempt: u32) {
    if std::env::var("DISPLAY").is_err() {
        log.record(
            &Event::new("window_probe_skipped")
                .attempt(attempt)
                .detail("no DISPLAY"),
        );
        return;
    }
    let result = Command::new("xdotool")
        .args(["search", "--name", "^osu!$"])
        .output();
    match result {
        Ok(output) if output.status.success() => {
            let windows = String::from_utf8_lossy(&output.stdout);
            let count = windows.lines().count();
            log.record(
                &Event::new("window_probe")
                    .attempt(attempt)
                    .detail(format!("xdotool windows={count}")),
            );
        }
        Ok(_) => log.record(
            &Event::new("window_probe")
                .attempt(attempt)
                .detail("no match"),
        ),
        Err(_) => log.record(
            &Event::new("window_probe_skipped")
                .attempt(attempt)
                .detail("no xdotool"),
        ),
    }
}

/// Byte offsets of the updater logs before a launch attempt.
fn updater_offsets(install: &Install) -> Vec<(PathBuf, u64)> {
    ["update.log", "update_success.log"]
        .iter()
        .map(|name| {
            let path = install.logs_dir().join(name);
            let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            (path, size)
        })
        .collect()
}

/// Read updater log lines written since the offsets, classify them,
/// emit events, and check for re-update loops.
fn collect_updater_events(
    offsets: &[(PathBuf, u64)],
    session_lines: &mut Vec<updater::UpdateLogLine>,
    log: &mut EventLog,
    attempt: u32,
) {
    for (path, offset) in offsets {
        let (lines, _) = updater::read_new_lines(path, *offset);
        for line in &lines {
            let class = updater::classify(&line.message);
            log.record(
                &Event::new("updater_event")
                    .attempt(attempt)
                    .detail(format!("{class:?}: {}", line.message)),
            );
        }
        session_lines.extend(lines);
    }
    if updater::detect_update_loop(session_lines, 3, 600) {
        log.record(
            &Event::new("updater_loop_detected")
                .attempt(attempt)
                .detail(">=3 update threads within 600s; stale DLL mapping suspected"),
        );
    }
}

/// Monitor the child and updater logs for `watch_secs` after survival.
fn watch_child(
    install: &Install,
    child: &mut Child,
    options: &LaunchOptions,
    log: &mut EventLog,
    attempt: u32,
    session_lines: &mut Vec<updater::UpdateLogLine>,
) {
    let deadline = Instant::now() + Duration::from_secs(options.watch_secs);
    let mut offsets = updater_offsets(install);
    while Instant::now() < deadline {
        std::thread::sleep(Duration::from_secs(5));
        match child.try_wait() {
            Ok(Some(status)) => {
                log.record(
                    &Event::new("client_exited")
                        .attempt(attempt)
                        .pid(child.id())
                        .detail(describe_status(status)),
                );
                return;
            }
            Ok(None) => {}
            Err(e) => {
                log.record(
                    &Event::new("wait_failed")
                        .attempt(attempt)
                        .detail(e.to_string()),
                );
                return;
            }
        }
        for (path, offset) in offsets.iter_mut() {
            let (lines, new_offset) = updater::read_new_lines(path, *offset);
            *offset = new_offset;
            for line in &lines {
                let class = updater::classify(&line.message);
                log.record(
                    &Event::new("updater_event")
                        .attempt(attempt)
                        .detail(format!("{class:?}: {}", line.message)),
                );
            }
            session_lines.extend(lines);
        }
        if updater::detect_update_loop(session_lines, 3, 600) {
            log.record(&Event::new("updater_loop_detected").attempt(attempt));
        }
    }
    log.record(&Event::new("watch_complete").attempt(attempt));
}

/// Restore the latest intact backup over a corrupt cfg.
fn try_auto_restore(install: &Install, cfg: &Path, log: &mut EventLog) {
    let backups = backup::list_backups(&install.backups_dir());
    for b in backups {
        match backup::restore_backup(&install.osu_dir, &b) {
            Ok(restored) => {
                log.record(&Event::new("cfg_restored").path(cfg).detail(format!(
                    "from backup {} files={}",
                    b.id,
                    restored.len()
                )));
                return;
            }
            Err(e) => {
                log.record(&Event::new("cfg_restore_failed").detail(format!("{}: {e}", b.id)));
            }
        }
    }
    log.record(&Event::new("cfg_restore_unavailable").path(cfg));
}

fn print_plan(options: &LaunchOptions, install: &Install) {
    println!("dry run — planned launch:");
    println!("  wine:        {}", install.wine.display());
    println!("  prefix:      {}", install.prefix.display());
    println!("  osu dir:     {}", install.osu_dir.display());
    println!(
        "  attempts:    {} (danger window {}s)",
        options.attempts, options.danger_window_secs
    );
    println!(
        "  devserver:   {}",
        options.devserver.as_deref().unwrap_or("(none)")
    );
    println!("  side effects: none (dry run)");
}
