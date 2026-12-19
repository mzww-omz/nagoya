//! `osu-stable-opener` — safe, reproducible osu!stable launcher for
//! Wine-based interoperability testing.
//!
//! Part of the Nagoya client laboratory tooling. Encodes the
//! operational lessons from actual-client testing (see
//! `docs/verification/actual-client-report.md`):
//!
//! - Wine prefix and runtime management (detection, validation,
//!   opt-in initialization — prefix creation can deadlock on some
//!   kernels, so it is never implicit).
//! - Stale process detection and cleanup by **exact name** via
//!   `/proc` (pattern kills match the invoking shell).
//! - Configuration backup and recovery (killed instances truncate
//!   `osu!.cfg`, causing updater re-update loops).
//! - Updater monitoring with re-update loop detection.
//! - Launch diagnostics with structured JSON-lines logging that
//!   never records file contents or credentials.
//! - Safe, reproducible startup: preflight checks, danger-window
//!   retry, dry-run mode, no global system changes.

mod backup;
mod eventlog;
mod launch;
mod paths;
mod procfs;
mod updater;

use std::path::PathBuf;

use clap::{Parser, Subcommand};

use eventlog::EventLog;
use launch::{LaunchOptions, LaunchOutcome};

#[derive(Parser)]
#[command(
    name = "osu-stable-opener",
    about = "Safe, reproducible osu!stable launcher for Wine interoperability testing",
    version
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Preflight checks, stale cleanup, config backup, then launch
    /// with danger-window retry and updater monitoring.
    Launch {
        /// Wine prefix root (contains drive_c).
        #[arg(long, env = "OSU_PREFIX")]
        prefix: PathBuf,
        /// Override the osu! directory (default: located in prefix).
        #[arg(long)]
        osu_dir: Option<PathBuf>,
        /// Wine binary (default: WINE_BIN env, known paths, PATH).
        #[arg(long, env = "WINE_BIN")]
        wine: Option<PathBuf>,
        /// Pass `-devserver <host>` to the client (its own documented
        /// development connection mechanism).
        #[arg(long)]
        devserver: Option<String>,
        /// Maximum launch attempts.
        #[arg(long, default_value_t = 8)]
        attempts: u32,
        /// Seconds before a launch is declared survived.
        #[arg(long, default_value_t = 45)]
        danger_window_secs: u64,
        /// Backoff seconds between attempts.
        #[arg(long, default_value_t = 5)]
        backoff_secs: u64,
        /// Monitor updater logs and the child for N seconds after
        /// survival (0 = return immediately).
        #[arg(long, default_value_t = 0)]
        watch_secs: u64,
        /// Do not auto-restore corrupt configs from backups.
        #[arg(long)]
        no_auto_restore: bool,
        /// Backup retention count.
        #[arg(long, default_value_t = 10)]
        keep_backups: usize,
        /// Event log path (default: <tool dir>/events.jsonl).
        #[arg(long)]
        log: Option<PathBuf>,
        /// Print the plan without executing anything.
        #[arg(long)]
        dry_run: bool,
    },
    /// Diagnostics: runtime, prefix, stale processes, config
    /// integrity, backups, updater state, recent events.
    Status {
        #[arg(long, env = "OSU_PREFIX")]
        prefix: PathBuf,
        #[arg(long)]
        osu_dir: Option<PathBuf>,
        #[arg(long, env = "WINE_BIN")]
        wine: Option<PathBuf>,
        /// Event log to tail (default: <tool dir>/events.jsonl).
        #[arg(long)]
        log: Option<PathBuf>,
    },
    /// Kill stale osu!/wineserver processes (exact names only).
    Clean {
        #[arg(long, env = "OSU_PREFIX")]
        prefix: PathBuf,
        /// Print what would be killed without killing.
        #[arg(long)]
        dry_run: bool,
    },
    /// Snapshot the osu! configuration files now.
    Backup {
        #[arg(long, env = "OSU_PREFIX")]
        prefix: PathBuf,
        #[arg(long)]
        osu_dir: Option<PathBuf>,
        /// Retention count after creating the backup.
        #[arg(long, default_value_t = 10)]
        keep: usize,
    },
    /// Restore configuration files from a backup.
    Restore {
        #[arg(long, env = "OSU_PREFIX")]
        prefix: PathBuf,
        #[arg(long)]
        osu_dir: Option<PathBuf>,
        /// Backup id, or "latest" (default).
        #[arg(long, default_value = "latest")]
        backup: String,
    },
}

fn main() {
    let cli = Cli::parse();
    let outcome = match &cli.command {
        Commands::Launch {
            prefix,
            osu_dir,
            wine,
            devserver,
            attempts,
            danger_window_secs,
            backoff_secs,
            watch_secs,
            no_auto_restore,
            keep_backups,
            log,
            dry_run,
        } => {
            let options = LaunchOptions {
                prefix: prefix.clone(),
                osu_dir_override: osu_dir.clone(),
                wine_override: wine.clone(),
                devserver: devserver.clone(),
                attempts: *attempts,
                danger_window_secs: *danger_window_secs,
                backoff_secs: *backoff_secs,
                watch_secs: *watch_secs,
                auto_restore: !no_auto_restore,
                keep_backups: *keep_backups,
                dry_run: *dry_run,
            };
            let log_path = log
                .clone()
                .unwrap_or_else(|| default_tool_log(prefix, osu_dir.as_deref()));
            let mut event_log = if *dry_run {
                EventLog::stderr_only()
            } else {
                match EventLog::create(&log_path, true) {
                    Ok(l) => l,
                    Err(e) => {
                        eprintln!("cannot create event log {}: {e}", log_path.display());
                        std::process::exit(2);
                    }
                }
            };
            let outcome = launch::launch(&options, &mut event_log);
            if !dry_run {
                eprintln!("event log: {}", log_path.display());
            }
            print_outcome(&outcome);
            outcome
        }
        Commands::Status {
            prefix,
            osu_dir,
            wine,
            log,
        } => {
            print_status(prefix, osu_dir.as_deref(), wine.as_deref(), log.as_deref());
            return;
        }
        Commands::Clean { prefix: _, dry_run } => {
            let stale = procfs::find_processes(procfs::STALE_PROCESS_NAMES);
            if stale.is_empty() {
                println!("no stale processes found");
                return;
            }
            for p in &stale {
                println!("stale: pid={} name={}", p.pid, p.name);
            }
            if *dry_run {
                println!("dry run: nothing killed");
                return;
            }
            let pids: Vec<u32> = stale.iter().map(|p| p.pid).collect();
            let (killed, errors) = procfs::kill_pids(&pids);
            println!("killed {} process(es)", killed.len());
            for (pid, err) in errors {
                eprintln!("failed to kill {pid}: {err}");
            }
            return;
        }
        Commands::Backup {
            prefix,
            osu_dir,
            keep,
        } => {
            let Some(install) = resolve_install(prefix, osu_dir.as_deref(), None) else {
                eprintln!("cannot resolve installation (prefix or osu! dir missing)");
                std::process::exit(2);
            };
            let id = backup::backup_id_now();
            match backup::create_backup(&install.osu_dir, &install.backups_dir(), &id) {
                Ok(b) => {
                    println!("backup {} created: {} file(s)", b.id, b.files.len());
                    if let Ok(removed) = backup::prune_backups(&install.backups_dir(), *keep) {
                        for rid in removed {
                            println!("pruned old backup {rid}");
                        }
                    }
                }
                Err(e) => {
                    eprintln!("backup failed: {e}");
                    std::process::exit(1);
                }
            }
            return;
        }
        Commands::Restore {
            prefix,
            osu_dir,
            backup: which,
        } => {
            let Some(install) = resolve_install(prefix, osu_dir.as_deref(), None) else {
                eprintln!("cannot resolve installation (prefix or osu! dir missing)");
                std::process::exit(2);
            };
            let backups = backup::list_backups(&install.backups_dir());
            let selected = if which == "latest" {
                backups.first().cloned()
            } else {
                backups.iter().find(|b| b.id == *which).cloned()
            };
            match selected {
                Some(b) => match backup::restore_backup(&install.osu_dir, &b) {
                    Ok(restored) => {
                        println!("restored {} file(s) from backup {}", restored.len(), b.id);
                    }
                    Err(e) => {
                        eprintln!("restore failed: {e}");
                        std::process::exit(1);
                    }
                },
                None => {
                    eprintln!(
                        "no matching backup found in {}",
                        install.backups_dir().display()
                    );
                    std::process::exit(1);
                }
            }
            return;
        }
    };

    match outcome {
        LaunchOutcome::Survived { attempt, pid } => {
            if attempt > 0 {
                println!("launch survived (attempt {attempt}, pid {pid})");
            }
        }
        LaunchOutcome::Exhausted { attempts } => {
            eprintln!("all {attempts} attempts crashed inside the danger window");
            std::process::exit(1);
        }
        LaunchOutcome::PreflightFailed { reason } => {
            eprintln!("preflight failed: {reason}");
            std::process::exit(2);
        }
    }
}

fn print_outcome(outcome: &LaunchOutcome) {
    match outcome {
        LaunchOutcome::Survived { attempt, pid } if *attempt > 0 => {
            eprintln!("outcome: survived attempt {attempt} (pid {pid})");
        }
        LaunchOutcome::Survived { .. } => eprintln!("outcome: dry run"),
        LaunchOutcome::Exhausted { attempts } => {
            eprintln!("outcome: exhausted after {attempts} attempts")
        }
        LaunchOutcome::PreflightFailed { reason } => {
            eprintln!("outcome: preflight failed: {reason}")
        }
    }
}

fn default_tool_log(prefix: &std::path::Path, osu_dir: Option<&std::path::Path>) -> PathBuf {
    match paths::Install::locate_osu_dir(prefix, osu_dir) {
        Some(dir) => dir
            .parent()
            .map(|p| p.join("osu-stable-opener").join("events.jsonl"))
            .unwrap_or_else(|| dir.join("events.jsonl")),
        None => prefix.join("osu-stable-opener-events.jsonl"),
    }
}

fn resolve_install(
    prefix: &std::path::Path,
    osu_dir: Option<&std::path::Path>,
    wine: Option<&std::path::Path>,
) -> Option<paths::Install> {
    let osu = paths::Install::locate_osu_dir(prefix, osu_dir)?;
    let wine = paths::resolve_wine(wine)?;
    Some(paths::Install {
        prefix: paths::absolutize(prefix),
        osu_dir: paths::absolutize(&osu),
        wine: paths::absolutize(&wine),
    })
}

fn print_status(
    prefix: &std::path::Path,
    osu_dir: Option<&std::path::Path>,
    wine: Option<&std::path::Path>,
    log: Option<&std::path::Path>,
) {
    println!("== runtime ==");
    match paths::resolve_wine(wine) {
        Some(w) => println!(
            "wine: {} ({})",
            w.display(),
            paths::wine_version(&w).unwrap_or_else(|| "version unknown".to_owned())
        ),
        None => println!("wine: NOT FOUND (set WINE_BIN or --wine)"),
    }
    println!(
        "prefix: {} (valid: {})",
        prefix.display(),
        paths::Install::prefix_looks_valid(prefix)
    );

    println!("== installation ==");
    match paths::Install::locate_osu_dir(prefix, osu_dir) {
        Some(dir) => {
            println!("osu dir: {}", dir.display());
            println!("osu!.exe present: {}", dir.join("osu!.exe").is_file());
            println!("== config integrity ==");
            for cfg in backup::cfg_files(&dir) {
                match backup::check_integrity(&cfg) {
                    Ok(i) => println!(
                        "  {}: {} ({} bytes, {} lines){}",
                        cfg.file_name().unwrap_or_default().to_string_lossy(),
                        if i.intact { "OK" } else { "CORRUPT" },
                        i.bytes,
                        i.lines,
                        i.reason.map(|r| format!(" — {r}")).unwrap_or_default()
                    ),
                    Err(e) => println!("  {}: unreadable: {e}", cfg.display()),
                }
            }
            let install = paths::Install {
                prefix: prefix.to_path_buf(),
                osu_dir: dir.clone(),
                wine: paths::resolve_wine(wine).unwrap_or_default(),
            };
            println!("== backups ==");
            let backups = backup::list_backups(&install.backups_dir());
            if backups.is_empty() {
                println!("  (none)");
            }
            for b in backups.iter().take(5) {
                println!("  {} ({} file(s))", b.id, b.files.len());
            }
            println!("== updater logs ==");
            for name in ["update.log", "update_success.log"] {
                let path = dir.join("Logs").join(name);
                match std::fs::metadata(&path) {
                    Ok(m) => {
                        let (lines, _) =
                            updater::read_new_lines(&path, m.len().saturating_sub(65536));
                        let begun = lines
                            .iter()
                            .filter(|l| {
                                updater::classify(&l.message)
                                    == updater::UpdateEvent::UpdateThreadBegun
                            })
                            .count();
                        println!(
                            "  {name}: {} bytes, {} update thread(s) in tail{}",
                            m.len(),
                            begun,
                            if updater::detect_update_loop(&lines, 3, 600) {
                                " — RE-UPDATE LOOP DETECTED"
                            } else {
                                ""
                            }
                        );
                    }
                    Err(_) => println!("  {name}: (absent)"),
                }
            }
        }
        None => println!("osu dir: NOT FOUND"),
    }

    println!("== stale processes ==");
    let stale = procfs::find_processes(procfs::STALE_PROCESS_NAMES);
    if stale.is_empty() {
        println!("  (none)");
    }
    for p in stale {
        println!("  pid={} name={}", p.pid, p.name);
    }

    println!("== recent events ==");
    let log_path = log
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| default_tool_log(prefix, osu_dir));
    match std::fs::read_to_string(&log_path) {
        Ok(content) => {
            let lines: Vec<&str> = content.lines().collect();
            for line in lines.iter().rev().take(10).rev() {
                println!("  {line}");
            }
            if lines.is_empty() {
                println!("  (empty)");
            }
        }
        Err(_) => println!("  (no event log at {})", log_path.display()),
    }
}
