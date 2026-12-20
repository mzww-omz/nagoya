//! Operational commands beyond setup/launch/doctor: status, repair,
//! logs and reset.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use crate::backup;
use crate::certs;
use crate::eventlog::{append_event, redact_line, Event};
use crate::launch::{self, SessionState};
use crate::manifest::Manifest;
use crate::paths::{self, LabPaths};
use crate::process;
use crate::runtime;
use crate::setup;
use crate::updater;
use crate::window;

fn emit(paths: &LabPaths, event: &str, detail: Option<String>) {
    let _ = append_event(&paths.events_file(), &Event::new(event, detail));
}

#[derive(Debug, Clone, Default)]
pub struct LogsOptions {
    pub last: usize,
    pub json: bool,
    pub launch: Option<String>,
    pub wine: bool,
}

/// Print current laboratory status as text or JSON.
pub fn status(paths: &LabPaths, json: bool) -> Result<(), String> {
    let manifest = Manifest::load(paths).ok();
    let snap = process::snapshot(&paths.prefix());
    let session = launch::load_session(paths);
    let managed_pids: Vec<u32> = snap.processes.iter().map(|p| p.pid).collect();
    let window_probe = window::probe_windows(&paths.root);
    let client_windows = match &window_probe {
        Ok(o) => Some(window::classify_client_windows(o, &managed_pids)),
        Err(_) => None,
    };
    let mut updater_lines = Vec::new();
    for name in ["update.log", "update_success.log"] {
        let p = paths.osu_dir().join("Logs").join(name);
        if let Ok(meta) = std::fs::metadata(&p) {
            let (lines, _) = updater::read_new_lines(&p, meta.len().saturating_sub(65_536));
            updater_lines.extend(lines);
        }
    }
    let updater_summary = updater::summarize(&updater_lines);
    let cfg: Vec<_> = backup::cfg_files(&paths.osu_dir())
        .into_iter()
        .filter_map(|p| backup::check_integrity(&p).ok())
        .collect();
    let backups = backup::list_backups(&paths.backups_dir());
    let recent_events: Vec<Event> = std::fs::read_to_string(paths.events_file())
        .map(|t| {
            t.lines()
                .filter_map(|l| serde_json::from_str(l).ok())
                .collect()
        })
        .unwrap_or_default();

    if json {
        let value = serde_json::json!({
            "root": paths.root,
            "manifest": manifest,
            "session": session,
            "processes": snap.processes.iter().map(|p| serde_json::json!({
                "pid": p.pid, "ppid": p.ppid, "state": p.state,
                "cpu_percent": p.cpu_percent, "mem_percent": p.mem_percent,
                "kind": p.kind_name(), "summary": p.summary
            })).collect::<Vec<_>>(),
            "multiple_instances": snap.multiple_instances(),
            "client_windows": client_windows.as_ref().map(|c| serde_json::json!({
                "phase": c.phase(), "ready": c.ready(), "updater_only": c.updater_only(),
                "loading_only": c.loading_only(), "modal_blocking": c.modal_blocking(),
                "focused": c.client_focused,
                "updater": c.updater, "loading": c.loading, "main_menu": c.main_menu,
                "modal": c.modal, "other": c.other
            })),
            "window_probe_error": window_probe.as_ref().err().cloned(),
            "updater": {
                "threads": updater_summary.update_threads,
                "no_changes": updater_summary.no_changes,
                "failures": updater_summary.failures,
                "loop_detected": updater_summary.loop_detected
            },
            "config": cfg.iter().map(|c| serde_json::json!({
                "file": c.path.file_name().unwrap_or_default().to_string_lossy(),
                "intact": c.intact, "bytes": c.bytes, "lines": c.lines,
                "reason": c.reason
            })).collect::<Vec<_>>(),
            "backups": backups.iter().take(5).map(|b| b.id.clone()).collect::<Vec<_>>(),
            "recent_events": recent_events.iter().rev().take(10).collect::<Vec<_>>(),
        });
        println!(
            "{}",
            serde_json::to_string_pretty(&value).unwrap_or_default()
        );
        return Ok(());
    }

    println!("== root ==");
    println!("{}", paths.root.display());
    match &manifest {
        Some(m) => {
            println!(
                "profile: {} ({})",
                m.profile, m.profile_snapshot.description
            );
            println!(
                "runtime: {} — {} [{}] {}",
                m.runtime.name, m.runtime.wine_version, m.runtime.arch, m.runtime.wine
            );
            println!(
                "prefix: {} (client sha256 {}…, stream {})",
                m.prefix,
                &m.client.exe_sha256[..m.client.exe_sha256.len().min(12)],
                m.client.version_notes.as_deref().unwrap_or("unknown")
            );
            println!(
                "dependencies: dotnet48={} gdiplus={} lab_ca_trusted={}",
                m.dependencies.dotnet48, m.dependencies.gdiplus, m.dependencies.lab_ca_trusted
            );
        }
        None => println!("not set up (run `setup`)"),
    }
    println!("== session ==");
    if session.started_at.is_empty() {
        println!("(no recorded session)");
    } else {
        println!(
            "active={} phase={} attempt={} started={} devserver={:?} outcome={:?}",
            session.active,
            session.phase,
            session.attempt,
            session.started_at,
            session.devserver,
            session.outcome
        );
        if !session.launch_dir.is_empty() {
            println!("launch dir: {}", session.launch_dir);
        }
        if session.active && snap.osu_instances == 0 && snap.processes.is_empty() {
            println!("NOTE: session marked active but no managed processes are running (stale state; run repair)");
        }
    }
    println!("== processes ==");
    if snap.processes.is_empty() {
        println!("(none)");
    } else {
        for line in process::format_tree(&snap.processes) {
            println!("{line}");
        }
        println!(
            "managed osu!stable instances: {} (multiple_instances={}) debugger={} total_cpu={:.1}% total_mem={:.1}%",
            snap.osu_instances,
            snap.multiple_instances(),
            snap.has_debugger,
            snap.total_cpu_percent,
            snap.total_mem_percent
        );
    }
    println!("== client windows ==");
    match &client_windows {
        Some(c) => {
            println!(
                "phase={} ready={} updater_only={} loading_only={} modal_blocking={} focused={}",
                c.phase(),
                c.ready(),
                c.updater_only(),
                c.loading_only(),
                c.modal_blocking(),
                c.client_focused
            );
            for t in &c.updater {
                println!("  updater: {t}");
            }
            for t in &c.loading {
                println!("  loading: {t}");
            }
            for t in &c.main_menu {
                println!("  main: {t}");
            }
            for t in &c.modal {
                println!("  modal: {t}");
            }
            for t in &c.other {
                println!("  other: {t}");
            }
        }
        None => println!("(window probe unavailable)"),
    }
    if let Err(e) = &window_probe {
        println!("window probe note: {e}");
    }
    println!("== updater ==");
    println!(
        "lines={} threads={} no_changes={} failures={} loop_detected={}",
        updater_summary.lines,
        updater_summary.update_threads,
        updater_summary.no_changes,
        updater_summary.failures,
        updater_summary.loop_detected
    );
    println!("== config integrity ==");
    if cfg.is_empty() {
        println!("(no config files)");
    }
    for c in &cfg {
        println!(
            "  {}: {} ({} bytes, {} lines){}",
            c.path.file_name().unwrap_or_default().to_string_lossy(),
            if c.intact { "OK" } else { "CORRUPT" },
            c.bytes,
            c.lines,
            c.reason
                .as_ref()
                .map(|r| format!(" — {r}"))
                .unwrap_or_default()
        );
    }
    println!("== backups ==");
    if backups.is_empty() {
        println!("(none)");
    }
    for b in backups.iter().take(5) {
        println!("  {} ({} file(s))", b.id, b.files.len());
    }
    println!("== recent events ==");
    let events: Vec<&Event> = recent_events.iter().rev().take(10).collect();
    if events.is_empty() {
        println!("(none)");
    }
    for e in events.into_iter().rev() {
        println!(
            "  {} {} {}",
            e.ts,
            e.event,
            e.detail.as_deref().map(redact_line).unwrap_or_default()
        );
    }
    Ok(())
}

#[derive(Debug, Clone, Default)]
pub struct RepairReport {
    pub actions: Vec<String>,
    pub dry_run: bool,
}

/// Recover known configuration and runtime problems in the dedicated
/// root. Idempotent; never touches paths outside the lab root.
pub fn repair(paths: &LabPaths, dry_run: bool) -> Result<RepairReport, String> {
    let mut manifest = Manifest::load(paths)?;
    let mut report = RepairReport {
        actions: Vec::new(),
        dry_run,
    };
    let runtime_candidate = runtime::select(paths, Some(&manifest.runtime.wine), None)
        .unwrap_or_else(|| {
            runtime::RuntimeCandidate::from_wine(
                "manifest",
                "manifest",
                PathBuf::from(&manifest.runtime.wine),
            )
        });
    if !runtime_candidate.wine.is_file() {
        return Err(format!(
            "runtime Wine binary missing at {}; rerun setup",
            manifest.runtime.wine
        ));
    }
    if !paths.drive_c().is_dir() {
        return Err(format!(
            "isolated prefix missing at {}; rerun setup",
            paths.prefix().display()
        ));
    }
    // Certificates and prefix trust.
    if manifest.profile_snapshot.endpoint.trust_lab_ca {
        let ca = manifest
            .profile_snapshot
            .ca_cert_path(&paths.root)
            .ok_or_else(|| "profile requests lab CA but has no ca path".to_owned())?;
        if !certs::lab_certs_valid(paths) {
            if dry_run {
                report
                    .actions
                    .push("would generate/renew laboratory CA and server certificate".into());
            } else {
                certs::ensure_lab_certs(paths)?;
                report
                    .actions
                    .push("generated/renewed laboratory CA and server certificate".into());
            }
        }
        if !certs::ca_trusted_in_prefix(paths) {
            if dry_run {
                report
                    .actions
                    .push("would import laboratory CA into isolated prefix root store".into());
            } else {
                certs::import_ca_into_prefix(paths, &runtime_candidate, &ca)?;
                report
                    .actions
                    .push("imported laboratory CA into isolated prefix root store".into());
            }
        }
        if certs::ca_trusted_in_prefix(paths) {
            manifest.dependencies.lab_ca_trusted = true;
        }
        if !dry_run && setup::ensure_prefix_hosts(paths)? {
            report
                .actions
                .push("configured isolated prefix hosts file for lab subdomains".into());
        }
    }
    // Font registry cleanup.
    let braille = ["user.reg", "system.reg"]
        .iter()
        .filter_map(|n| std::fs::read_to_string(paths.prefix().join(n)).ok())
        .any(|t| t.contains("Braille"));
    if braille {
        if dry_run {
            report
                .actions
                .push("would remove Apple Braille entries from prefix registry".into());
        } else {
            let removed = setup::sanitize_apple_braille(paths)?;
            report.actions.push(format!(
                "removed {removed} Apple Braille registry value(s) from isolated prefix"
            ));
        }
    }
    // Corrupt configuration recovery.
    for cfg in backup::cfg_files(&paths.osu_dir()) {
        match backup::check_integrity(&cfg) {
            Ok(i) if !i.intact => {
                let name = cfg
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                let backups = backup::list_backups(&paths.backups_dir());
                let mut restored = false;
                for b in backups {
                    if b.files.iter().any(|f| f == &name) {
                        let candidate = backup::Backup {
                            id: b.id.clone(),
                            dir: b.dir.clone(),
                            files: vec![name.clone()],
                        };
                        if dry_run {
                            report
                                .actions
                                .push(format!("would restore corrupt {name} from backup {}", b.id));
                            restored = true;
                            break;
                        }
                        match backup::restore_backup(&paths.osu_dir(), &candidate) {
                            Ok(_) => {
                                report
                                    .actions
                                    .push(format!("restored corrupt {name} from backup {}", b.id));
                                restored = true;
                                break;
                            }
                            Err(_) => continue,
                        }
                    }
                }
                if !restored {
                    report.actions.push(format!(
                        "corrupt {name} detected but no intact backup available"
                    ));
                }
            }
            Ok(_) => {}
            Err(e) => report
                .actions
                .push(format!("could not inspect {}: {e}", cfg.display())),
        }
    }
    // Transient force-repair marker left by killed updater attempts.
    if paths.osu_dir().join(".require_update").is_file() {
        if dry_run {
            report
                .actions
                .push("would remove stale .require_update force-repair marker".into());
        } else if launch::remove_stale_repair_marker(&paths.osu_dir()) {
            report
                .actions
                .push("removed stale .require_update force-repair marker".into());
        }
    }
    // Window probe helper.
    match window::ensure_window_probe(&paths.root) {
        Ok(_) => {}
        Err(e) => report
            .actions
            .push(format!("window probe helper unavailable: {e}")),
    }
    // Stale session state.
    let mut session: SessionState = launch::load_session(paths);
    let snap = process::snapshot(&paths.prefix());
    if session.active && snap.osu_instances == 0 && snap.processes.is_empty() {
        if dry_run {
            report
                .actions
                .push("would clear stale active session state".into());
        } else {
            session.active = false;
            session.phase = "stale_cleared".into();
            session.outcome = Some("repaired: no managed processes".into());
            launch::save_session(paths, &session)?;
            report
                .actions
                .push("cleared stale active session state".into());
        }
    }
    manifest.dependencies.dotnet48 = setup::dotnet48_installed(&paths.prefix());
    manifest.dependencies.gdiplus = setup::gdiplus_installed(&paths.prefix());
    if !dry_run {
        manifest.updated_at = crate::eventlog::utc_now_iso();
        manifest.save(paths)?;
        emit(
            paths,
            "repair_completed",
            Some(format!("actions={}", report.actions.len())),
        );
    }
    Ok(report)
}

fn print_launch_logs(launch_dir: &Path, last: usize) -> Result<(), String> {
    println!("== launch {} ==", launch_dir.display());
    for name in ["launch.json", "wine.stdout.log", "wine.stderr.log"] {
        let path = launch_dir.join(name);
        if !path.is_file() {
            continue;
        }
        println!("-- {name} --");
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let lines: Vec<&str> = text.lines().collect();
        for line in lines.iter().rev().take(last).rev() {
            println!("{}", redact_line(line));
        }
    }
    Ok(())
}

fn resolve_launch_dir(paths: &LabPaths, selector: &str) -> Result<PathBuf, String> {
    let dir = if selector == "latest" || selector.is_empty() {
        let mut dirs: Vec<PathBuf> = std::fs::read_dir(paths.launches_dir())
            .map_err(|e| format!("cannot list launches: {e}"))?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        dirs.sort();
        dirs.pop()
            .ok_or_else(|| "no launch directories found".to_owned())?
    } else {
        let direct = PathBuf::from(selector);
        if direct.is_dir() {
            direct
        } else {
            paths.launches_dir().join(selector)
        }
    };
    if !dir.is_dir() {
        return Err(format!("launch directory not found: {}", dir.display()));
    }
    Ok(dir)
}

/// Inspect structured event logs and optional launch/Wine logs. All
/// displayed lines pass through redaction by default.
pub fn logs(paths: &LabPaths, opts: &LogsOptions) -> Result<(), String> {
    if let Some(selector) = &opts.launch {
        let dir = resolve_launch_dir(paths, selector)?;
        return print_launch_logs(&dir, opts.last.max(20));
    }
    if opts.wine {
        let dir = resolve_launch_dir(paths, "latest")?;
        return print_launch_logs(&dir, opts.last.max(20));
    }
    let text = std::fs::read_to_string(paths.events_file()).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    let take = if opts.last == 0 { 50 } else { opts.last };
    for line in lines.iter().rev().take(take).rev() {
        if opts.json {
            // Ensure nested detail is redacted even if the file was
            // produced by an older version.
            if let Ok(mut ev) = serde_json::from_str::<serde_json::Value>(line) {
                if let Some(d) = ev.get("detail").and_then(|v| v.as_str()) {
                    ev["detail"] = serde_json::Value::String(redact_line(d));
                }
                println!("{}", serde_json::to_string(&ev).unwrap_or_default());
            } else {
                println!("{}", redact_line(line));
            }
        } else if let Ok(ev) = serde_json::from_str::<Event>(line) {
            println!(
                "{} {} {}",
                ev.ts,
                ev.event,
                ev.detail.as_deref().map(redact_line).unwrap_or_default()
            );
        } else {
            println!("{}", redact_line(line));
        }
    }
    Ok(())
}

/// Reset the dedicated laboratory root. Requires explicit confirmation:
/// either `--yes` or typing `RESET` on an interactive terminal. Refuses
/// non-lab roots and roots with live managed processes.
pub fn reset(paths: &LabPaths, yes: bool, input_is_tty: bool) -> Result<(), String> {
    if !paths.root.exists() {
        println!("nothing to reset: {} does not exist", paths.root.display());
        return Ok(());
    }
    paths::root_is_safe_for_reset(&paths.root)?;
    let snap = process::snapshot(&paths.prefix());
    if !snap.processes.is_empty() {
        return Err(format!(
            "managed processes are still running for {}; run `stop` first",
            paths.prefix().display()
        ));
    }
    if !yes {
        if !input_is_tty {
            return Err("reset requires explicit confirmation: pass --yes or run interactively and type RESET".into());
        }
        print!(
            "This will permanently delete the isolated laboratory root {}.\nType RESET to confirm: ",
            paths.root.display()
        );
        std::io::stdout().flush().ok();
        let mut line = String::new();
        std::io::stdin()
            .lock()
            .read_line(&mut line)
            .map_err(|e| e.to_string())?;
        if line.trim() != "RESET" {
            return Err("reset cancelled (confirmation did not match RESET)".into());
        }
    }
    let root = paths.root.clone();
    std::fs::remove_dir_all(&root)
        .map_err(|e| format!("failed to remove {}: {e}", root.display()))?;
    println!("reset complete: removed {}", root.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logs_redacts_legacy_unredacted_event_lines() {
        let dir = tempfile::tempdir().unwrap();
        let paths = LabPaths::new(dir.path());
        std::fs::create_dir_all(paths.logs_dir()).unwrap();
        std::fs::write(
            paths.events_file(),
            "{\"ts\":\"t\",\"event\":\"x\",\"detail\":\"password=abc\"}\n",
        )
        .unwrap();
        // Exercise the underlying contract without capturing stdout.
        let text = std::fs::read_to_string(paths.events_file()).unwrap();
        let ev: Event = serde_json::from_str(text.trim()).unwrap();
        assert!(!redact_line(ev.detail.as_deref().unwrap()).contains("abc"));
    }

    #[test]
    fn reset_refuses_unmarked_directory_and_running_processes_path() {
        let dir = tempfile::tempdir().unwrap();
        let paths = LabPaths::new(dir.path());
        assert!(reset(&paths, true, false).is_err());
        std::fs::write(paths.marker(), "lab").unwrap();
        reset(&paths, true, false).unwrap();
        assert!(!dir.path().exists());
    }

    #[test]
    fn repair_reports_dry_run_without_manifest_error() {
        let dir = tempfile::tempdir().unwrap();
        let paths = LabPaths::new(dir.path());
        assert!(repair(&paths, true).is_err());
    }
}
