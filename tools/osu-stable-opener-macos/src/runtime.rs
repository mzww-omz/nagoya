//! Wine runtime discovery, version selection and isolated runtime
//! acquisition.
//!
//! Verified runtime: Whisky 4.8.11 engine (`Libraries.tar.gz`), Wine
//! 11.19 built from CrossOver's sources with macOS patches. The archive
//! is pinned by SHA-256 and downloaded from the maintainers' GitHub
//! release at setup time; it is never committed to this repository.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::paths::LabPaths;
use crate::platform;

pub const WHISKY_ENGINE_URL: &str =
    "https://github.com/frankea/Whisky/releases/download/v4.8.11/Libraries.tar.gz";
pub const WHISKY_ENGINE_SHA256: &str =
    "3eaf9e3679942b614ad7360ee99edbdb4fd4e053653d1adefa680b3d4307b852";
pub const WHISKY_ENGINE_DIR: &str = "whisky-4.8.11";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeCandidate {
    pub name: String,
    pub source: String,
    pub wine: PathBuf,
    pub wineserver: PathBuf,
    pub version: Option<String>,
    pub arch: Option<String>,
    /// Extra environment required when invoking this runtime (for
    /// example the Kegworks app-bundle library path). The verified
    /// Whisky engine needs none.
    pub env: Vec<(String, String)>,
}

impl RuntimeCandidate {
    pub fn from_wine(name: &str, source: &str, wine: PathBuf) -> Self {
        let wineserver = wine
            .parent()
            .map(|p| p.join("wineserver"))
            .unwrap_or_else(|| PathBuf::from("wineserver"));
        let env = kegworks_env(&wine);
        let version = query_wine_version_with_env(&wine, &env);
        let arch = platform::wine_binary_architectures(&wine);
        Self {
            name: name.to_owned(),
            source: source.to_owned(),
            wine,
            wineserver,
            version,
            arch,
            env,
        }
    }

    pub fn version_string(&self) -> String {
        self.version
            .clone()
            .unwrap_or_else(|| "version unknown".to_owned())
    }
}

/// The existing Kegworks wrapper bundles its libraries in
/// `Contents/Frameworks`; running its Wine binary directly requires the
/// dyld fallback path. This is discovery support only — the verified
/// runtime is the self-contained Whisky engine.
fn kegworks_env(wine: &Path) -> Vec<(String, String)> {
    let s = wine.to_string_lossy();
    if let Some(prefix) = s.strip_suffix("/Contents/SharedSupport/wine/bin/wine") {
        let frameworks = format!("{prefix}/Contents/Frameworks");
        return vec![
            ("DYLD_FALLBACK_LIBRARY_PATH".into(), frameworks.clone()),
            ("DYLD_LIBRARY_PATH".into(), frameworks),
        ];
    }
    Vec::new()
}

/// Query `wine --version` using a throwaway prefix so the user's home
/// directory is never initialized as a side effect.
pub fn query_wine_version_with_env(wine: &Path, extra_env: &[(String, String)]) -> Option<String> {
    let probe = std::env::temp_dir().join(format!(
        "nagoya-wine-version-{}-{}",
        std::process::id(),
        wine.display().to_string().len()
    ));
    let _ = std::fs::create_dir_all(&probe);
    let mut cmd = Command::new(wine);
    cmd.arg("--version")
        .env("WINEPREFIX", &probe)
        .env("WINEDEBUG", "-all")
        .env_remove("WINEARCH");
    for (k, v) in extra_env {
        cmd.env(k, v);
    }
    let out = cmd.output();
    let _ = std::fs::remove_dir_all(&probe);
    let out = out.ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout);
    let line = s.lines().next()?.trim();
    if line.is_empty() {
        None
    } else {
        Some(line.to_owned())
    }
}

/// Discover runtime candidates in deterministic preference order:
/// explicit environment override, lab-installed runtimes, installed
/// Wine/Whisky/Kegworks wrappers, then PATH.
pub fn discover(paths: &LabPaths) -> Vec<RuntimeCandidate> {
    let mut candidates: Vec<RuntimeCandidate> = Vec::new();
    let mut push = |name: String, source: String, wine: PathBuf| {
        if wine.is_file() && !candidates.iter().any(|c| c.wine == wine) {
            candidates.push(RuntimeCandidate::from_wine(&name, &source, wine));
        }
    };

    for var in ["NAGOYA_MACOS_WINE", "WINE_BIN"] {
        if let Ok(v) = std::env::var(var) {
            if !v.trim().is_empty() {
                let p = PathBuf::from(v.trim());
                push("env-override".into(), format!("${var}"), p);
            }
        }
    }

    // Lab-managed runtimes.
    let whisky_wine = paths
        .runtime_dir()
        .join(WHISKY_ENGINE_DIR)
        .join("Libraries/Wine/bin/wine");
    push(
        "whisky-4.8.11".into(),
        "lab runtime (Whisky 4.8.11 engine)".into(),
        whisky_wine,
    );
    if let Ok(entries) = std::fs::read_dir(paths.runtime_dir()) {
        let mut dirs: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        dirs.sort();
        for dir in dirs {
            let direct = dir.join("Libraries/Wine/bin/wine");
            if direct.is_file() {
                let name = dir
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("lab-runtime")
                    .to_owned();
                push(name, "lab runtime directory".into(), direct);
            }
            for app in ["Wine Staging.app", "Wine Stable.app", "Wine Devel.app"] {
                let w = dir.join(app).join("Contents/Resources/wine/bin/wine");
                push(
                    app.trim_end_matches(".app").to_owned(),
                    "lab runtime archive".into(),
                    w,
                );
            }
        }
    }

    // Installed applications (read-only discovery; never modified).
    for app in [
        (
            "Wine Staging",
            "/Applications/Wine Staging.app/Contents/Resources/wine/bin/wine",
        ),
        (
            "Wine Stable",
            "/Applications/Wine Stable.app/Contents/Resources/wine/bin/wine",
        ),
        (
            "Wine Devel",
            "/Applications/Wine Devel.app/Contents/Resources/wine/bin/wine",
        ),
        (
            "osu-kegworks bundled Wine",
            "/Applications/osu-kegworks.app/Contents/SharedSupport/wine/bin/wine",
        ),
    ] {
        push(
            app.0.into(),
            "installed application".into(),
            PathBuf::from(app.1),
        );
    }
    if let Ok(home) = std::env::var("HOME") {
        let whisky_support = PathBuf::from(&home)
            .join("Library/Application Support/com.franke.Whisky/Libraries/Wine/bin/wine");
        push(
            "Whisky app runtime".into(),
            "installed Whisky fork support directory".into(),
            whisky_support,
        );
    }
    for path in [
        "/opt/homebrew/bin/wine",
        "/usr/local/bin/wine",
        "/opt/homebrew/bin/wine64",
    ] {
        push(
            "Homebrew Wine".into(),
            "Homebrew / standard path".into(),
            PathBuf::from(path),
        );
    }
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in path_var.split(':') {
            push(
                "PATH Wine".into(),
                "PATH lookup".into(),
                Path::new(dir).join("wine"),
            );
        }
    }
    candidates
}

/// Select a runtime by explicit path/name, the manifest, or the highest
/// ranked discovered candidate.
pub fn select(
    paths: &LabPaths,
    explicit: Option<&str>,
    manifest_wine: Option<&Path>,
) -> Option<RuntimeCandidate> {
    if let Some(sel) = explicit {
        let as_path = PathBuf::from(sel);
        if as_path.is_file() {
            return Some(RuntimeCandidate::from_wine(
                "explicit",
                "--runtime",
                as_path,
            ));
        }
        if let Some(found) = discover(paths)
            .into_iter()
            .find(|c| c.name.eq_ignore_ascii_case(sel))
        {
            return Some(found);
        }
        return None;
    }
    if let Some(w) = manifest_wine {
        if w.is_file() {
            if let Some(found) = discover(paths).into_iter().find(|c| c.wine == *w) {
                return Some(found);
            }
            return Some(RuntimeCandidate::from_wine(
                "manifest",
                "manifest",
                w.to_path_buf(),
            ));
        }
    }
    discover(paths).into_iter().next()
}

/// Install the pinned Whisky engine into the isolated lab root. Accepts
/// an optional local archive (still SHA-256 verified against the pin) or
/// downloads from the official release. Returns the installed runtime
/// candidate.
pub fn install_whisky_engine(
    paths: &LabPaths,
    archive_override: Option<&Path>,
) -> Result<RuntimeCandidate, String> {
    let target = paths.runtime_dir().join(WHISKY_ENGINE_DIR);
    let wine = target.join("Libraries/Wine/bin/wine");
    let marker = paths.runtime_marker();
    if wine.is_file() {
        if let Ok(recorded) = std::fs::read_to_string(&marker) {
            if recorded.trim() == WHISKY_ENGINE_SHA256 {
                return Ok(RuntimeCandidate::from_wine(
                    "whisky-4.8.11",
                    "lab runtime (Whisky 4.8.11 engine)",
                    wine,
                ));
            }
        }
    }
    std::fs::create_dir_all(paths.downloads_dir()).map_err(|e| e.to_string())?;
    let archive_path = paths.downloads_dir().join("Libraries-4.8.11.tar.gz");
    if let Some(src) = archive_override {
        std::fs::copy(src, &archive_path)
            .map_err(|e| format!("cannot copy runtime archive {}: {e}", src.display()))?;
    }
    let hash = if archive_path.is_file() {
        crate::manifest::sha256_file(&archive_path)?
    } else {
        String::new()
    };
    if hash != WHISKY_ENGINE_SHA256 {
        if archive_path.exists() {
            // Incomplete or wrong cached archive: refetch unless the
            // caller supplied an explicit archive that failed the pin.
            if archive_override.is_some() {
                return Err(format!(
                    "runtime archive SHA-256 mismatch: got {hash}, expected {WHISKY_ENGINE_SHA256}"
                ));
            }
            let _ = std::fs::remove_file(&archive_path);
        }
        let tmp = archive_path.with_extension("gz.part");
        let status = Command::new("curl")
            .args([
                "-fL",
                "--retry",
                "3",
                "--connect-timeout",
                "30",
                "--max-time",
                "900",
                "-o",
            ])
            .arg(&tmp)
            .arg(WHISKY_ENGINE_URL)
            .status()
            .map_err(|e| format!("failed to run curl for runtime download: {e}"))?;
        if !status.success() {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!(
                "runtime download failed ({status}); download {WHISKY_ENGINE_URL} manually and pass --runtime-archive"
            ));
        }
        let got = crate::manifest::sha256_file(&tmp)?;
        if got != WHISKY_ENGINE_SHA256 {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!(
                "downloaded runtime archive SHA-256 mismatch: got {got}, expected {WHISKY_ENGINE_SHA256}"
            ));
        }
        std::fs::rename(&tmp, &archive_path).map_err(|e| e.to_string())?;
    }
    let staging = target.with_extension("extracting");
    if staging.exists() {
        let _ = std::fs::remove_dir_all(&staging);
    }
    std::fs::create_dir_all(&staging).map_err(|e| e.to_string())?;
    let status = Command::new("tar")
        .arg("-xzf")
        .arg(&archive_path)
        .arg("-C")
        .arg(&staging)
        .status()
        .map_err(|e| format!("failed to extract runtime: {e}"))?;
    if !status.success() {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(format!("tar extraction failed ({status})"));
    }
    if target.exists() {
        std::fs::remove_dir_all(&target).map_err(|e| e.to_string())?;
    }
    std::fs::rename(&staging, &target).map_err(|e| e.to_string())?;
    if !wine.is_file() {
        return Err(format!(
            "extracted runtime does not contain {}",
            wine.display()
        ));
    }
    std::fs::write(&marker, format!("{WHISKY_ENGINE_SHA256}\n")).map_err(|e| e.to_string())?;
    Ok(RuntimeCandidate::from_wine(
        "whisky-4.8.11",
        "lab runtime (Whisky 4.8.11 engine, pinned SHA-256)",
        wine,
    ))
}

/// Locate winetricks and the companion extraction tools. Preference:
/// explicit flag, `WINETRICKS` env, PATH, then the bundle shipped inside
/// an installed Kegworks wrapper (read-only fallback).
pub fn find_winetricks(explicit: Option<&Path>) -> Option<(PathBuf, Vec<PathBuf>)> {
    let mut path_dirs = Vec::new();
    let candidate = if let Some(p) = explicit {
        Some(p.to_path_buf())
    } else if let Ok(v) = std::env::var("WINETRICKS") {
        if v.trim().is_empty() {
            None
        } else {
            Some(PathBuf::from(v.trim()))
        }
    } else {
        let mut found = None;
        if let Ok(path_var) = std::env::var("PATH") {
            for dir in path_var.split(':') {
                let p = Path::new(dir).join("winetricks");
                if p.is_file() {
                    found = Some(p);
                    break;
                }
            }
        }
        if found.is_none() {
            let keg = PathBuf::from(
                "/Applications/osu-kegworks.app/Contents/KegworksConfig.app/Contents/Resources",
            );
            let p = keg.join("winetricks");
            if p.is_file() {
                path_dirs.push(keg);
                found = Some(p);
            }
        }
        found
    }?;
    if let Some(parent) = candidate.parent() {
        if parent.join("cabextract").is_file() && parent.join("7za").is_file() {
            path_dirs.push(parent.to_path_buf());
        }
    }
    Some((candidate, path_dirs))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovers_without_touching_home_prefix() {
        let dir = tempfile::tempdir().unwrap();
        let paths = LabPaths::new(dir.path());
        std::fs::create_dir_all(paths.runtime_dir()).unwrap();
        let fake = paths.runtime_dir().join("custom/Libraries/Wine/bin/wine");
        std::fs::create_dir_all(fake.parent().unwrap()).unwrap();
        std::fs::write(&fake, "not a real binary").unwrap();
        let found = discover(&paths);
        assert!(found.iter().any(|c| c.wine == fake));
        assert!(found.iter().any(|c| c.name == "custom"));
    }

    #[test]
    fn kegworks_env_is_derived_from_bundle_path() {
        let env = kegworks_env(Path::new(
            "/Applications/osu-kegworks.app/Contents/SharedSupport/wine/bin/wine",
        ));
        assert_eq!(env.len(), 2);
        assert_eq!(env[0].0, "DYLD_FALLBACK_LIBRARY_PATH");
        assert!(env[0].1.ends_with("Contents/Frameworks"));
        let none = kegworks_env(Path::new("/opt/wine/bin/wine"));
        assert!(none.is_empty());
    }

    #[test]
    fn pinned_engine_constants_are_nonempty() {
        assert_eq!(WHISKY_ENGINE_SHA256.len(), 64);
        assert!(WHISKY_ENGINE_URL.starts_with("https://github.com/frankea/Whisky/"));
    }
}
