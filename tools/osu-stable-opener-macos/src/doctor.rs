//! Read-only diagnostics for the macOS Stable laboratory.

use std::net::{TcpStream, ToSocketAddrs};
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use serde::Serialize;

use crate::certs;
use crate::manifest::{sha256_file, Manifest};
use crate::paths::LabPaths;
use crate::platform;
use crate::process;
use crate::profiles::Profile;
use crate::runtime;
use crate::setup::{dotnet48_installed, gdiplus_installed};
use crate::updater;
use crate::window;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Pass,
    Warn,
    Fail,
}

#[derive(Debug, Clone, Serialize)]
pub struct Check {
    pub name: String,
    pub status: Status,
    pub detail: String,
}

impl Check {
    fn pass(name: &str, detail: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            status: Status::Pass,
            detail: detail.into(),
        }
    }
    fn warn(name: &str, detail: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            status: Status::Warn,
            detail: detail.into(),
        }
    }
    fn fail(name: &str, detail: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            status: Status::Fail,
            detail: detail.into(),
        }
    }
}

pub fn worst_status(checks: &[Check]) -> Status {
    if checks.iter().any(|c| c.status == Status::Fail) {
        Status::Fail
    } else if checks.iter().any(|c| c.status == Status::Warn) {
        Status::Warn
    } else {
        Status::Pass
    }
}

fn tool_exists(name: &str) -> bool {
    Command::new("sh")
        .args(["-c", &format!("command -v {} >/dev/null 2>&1", name)])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn graphics_summary() -> Option<String> {
    let out = Command::new("system_profiler")
        .args(["SPDisplaysDataType"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut parts = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with("Chipset Model:")
            || t.starts_with("Resolution:")
            || t.starts_with("Metal")
            || t.starts_with("Total Number of Cores:")
        {
            parts.push(t.to_owned());
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("; "))
    }
}

fn audio_summary() -> Option<String> {
    let out = Command::new("system_profiler")
        .args(["SPAudioDataType"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut devices = 0usize;
    let mut default_output = false;
    for line in text.lines() {
        let t = line.trim();
        if t.ends_with(':') && !t.starts_with("Audio") && !t.contains("Devices") && t.contains(' ')
        {
            // device header lines are indented; approximate count below
        }
        if t == "Default Output Device: Yes" {
            default_output = true;
        }
        if t.starts_with("Output Channels:") {
            devices += 1;
        }
    }
    if devices == 0 && !default_output {
        None
    } else {
        Some(format!(
            "{} audio output device(s) detected; default output configured: {}",
            devices.max(1),
            default_output
        ))
    }
}

fn host_resolves_loopback(host: &str) -> Result<Vec<String>, String> {
    let addrs: Vec<_> = (host, 443u16)
        .to_socket_addrs()
        .map_err(|e| e.to_string())?
        .map(|a| a.ip().to_string())
        .collect();
    if addrs.is_empty() {
        return Err("no addresses".into());
    }
    if addrs.iter().all(|a| a == "127.0.0.1" || a == "::1") {
        Ok(addrs)
    } else {
        Err(format!("resolves outside loopback: {addrs:?}"))
    }
}

fn port_open(host: &str, port: u16) -> bool {
    let addr = match format!("{host}:{port}").parse() {
        Ok(a) => a,
        Err(_) => return false,
    };
    TcpStream::connect_timeout(&addr, Duration::from_millis(400)).is_ok()
}

fn probe_winetricks() -> Option<String> {
    runtime::find_winetricks(None)
        .map(|(p, dirs)| format!("{} ({} extraction helper dir(s))", p.display(), dirs.len()))
}

fn permissions_detail(paths: &LabPaths) -> String {
    let gui = paths.tools_dir().join("gui_probe");
    if !gui.is_file() {
        return "GUI helper not installed (build with tools/client-lab/macos/lab.py install-helper); window metadata probe only".into();
    }
    match Command::new(&gui).arg("permissions").output() {
        Ok(o) if o.status.success() => {
            let text = String::from_utf8_lossy(&o.stdout);
            let trimmed = text.trim();
            if trimmed.is_empty() {
                "permissions unknown".into()
            } else {
                trimmed.to_owned()
            }
        }
        _ => "permissions unavailable".into(),
    }
}

/// Run all diagnostics. Read-only except optional first-time compile of
/// the embedded window probe (only when explicitly allowed, otherwise it
/// only checks presence).
pub fn diagnose(paths: &LabPaths, profile_name: &str) -> Vec<Check> {
    let mut checks = Vec::new();
    let host = platform::detect_host();
    if platform::supported_host(&host) {
        checks.push(Check::pass(
            "host",
            format!(
                "macOS {} on {} ({} logical CPUs, {} GiB RAM)",
                host.os_version,
                host.arch,
                host.logical_cpus.unwrap_or(0),
                host.memory_bytes
                    .map(|b| b / 1024 / 1024 / 1024)
                    .unwrap_or(0)
            ),
        ));
    } else {
        checks.push(Check::fail(
            "host",
            format!(
                "unsupported host {} {} ({})",
                host.os, host.os_version, host.arch
            ),
        ));
    }
    if host.apple_silicon {
        if host.rosetta_available {
            checks.push(Check::pass(
                "rosetta",
                "Rosetta 2 executes x86_64 binaries (required for x86_64 Wine on Apple Silicon)",
            ));
        } else {
            checks.push(Check::fail(
                "rosetta",
                "Rosetta 2 missing; run softwareupdate --install-rosetta --agree-to-license",
            ));
        }
    } else {
        checks.push(Check::pass("rosetta", "not required on x86_64 host"));
    }

    let manifest = Manifest::load(paths).ok();
    let profile = manifest
        .as_ref()
        .map(|m| m.profile_snapshot.clone())
        .or_else(|| Profile::load(&paths.root, profile_name))
        .unwrap_or_else(|| Profile::builtin("nagoya-local").unwrap());

    // Runtime discovery and selection.
    let discovered = runtime::discover(paths);
    if discovered.is_empty() {
        checks.push(Check::fail(
            "runtime.discovery",
            "no Wine runtime discovered (run setup to install the pinned Whisky engine)",
        ));
    } else {
        let list = discovered
            .iter()
            .map(|c| format!("{} ({}, {})", c.name, c.version_string(), c.wine.display()))
            .collect::<Vec<_>>()
            .join("; ");
        checks.push(Check::pass("runtime.discovery", list));
    }
    let manifest_wine = manifest.as_ref().map(|m| Path::new(&m.runtime.wine));
    let selected = if let Some(m) = &manifest {
        Some(
            runtime::select(paths, Some(&m.runtime.wine), None).unwrap_or_else(|| {
                runtime::RuntimeCandidate::from_wine(
                    "manifest",
                    "manifest",
                    Path::new(&m.runtime.wine).to_path_buf(),
                )
            }),
        )
    } else {
        runtime::select(paths, None, manifest_wine)
    };
    match &selected {
        Some(rt) if rt.wine.is_file() => {
            let arch_ok = rt
                .arch
                .as_deref()
                .map(platform::supports_x86_64_windows_binaries)
                .unwrap_or(false);
            if arch_ok {
                checks.push(Check::pass(
                    "runtime.selected",
                    format!(
                        "{} — {} [{}]; Python/CLI arch verified x86_64",
                        rt.wine.display(),
                        rt.version_string(),
                        rt.source
                    ),
                ));
            } else {
                checks.push(Check::fail(
                    "runtime.selected",
                    format!(
                        "{} architecture {:?} is not x86_64-capable",
                        rt.wine.display(),
                        rt.arch
                    ),
                ));
            }
        }
        Some(rt) => checks.push(Check::fail(
            "runtime.selected",
            format!("Wine binary missing: {}", rt.wine.display()),
        )),
        None => checks.push(Check::fail(
            "runtime.selected",
            "no runtime selected; run setup",
        )),
    }

    // Prefix and dependencies.
    if paths.drive_c().is_dir() && paths.prefix().join("system.reg").is_file() {
        checks.push(Check::pass(
            "prefix",
            format!("isolated prefix: {}", paths.prefix().display()),
        ));
    } else {
        checks.push(Check::fail(
            "prefix",
            format!(
                "prefix missing or incomplete: {} (run setup)",
                paths.prefix().display()
            ),
        ));
    }
    if dotnet48_installed(&paths.prefix()) {
        checks.push(Check::pass(
            "dependency.dotnet48",
            ".NET Framework 4.8 files present in prefix",
        ));
    } else {
        checks.push(Check::fail(
            "dependency.dotnet48",
            ".NET Framework 4.8 not detected in prefix (run setup/repair)",
        ));
    }
    if gdiplus_installed(&paths.prefix()) {
        checks.push(Check::pass(
            "dependency.gdiplus",
            "native GDI+ installed in prefix",
        ));
    } else {
        checks.push(Check::warn(
            "dependency.gdiplus",
            "native GDI+ not detected in prefix",
        ));
    }
    let exe = paths.osu_dir().join("osu!.exe");
    if exe.is_file() {
        let hash = sha256_file(&exe).unwrap_or_default();
        let manifest_match = manifest
            .as_ref()
            .map(|m| m.client.exe_sha256 == hash)
            .unwrap_or(true);
        let notes = manifest
            .as_ref()
            .and_then(|m| m.client.version_notes.clone())
            .unwrap_or_else(|| "unknown release stream".into());
        if manifest_match {
            checks.push(Check::pass(
                "client",
                format!(
                    "osu!.exe present ({} bytes, sha256 {}…) stream={}",
                    std::fs::metadata(&exe).map(|m| m.len()).unwrap_or(0),
                    &hash[..hash.len().min(12)],
                    notes
                ),
            ));
        } else {
            checks.push(Check::warn(
                "client",
                format!(
                    "osu!.exe hash differs from manifest ({hash:.12}…); the updater may have changed it"
                ),
            ));
        }
    } else {
        checks.push(Check::fail(
            "client",
            format!(
                "osu!.exe missing at {} (run setup --client-dir <dir>)",
                exe.display()
            ),
        ));
    }
    if profile.endpoint.trust_lab_ca {
        let ca = profile.ca_cert_path(&paths.root).unwrap_or_default();
        if ca.is_file() && paths.server_cert().is_file() && paths.server_key().is_file() {
            checks.push(Check::pass(
                "tls.certificates",
                format!(
                    "lab CA and server certificate present under {}",
                    paths.certs_dir().display()
                ),
            ));
        } else {
            checks.push(Check::fail(
                "tls.certificates",
                "laboratory CA/server certificate missing (run repair)",
            ));
        }
        if certs::ca_trusted_in_prefix(paths) {
            checks.push(Check::pass(
                "tls.prefix_trust",
                "laboratory CA trusted in the isolated prefix root store only",
            ));
        } else {
            checks.push(Check::fail(
                "tls.prefix_trust",
                "laboratory CA not present in prefix registry (run repair)",
            ));
        }
    }
    if paths.osu_dir().join(".require_update").is_file() {
        checks.push(Check::warn(
            "client.repair_marker",
            ".require_update present (next launch/repair clears it; force-repair mode discards -devserver)",
        ));
    } else {
        checks.push(Check::pass(
            "client.repair_marker",
            "no stale .require_update marker",
        ));
    }
    let braille = ["user.reg", "system.reg"]
        .iter()
        .filter_map(|n| std::fs::read_to_string(paths.prefix().join(n)).ok())
        .any(|t| t.contains("Braille"));
    if braille {
        checks.push(Check::warn(
            "prefix.fonts",
            "Apple Braille entries still present in prefix registry (run repair)",
        ));
    } else if paths.drive_c().is_dir() {
        checks.push(Check::pass(
            "prefix.fonts",
            "no host Apple Braille registry entries",
        ));
    }
    match window::ensure_window_probe(&paths.root) {
        Ok(bin) => checks.push(Check::pass(
            "window_probe",
            format!("native helper: {}", bin.display()),
        )),
        Err(e) => checks.push(Check::warn("window_probe", e)),
    }

    // Graphics / audio / input.
    match graphics_summary() {
        Some(g) => checks.push(Check::pass("graphics", g)),
        None => checks.push(Check::warn(
            "graphics",
            "unable to query display/GPU via system_profiler",
        )),
    }
    match audio_summary() {
        Some(a) => checks.push(Check::pass("audio", a)),
        None => checks.push(Check::warn(
            "audio",
            "no audio output detected by system_profiler",
        )),
    }
    checks.push(Check::warn("input.permissions", permissions_detail(paths)));

    // Networking and endpoint reachability.
    if profile.endpoint.trust_lab_ca {
        match host_resolves_loopback(&profile.endpoint.bancho_host) {
            Ok(addrs) => checks.push(Check::pass(
                "network.dns",
                format!(
                    "{} resolves to loopback {addrs:?} (no DNS/hosts change required)",
                    profile.endpoint.bancho_host
                ),
            )),
            Err(e) => checks.push(Check::fail(
                "network.dns",
                format!(
                    "{} did not resolve to loopback: {e}",
                    profile.endpoint.bancho_host
                ),
            )),
        }
        if port_open("127.0.0.1", profile.endpoint.tls_port) {
            checks.push(Check::pass(
                "network.tls_proxy",
                format!("127.0.0.1:{} is listening", profile.endpoint.tls_port),
            ));
        } else {
            let docker = tool_exists("docker");
            checks.push(Check::warn(
                "network.tls_proxy",
                format!(
                    "127.0.0.1:{} is not listening; start the lab TLS proxy (Docker/OrbStack can publish port {} without root: available={})",
                    profile.endpoint.tls_port, profile.endpoint.tls_port, docker
                ),
            ));
        }
    }
    let server_addr = profile
        .endpoint
        .server_http
        .trim_start_matches("http://")
        .trim_start_matches("https://")
        .to_owned();
    if let Some((h, p)) = server_addr.rsplit_once(':') {
        if let Ok(port) = p.parse::<u16>() {
            if port_open(h, port) {
                checks.push(Check::pass(
                    "network.nagoya_server",
                    format!(
                        "Nagoya HTTP endpoint {} is listening",
                        profile.endpoint.server_http
                    ),
                ));
            } else {
                checks.push(Check::warn(
                    "network.nagoya_server",
                    format!(
                        "{} is not listening (start Nagoya or the macOS lab)",
                        profile.endpoint.server_http
                    ),
                ));
            }
        }
    }

    // Tooling dependencies.
    let mut missing_tools = Vec::new();
    for tool in ["openssl", "swiftc", "curl", "ps"] {
        if !tool_exists(tool) {
            missing_tools.push(tool);
        }
    }
    if missing_tools.is_empty() {
        checks.push(Check::pass("tools", "openssl, swiftc, curl, ps available"));
    } else {
        checks.push(Check::fail(
            "tools",
            format!("missing tools: {}", missing_tools.join(", ")),
        ));
    }
    match probe_winetricks() {
        Some(t) => checks.push(Check::pass("tools.winetricks", t)),
        None => checks.push(Check::warn(
            "tools.winetricks",
            "winetricks not found (only needed to reprovision dependencies)",
        )),
    }
    if tool_exists("docker") {
        checks.push(Check::pass(
            "tools.docker",
            "docker CLI available (can publish loopback :443 for the TLS lab proxy)",
        ));
    } else {
        checks.push(Check::warn(
            "tools.docker",
            "docker not available; binding port 443 requires a privileged/native alternative",
        ));
    }

    // Process and updater state.
    let snap = process::snapshot(&paths.prefix());
    if snap.multiple_instances() {
        checks.push(Check::warn(
            "processes",
            format!(
                "{} managed osu!stable instances detected",
                snap.osu_instances
            ),
        ));
    } else if snap.osu_instances == 1 {
        checks.push(Check::pass(
            "processes",
            format!(
                "1 managed osu!stable instance running (pid {:?})",
                snap.osu_processes()[0].pid
            ),
        ));
    } else {
        checks.push(Check::pass(
            "processes",
            "no managed osu!stable instance running",
        ));
    }
    if snap.has_debugger {
        checks.push(Check::warn(
            "processes.debugger",
            "winedbg crash handler process present",
        ));
    }
    let mut updater_lines = Vec::new();
    for name in ["update.log", "update_success.log"] {
        let path = paths.osu_dir().join("Logs").join(name);
        if let Ok(meta) = std::fs::metadata(&path) {
            let (lines, _) = updater::read_new_lines(&path, meta.len().saturating_sub(65_536));
            updater_lines.extend(lines);
        }
    }
    let summary = updater::summarize(&updater_lines);
    if summary.loop_detected {
        checks.push(Check::fail(
            "updater",
            format!(
                "re-update loop detected ({} update threads in tail); ensure stale processes are stopped and try repair",
                summary.update_threads
            ),
        ));
    } else {
        checks.push(Check::pass(
            "updater",
            format!(
                "no re-update loop in log tail (threads={}, no_changes={}, failures={})",
                summary.update_threads, summary.no_changes, summary.failures
            ),
        ));
    }
    checks
}

/// Print checks as human-readable lines; returns process exit code.
pub fn print_checks(checks: &[Check], json: bool) -> i32 {
    if json {
        let body = serde_json::json!({
            "worst": worst_status(checks),
            "checks": checks,
        });
        println!(
            "{}",
            serde_json::to_string_pretty(&body).unwrap_or_default()
        );
    } else {
        for c in checks {
            let tag = match c.status {
                Status::Pass => "PASS",
                Status::Warn => "WARN",
                Status::Fail => "FAIL",
            };
            println!("[{tag}] {}: {}", c.name, c.detail);
        }
        let w = worst_status(checks);
        println!("overall: {w:?}");
    }
    match worst_status(checks) {
        Status::Fail => 1,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worst_status_precedence() {
        let pass = vec![Check::pass("a", "ok")];
        assert_eq!(worst_status(&pass), Status::Pass);
        let warn = vec![Check::pass("a", "ok"), Check::warn("b", "hmm")];
        assert_eq!(worst_status(&warn), Status::Warn);
        let fail = vec![Check::warn("b", "hmm"), Check::fail("c", "no")];
        assert_eq!(worst_status(&fail), Status::Fail);
    }
}
