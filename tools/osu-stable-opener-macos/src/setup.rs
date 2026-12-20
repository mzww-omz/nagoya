//! Idempotent isolated laboratory setup.

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::certs;
use crate::eventlog::{append_event, Event};
use crate::manifest::{
    sha256_file, ClientInfo, Dependencies, HostRecord, Manifest, RuntimeInfo, MANIFEST_SCHEMA,
};
use crate::paths::LabPaths;
use crate::platform;
use crate::profiles::Profile;
use crate::runtime::{self, RuntimeCandidate};
use crate::util::run_bounded;
use crate::window;

#[derive(Debug, Clone, Default)]
pub struct SetupOptions {
    pub runtime: Option<String>,
    pub runtime_archive: Option<PathBuf>,
    pub client_dir: Option<PathBuf>,
    pub winetricks: Option<PathBuf>,
}

/// Top-level files copied from an authorized local installation. Only
/// client binaries and localization data; user configuration, saved
/// credentials, beatmaps, skins and logs are never copied.
pub fn is_stageable_file(name: &str) -> bool {
    if name == "osu!.cfg" {
        return true;
    }
    if name.starts_with("osu!.") && name.ends_with(".cfg") {
        return false;
    }
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".exe") || lower.ends_with(".dll")
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<usize, String> {
    std::fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    let mut count = 0;
    for entry in std::fs::read_dir(src).map_err(|e| e.to_string())?.flatten() {
        let path = entry.path();
        let target = dst.join(entry.file_name());
        if path.is_dir() {
            count += copy_dir_recursive(&path, &target)?;
        } else if path.is_file() {
            std::fs::copy(&path, &target).map_err(|e| format!("copy {}: {e}", path.display()))?;
            count += 1;
        }
    }
    Ok(count)
}

/// Stage binaries from an authorized local osu!stable installation
/// (read-only source) into the isolated prefix. Never copies credential
/// files or game assets.
pub fn stage_client(source: &Path, paths: &LabPaths) -> Result<usize, String> {
    let source = crate::paths::absolutize(source);
    if !source.join("osu!.exe").is_file() {
        return Err(format!(
            "client source {} does not contain osu!.exe",
            source.display()
        ));
    }
    let dest = paths.osu_dir();
    if source == crate::paths::absolutize(&dest) {
        return Ok(0);
    }
    std::fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
    let mut copied = 0;
    for entry in std::fs::read_dir(&source)
        .map_err(|e| e.to_string())?
        .flatten()
    {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if path.is_file() && is_stageable_file(name) {
            let target = dest.join(name);
            if name == "osu!.cfg" && target.is_file() {
                // Preserve existing settings/checksums on re-setup.
                continue;
            }
            std::fs::copy(&path, &target).map_err(|e| format!("copy {}: {e}", path.display()))?;
            copied += 1;
        } else if path.is_dir() && name == "Localisation" {
            copied += copy_dir_recursive(&path, &dest.join(name))?;
        }
    }
    Ok(copied)
}

fn run_wineboot(paths: &LabPaths, runtime: &RuntimeCandidate) -> Result<(), String> {
    let log = paths.logs_dir().join("setup-wineboot.log");
    let mut cmd = std::process::Command::new(&runtime.wine);
    cmd.arg("wineboot")
        .arg("-u")
        .env("WINEPREFIX", paths.prefix())
        .env("WINEDEBUG", "-all")
        .env_remove("WINEARCH");
    for (k, v) in &runtime.env {
        cmd.env(k, v);
    }
    let res = run_bounded(&mut cmd, &log, Duration::from_secs(240))
        .map_err(|e| format!("failed to run wineboot: {e}"))?;
    if res.timed_out {
        return Err(format!(
            "wineboot timed out after {}s (see {})",
            res.duration.as_secs(),
            log.display()
        ));
    }
    if !res.status.map(|s| s.success()).unwrap_or(false) {
        return Err(format!(
            "wineboot failed ({:?}, see {})",
            res.status,
            log.display()
        ));
    }
    if !paths.drive_c().is_dir() {
        return Err("wineboot completed but drive_c is missing".into());
    }
    Ok(())
}

fn install_dependencies(
    paths: &LabPaths,
    runtime: &RuntimeCandidate,
    explicit_winetricks: Option<&Path>,
) -> Result<(), String> {
    if paths.provisioned_marker().is_file()
        && dotnet48_installed(&paths.prefix())
        && gdiplus_installed(&paths.prefix())
    {
        return Ok(());
    }
    let Some((winetricks, extra_paths)) = runtime::find_winetricks(explicit_winetricks) else {
        return Err(
            "winetricks not found. Install it (for example `brew install winetricks`) or pass \
             --winetricks; the installed Kegworks bundle is used read-only as a fallback."
                .into(),
        );
    };
    let log = paths.logs_dir().join("setup-winetricks.log");
    let path_var = {
        let mut parts: Vec<String> = extra_paths
            .iter()
            .map(|p| p.display().to_string())
            .collect();
        if let Ok(existing) = std::env::var("PATH") {
            parts.push(existing);
        }
        parts.join(":")
    };
    let mut cmd = std::process::Command::new(&winetricks);
    cmd.args(["-q", "gdiplus", "dotnet48"])
        .env("WINEPREFIX", paths.prefix())
        .env("WINE", &runtime.wine)
        .env("WINESERVER", &runtime.wineserver)
        .env("WINEDEBUG", "-all")
        .env("PATH", path_var)
        .env_remove("WINEARCH");
    for (k, v) in &runtime.env {
        cmd.env(k, v);
    }
    let res = run_bounded(&mut cmd, &log, Duration::from_secs(900))
        .map_err(|e| format!("failed to run winetricks: {e}"))?;
    if res.timed_out {
        return Err(format!(
            "winetricks timed out after {}s (see {})",
            res.duration.as_secs(),
            log.display()
        ));
    }
    if !res.status.map(|s| s.success()).unwrap_or(false) {
        return Err(format!(
            "winetricks failed ({:?}, see {})",
            res.status,
            log.display()
        ));
    }
    if !dotnet48_installed(&paths.prefix()) {
        return Err(format!(
            ".NET Framework 4.8 files not detected after winetricks (see {})",
            log.display()
        ));
    }
    std::fs::write(paths.provisioned_marker(), "gdiplus+dotnet48\n").map_err(|e| e.to_string())?;
    Ok(())
}

pub fn dotnet48_installed(prefix: &Path) -> bool {
    prefix
        .join("drive_c/windows/Microsoft.NET/Framework/v4.0.30319/mscorlib.dll")
        .is_file()
}

pub fn gdiplus_installed(prefix: &Path) -> bool {
    let log_ok = std::fs::read_to_string(prefix.join("winetricks.log"))
        .map(|t| t.lines().any(|l| l.trim() == "gdiplus"))
        .unwrap_or(false);
    let file_ok = prefix
        .join("drive_c/windows/system32/gdiplus.dll")
        .is_file();
    log_ok || file_ok
}

/// Remove host Apple Braille font registry entries from the isolated
/// prefix. Community evidence (EZPPLauncher commit `e52399911c`) links
/// these entries to cold-start GDI+ AccessViolation exceptions on
/// macOS/Wine. Only the dedicated lab prefix is touched.
pub fn sanitize_apple_braille(paths: &LabPaths) -> Result<usize, String> {
    let mut removed_total = 0;
    let backup_dir = paths.prefix().join("registry-before-braille-cleanup");
    for name in ["user.reg", "system.reg", "userdef.reg"] {
        let file = paths.prefix().join(name);
        if !file.is_file() {
            continue;
        }
        let text = std::fs::read_to_string(&file).map_err(|e| format!("read {name}: {e}"))?;
        let lines: Vec<&str> = text.lines().collect();
        let kept: Vec<&str> = lines
            .iter()
            .copied()
            .filter(|l| !l.contains("Braille"))
            .collect();
        let removed = lines.len() - kept.len();
        if removed > 0 {
            std::fs::create_dir_all(&backup_dir).map_err(|e| e.to_string())?;
            let backup = backup_dir.join(name);
            if !backup.is_file() {
                std::fs::copy(&file, &backup).map_err(|e| e.to_string())?;
            }
            let mut content = kept.join("\n");
            content.push('\n');
            std::fs::write(&file, content).map_err(|e| format!("write {name}: {e}"))?;
            removed_total += removed;
        }
    }
    Ok(removed_total)
}

/// Write the isolated prefix's own hosts file so lab subdomains resolve to
/// IPv4 loopback inside Wine. This is per-prefix configuration only; no
/// host/system DNS or `/etc/hosts` change is made.
pub fn ensure_prefix_hosts(paths: &LabPaths) -> Result<bool, String> {
    let hosts_dir = paths.drive_c().join("windows/system32/drivers/etc");
    std::fs::create_dir_all(&hosts_dir).map_err(|e| e.to_string())?;
    let file = hosts_dir.join("hosts");
    let names = [
        "localhost",
        "c.localhost",
        "osu.localhost",
        "a.localhost",
        "b.localhost",
        "assets.localhost",
        "ce.localhost",
        "c1.localhost",
        "c2.localhost",
        "c3.localhost",
        "c4.localhost",
        "c5.localhost",
        "c6.localhost",
        "c7.localhost",
        "s.localhost",
        "i.localhost",
        "api.localhost",
    ];
    let desired = format!(
        "# Nagoya macOS laboratory isolated prefix hosts (not a host DNS change)\r\n127.0.0.1 {}\r\n",
        names.join(" ")
    );
    if std::fs::read_to_string(&file).ok().as_deref() == Some(desired.as_str()) {
        return Ok(false);
    }
    std::fs::write(&file, desired).map_err(|e| e.to_string())?;
    Ok(true)
}

fn read_release_stream(osu_dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(osu_dir.join("osu!.cfg")).ok()?;
    text.lines().find_map(|l| {
        let rest = l.strip_prefix("_ReleaseStream = ")?;
        if rest
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_')
        {
            Some(rest.trim().to_owned())
        } else {
            None
        }
    })
}

/// Execute idempotent setup and return the resulting manifest.
pub fn run_setup(
    paths: &LabPaths,
    profile: &Profile,
    options: &SetupOptions,
) -> Result<Manifest, String> {
    let host = platform::detect_host();
    if !platform::supported_host(&host) {
        return Err(format!(
            "unsupported host {} {} ({}); macOS on Apple Silicon or x86_64 is required",
            host.os, host.os_version, host.arch
        ));
    }
    if host.apple_silicon && !host.rosetta_available {
        return Err(
            "Rosetta 2 is required to execute the x86_64 Wine runtime on Apple Silicon; install it \
             with `softwareupdate --install-rosetta --agree-to-license`"
                .into(),
        );
    }
    std::fs::create_dir_all(&paths.root).map_err(|e| e.to_string())?;
    if !paths.marker().is_file() {
        std::fs::write(
            paths.marker(),
            "Nagoya macOS Stable laboratory root. Safe to reset with the opener.\n",
        )
        .map_err(|e| e.to_string())?;
    }
    for dir in [
        paths.logs_dir(),
        paths.state_dir(),
        paths.backups_dir(),
        paths.certs_dir(),
        paths.tools_dir(),
        paths.profiles_dir(),
    ] {
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    }
    let log = |event: &str, detail: Option<String>| {
        let _ = append_event(&paths.events_file(), &Event::new(event, detail));
    };
    log(
        "setup_started",
        Some(format!(
            "profile={} root={}",
            profile.name,
            paths.root.display()
        )),
    );

    // 1. Runtime selection/acquisition.
    let existing_wine = Manifest::load(paths)
        .ok()
        .map(|m| PathBuf::from(m.runtime.wine))
        .filter(|p| p.is_file());
    let runtime = if let Some(sel) = options.runtime.as_deref() {
        if sel == "whisky-4.8.11" {
            let archived = paths
                .runtime_dir()
                .join(runtime::WHISKY_ENGINE_DIR)
                .join("Libraries/Wine/bin/wine");
            if archived.is_file() && options.runtime_archive.is_none() {
                RuntimeCandidate::from_wine(
                    "whisky-4.8.11",
                    "lab runtime (Whisky 4.8.11 engine)",
                    archived,
                )
            } else {
                runtime::install_whisky_engine(paths, options.runtime_archive.as_deref())?
            }
        } else {
            runtime::select(paths, Some(sel), None).ok_or_else(|| {
                format!(
                    "runtime `{sel}` not found (use a path, a discovered name, or whisky-4.8.11)"
                )
            })?
        }
    } else if let Some(w) = existing_wine {
        runtime::select(paths, None, Some(&w))
            .unwrap_or_else(|| runtime::select(paths, None, None).unwrap())
    } else if let Some(sel) = runtime::select(paths, None, None) {
        // Prefer an already-installed lab runtime; otherwise install the
        // pinned verified engine so setup is reproducible.
        if sel.wine.starts_with(paths.runtime_dir()) {
            sel
        } else {
            runtime::install_whisky_engine(paths, options.runtime_archive.as_deref())?
        }
    } else {
        runtime::install_whisky_engine(paths, options.runtime_archive.as_deref())?
    };
    if let Some(arch) = &runtime.arch {
        if !platform::supports_x86_64_windows_binaries(arch) {
            return Err(format!(
                "selected runtime {} is not x86_64-capable (arch: {arch}); the Stable client is x86/PE32 and requires an x86_64 Wine runtime",
                runtime.wine.display()
            ));
        }
    }
    log(
        "runtime_selected",
        Some(format!(
            "wine={} version={} source={}",
            runtime.wine.display(),
            runtime.version_string(),
            runtime.source
        )),
    );

    // 2. Prefix initialization.
    if !paths.drive_c().is_dir() {
        log("prefix_initializing", None);
        run_wineboot(paths, &runtime)?;
        log(
            "prefix_initialized",
            Some(paths.prefix().display().to_string()),
        );
    }

    // 3. Runtime dependencies (.NET Framework 4.8 + GDI+).
    install_dependencies(paths, &runtime, options.winetricks.as_deref())?;

    // 4. Client staging (binaries only, from an authorized local source).
    if let Some(src) = &options.client_dir {
        let copied = stage_client(src, paths)?;
        log(
            "client_staged",
            Some(format!("source={} files={copied}", src.display())),
        );
    }
    let exe = paths.osu_dir().join("osu!.exe");
    if !exe.is_file() {
        return Err(format!(
            "osu!stable is not staged in {}. Obtain the client legitimately and pass \
             --client-dir <existing osu! installation directory> (binaries only are copied; \
             no credentials/assets are touched).",
            paths.osu_dir().display()
        ));
    }

    // 5. Laboratory certificates and per-prefix trust.
    let mut lab_ca_trusted = false;
    if profile.endpoint.trust_lab_ca {
        certs::ensure_lab_certs(paths)?;
        let ca_path = profile
            .ca_cert_path(&paths.root)
            .ok_or_else(|| "profile requests lab CA trust but has no ca_cert path".to_owned())?;
        let imported = certs::import_ca_into_prefix(paths, &runtime, &ca_path)?;
        lab_ca_trusted = certs::ca_trusted_in_prefix(paths);
        log(
            "lab_ca_configured",
            Some(format!("imported={imported} trusted={lab_ca_trusted}")),
        );
        let hosts_changed = ensure_prefix_hosts(paths)?;
        log(
            "prefix_hosts_configured",
            Some(format!("changed={hosts_changed} (isolated prefix only)")),
        );
    }

    // Wine helper services started by wineboot/winetricks/regedit are
    // stopped so setup leaves a clean runtime; registry writes are
    // flushed and host font entries are sanitized afterwards.
    let _ = std::process::Command::new(&runtime.wineserver)
        .arg("-k")
        .env("WINEPREFIX", paths.prefix())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    std::thread::sleep(Duration::from_millis(500));
    let removed = sanitize_apple_braille(paths)?;
    if removed > 0 {
        log(
            "prefix_fonts_sanitized",
            Some(format!("removed {removed} Apple Braille registry value(s)")),
        );
    }

    // 6. Native window probe helper (compiled on demand).
    match window::ensure_window_probe(&paths.root) {
        Ok(bin) => log("window_probe_ready", Some(bin.display().to_string())),
        Err(e) => log("window_probe_unavailable", Some(e)),
    }

    // 7. Manifest.
    let exe_sha256 = sha256_file(&exe)?;
    let exe_size = std::fs::metadata(&exe).map(|m| m.len()).unwrap_or(0);
    let auth = paths.osu_dir().join("osu!auth.dll");
    let auth_sha256 = if auth.is_file() {
        Some(sha256_file(&auth)?)
    } else {
        None
    };
    let now = crate::eventlog::utc_now_iso();
    let created_at = Manifest::load(paths)
        .map(|m| m.created_at)
        .unwrap_or_else(|_| now.clone());
    let manifest = Manifest {
        schema: MANIFEST_SCHEMA,
        profile: profile.name.clone(),
        created_at,
        updated_at: now,
        root: paths.root.display().to_string(),
        prefix: paths.prefix().display().to_string(),
        host: HostRecord {
            os_version: host.os_version,
            arch: host.arch,
            apple_silicon: host.apple_silicon,
            rosetta_available: host.rosetta_available,
        },
        runtime: RuntimeInfo {
            name: runtime.name.clone(),
            source: runtime.source.clone(),
            wine: runtime.wine.display().to_string(),
            wine_version: runtime.version_string(),
            wineserver: runtime.wineserver.display().to_string(),
            arch: runtime.arch.clone().unwrap_or_else(|| "unknown".into()),
        },
        client: ClientInfo {
            osu_dir: paths.osu_dir().display().to_string(),
            exe_sha256,
            exe_size,
            auth_sha256,
            version_notes: read_release_stream(&paths.osu_dir()),
        },
        profile_snapshot: profile.clone(),
        dependencies: Dependencies {
            dotnet48: dotnet48_installed(&paths.prefix()),
            gdiplus: gdiplus_installed(&paths.prefix()),
            lab_ca_trusted,
        },
    };
    manifest.save(paths)?;
    log(
        "setup_completed",
        Some(format!(
            "wine={} client_sha256={}",
            runtime.version_string(),
            manifest.client.exe_sha256
        )),
    );
    Ok(manifest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn staging_filter_excludes_credentials_and_assets() {
        assert!(is_stageable_file("osu!.exe"));
        assert!(is_stageable_file("osu!ui.dll"));
        assert!(is_stageable_file("osu!.cfg"));
        assert!(!is_stageable_file("osu!.tester.cfg"));
        assert!(!is_stageable_file("scores.db"));
        assert!(!is_stageable_file("update.log"));
    }

    #[test]
    fn stage_client_copies_binaries_only() {
        let src = tempfile::tempdir().unwrap();
        let root = tempfile::tempdir().unwrap();
        let paths = LabPaths::new(root.path());
        std::fs::write(src.path().join("osu!.exe"), "exe").unwrap();
        std::fs::write(src.path().join("osu!ui.dll"), "dll").unwrap();
        std::fs::write(src.path().join("osu!.cfg"), "cfg\n").unwrap();
        std::fs::write(src.path().join("osu!.alice.cfg"), "Password = secret\n").unwrap();
        std::fs::write(src.path().join("scores.db"), "scores").unwrap();
        std::fs::create_dir_all(src.path().join("Songs/123")).unwrap();
        std::fs::write(src.path().join("Songs/123/a.osu"), "map").unwrap();
        std::fs::create_dir_all(src.path().join("Localisation")).unwrap();
        std::fs::write(src.path().join("Localisation/en.txt"), "hello").unwrap();
        let copied = stage_client(src.path(), &paths).unwrap();
        assert_eq!(copied, 4);
        assert!(paths.osu_dir().join("osu!.exe").is_file());
        assert!(paths.osu_dir().join("Localisation/en.txt").is_file());
        assert!(!paths.osu_dir().join("osu!.alice.cfg").exists());
        assert!(!paths.osu_dir().join("Songs").exists());
        assert!(!paths.osu_dir().join("scores.db").exists());
    }

    #[test]
    fn prefix_hosts_maps_lab_subdomains_to_ipv4_loopback_only() {
        let root = tempfile::tempdir().unwrap();
        let paths = LabPaths::new(root.path());
        std::fs::create_dir_all(paths.drive_c()).unwrap();
        assert!(ensure_prefix_hosts(&paths).unwrap());
        assert!(!ensure_prefix_hosts(&paths).unwrap());
        let hosts =
            std::fs::read_to_string(paths.drive_c().join("windows/system32/drivers/etc/hosts"))
                .unwrap();
        assert!(hosts.contains("127.0.0.1 localhost c.localhost osu.localhost"));
        assert!(!hosts.contains("::1"));
    }

    #[test]
    fn braille_cleanup_removes_only_matching_registry_lines() {
        let root = tempfile::tempdir().unwrap();
        let paths = LabPaths::new(root.path());
        std::fs::create_dir_all(paths.prefix()).unwrap();
        std::fs::write(
            paths.prefix().join("user.reg"),
            "[Fonts]\n\"Apple Braille (TrueType)\"=\"Z:\\\\Apple Braille.ttf\"\n\"Arial (TrueType)\"=\"Z:\\\\Arial.ttf\"\n",
        )
        .unwrap();
        let removed = sanitize_apple_braille(&paths).unwrap();
        assert_eq!(removed, 1);
        let text = std::fs::read_to_string(paths.prefix().join("user.reg")).unwrap();
        assert!(!text.contains("Braille"));
        assert!(text.contains("Arial"));
        assert!(paths
            .prefix()
            .join("registry-before-braille-cleanup/user.reg")
            .is_file());
    }
}
