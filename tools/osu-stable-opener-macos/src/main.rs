//! `osu-stable-opener-macos` — isolated macOS runtime manager and safe
//! launcher for the actual osu!stable client (Nagoya interoperability
//! laboratory).
//!
//! Nothing outside the explicit laboratory root is modified: no system
//! trust changes, no existing Wine prefixes, no host DNS/hosts edits.

mod backup;
mod certs;
mod doctor;
mod eventlog;
mod launch;
mod manifest;
mod ops;
mod paths;
mod platform;
mod process;
mod profiles;
mod runtime;
mod setup;
mod updater;
mod util;
mod window;

use std::path::PathBuf;

use clap::{Parser, Subcommand};

use launch::LaunchOptions;
use ops::LogsOptions;
use paths::LabPaths;
use profiles::Profile;
use setup::SetupOptions;

#[derive(Parser)]
#[command(
    name = "osu-stable-opener-macos",
    about = "Isolated macOS runtime manager and safe launcher for actual osu!stable (Nagoya lab)",
    version
)]
struct Cli {
    /// Dedicated laboratory root (default: tools/client-lab/work/macos).
    #[arg(long, global = true, env = "NAGOYA_MACOS_LAB_ROOT")]
    root: Option<PathBuf>,
    /// Runtime profile used by setup/doctor (default: nagoya-local).
    #[arg(long, global = true, default_value = "nagoya-local")]
    profile: String,
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Prepare an isolated runtime, prefix, dependencies, certificates
    /// and client staging.
    Setup {
        /// Runtime name/path, or `whisky-4.8.11` (default: pinned
        /// verified engine).
        #[arg(long)]
        runtime: Option<String>,
        /// Local Whisky engine archive (always verified against the
        /// pinned SHA-256).
        #[arg(long)]
        runtime_archive: Option<PathBuf>,
        /// Authorized local osu! installation directory to stage
        /// binaries from (no credentials/assets are copied).
        #[arg(long)]
        client_dir: Option<PathBuf>,
        /// Explicit winetricks executable.
        #[arg(long)]
        winetricks: Option<PathBuf>,
    },
    /// Diagnose runtime, graphics, audio, networking, input and
    /// dependencies (read-only).
    Doctor {
        #[arg(long)]
        json: bool,
    },
    /// Start the actual Stable client with bounded retries and explicit
    /// readiness checks.
    Launch {
        #[arg(long, default_value_t = 4)]
        attempts: u32,
        #[arg(long, default_value_t = 150)]
        timeout_secs: u64,
        #[arg(long, default_value_t = 2)]
        backoff_secs: u64,
        #[arg(long, default_value_t = 10)]
        keep_backups: usize,
        #[arg(long)]
        no_auto_restore: bool,
        #[arg(long)]
        allow_multiple: bool,
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        detach: bool,
        #[arg(long, default_value = "-all")]
        wine_debug: String,
        /// Override the profile's `-devserver` value.
        #[arg(long)]
        devserver: Option<String>,
    },
    /// Inspect process/runtime/window/updater/config state.
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Gracefully terminate managed processes belonging to this prefix.
    Stop {
        #[arg(long, default_value_t = 5)]
        grace_secs: u64,
    },
    /// Recover known configuration and runtime problems.
    Repair {
        #[arg(long)]
        dry_run: bool,
    },
    /// Inspect structured event logs and launch/Wine logs (redacted).
    Logs {
        #[arg(long, default_value_t = 50)]
        last: usize,
        #[arg(long)]
        json: bool,
        /// Show a specific launch directory or `latest`.
        #[arg(long)]
        launch: Option<String>,
        /// Show latest launch Wine logs.
        #[arg(long)]
        wine: bool,
    },
    /// Remove the dedicated laboratory root (requires explicit
    /// confirmation).
    Reset {
        #[arg(long)]
        yes: bool,
    },
}

fn main() {
    let cli = Cli::parse();
    let paths = LabPaths::resolve(cli.root.as_deref());
    match cli.command {
        Commands::Setup {
            runtime,
            runtime_archive,
            client_dir,
            winetricks,
        } => {
            let profile = match Profile::load(&paths.root, &cli.profile) {
                Some(p) => p,
                None => {
                    eprintln!(
                        "unknown profile `{}` (available built-ins: nagoya-local, stock)",
                        cli.profile
                    );
                    std::process::exit(2);
                }
            };
            let options = SetupOptions {
                runtime,
                runtime_archive,
                client_dir,
                winetricks,
            };
            match setup::run_setup(&paths, &profile, &options) {
                Ok(m) => {
                    println!("setup complete");
                    println!("  root:    {}", m.root);
                    println!("  prefix:  {}", m.prefix);
                    println!("  runtime: {} — {}", m.runtime.name, m.runtime.wine_version);
                    println!("  wine:    {}", m.runtime.wine);
                    println!(
                        "  profile: {} ({})",
                        m.profile, m.profile_snapshot.description
                    );
                    println!(
                        "  client:  sha256 {} stream {}",
                        m.client.exe_sha256,
                        m.client.version_notes.as_deref().unwrap_or("unknown")
                    );
                    println!(
                        "  deps:    dotnet48={} gdiplus={} lab_ca_trusted={}",
                        m.dependencies.dotnet48,
                        m.dependencies.gdiplus,
                        m.dependencies.lab_ca_trusted
                    );
                }
                Err(e) => {
                    eprintln!("setup failed: {e}");
                    std::process::exit(1);
                }
            }
        }
        Commands::Doctor { json } => {
            let checks = doctor::diagnose(&paths, &cli.profile);
            let code = doctor::print_checks(&checks, json);
            if code != 0 {
                std::process::exit(code);
            }
        }
        Commands::Launch {
            attempts,
            timeout_secs,
            backoff_secs,
            keep_backups,
            no_auto_restore,
            allow_multiple,
            dry_run,
            detach,
            wine_debug,
            devserver,
        } => {
            let options = LaunchOptions {
                attempts,
                timeout_secs,
                backoff_secs,
                keep_backups,
                auto_restore: !no_auto_restore,
                allow_multiple,
                dry_run,
                detach,
                wine_debug,
                devserver_override: devserver,
            };
            match launch::launch(&paths, &options) {
                launch::LaunchOutcome::Ready {
                    attempt,
                    pid,
                    phase,
                    launch_dir,
                } => {
                    println!(
                        "client ready: attempt={attempt} pid={pid} phase={phase} launch_dir={}",
                        launch_dir.display()
                    );
                }
                launch::LaunchOutcome::Detached { pid, launch_dir } => {
                    println!(
                        "client spawned (detached): pid={pid} launch_dir={}",
                        launch_dir.display()
                    );
                }
                launch::LaunchOutcome::DryRun { summary } => println!("{summary}"),
                launch::LaunchOutcome::Exhausted { attempts, reason } => {
                    eprintln!("launch failed after {attempts} attempt(s): {reason}");
                    std::process::exit(1);
                }
                launch::LaunchOutcome::PreflightFailed { reason } => {
                    eprintln!("preflight failed: {reason}");
                    std::process::exit(2);
                }
            }
        }
        Commands::Status { json } => {
            if let Err(e) = ops::status(&paths, json) {
                eprintln!("status failed: {e}");
                std::process::exit(1);
            }
        }
        Commands::Stop { grace_secs } => {
            let manifest = manifest::Manifest::load(&paths).ok();
            let wine = manifest
                .as_ref()
                .map(|m| PathBuf::from(&m.runtime.wine))
                .filter(|p| p.is_file());
            match launch::stop_prefix(&paths, wine.as_deref(), grace_secs) {
                Ok((killed, notes)) => {
                    if killed.is_empty() {
                        println!("no managed processes were running");
                    } else {
                        println!(
                            "stopped {} managed process(es): {}",
                            killed.len(),
                            killed
                                .iter()
                                .map(|p| p.to_string())
                                .collect::<Vec<_>>()
                                .join(", ")
                        );
                    }
                    for n in notes {
                        println!("  {n}");
                    }
                }
                Err(e) => {
                    eprintln!("stop failed: {e}");
                    std::process::exit(1);
                }
            }
        }
        Commands::Repair { dry_run } => match ops::repair(&paths, dry_run) {
            Ok(report) => {
                if report.actions.is_empty() {
                    println!("nothing to repair");
                } else {
                    for a in report.actions {
                        println!(
                            "{}",
                            if report.dry_run {
                                format!("DRY RUN: {a}")
                            } else {
                                a
                            }
                        );
                    }
                }
            }
            Err(e) => {
                eprintln!("repair failed: {e}");
                std::process::exit(1);
            }
        },
        Commands::Logs {
            last,
            json,
            launch,
            wine,
        } => {
            let opts = LogsOptions {
                last,
                json,
                launch,
                wine,
            };
            if let Err(e) = ops::logs(&paths, &opts) {
                eprintln!("logs failed: {e}");
                std::process::exit(1);
            }
        }
        Commands::Reset { yes } => {
            use std::io::IsTerminal;
            let tty = std::io::stdin().is_terminal();
            if let Err(e) = ops::reset(&paths, yes, tty) {
                eprintln!("reset refused: {e}");
                std::process::exit(1);
            }
        }
    }
}
