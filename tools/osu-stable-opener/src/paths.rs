//! Installation layout and Wine runtime discovery.
//!
//! Everything the tool touches lives under one Wine prefix; no global
//! system state (DNS, hosts files, system trust stores, security
//! settings) is ever modified.

use std::path::{Path, PathBuf};

/// Resolved installation layout for one isolated osu!stable prefix.
#[derive(Debug, Clone)]
pub struct Install {
    /// Wine prefix root (contains `drive_c`).
    pub prefix: PathBuf,
    /// The osu! installation directory inside the prefix.
    pub osu_dir: PathBuf,
    /// Wine binary used for launches.
    pub wine: PathBuf,
}

impl Install {
    /// Locate the osu! directory inside a prefix:
    /// `drive_c/users/*/AppData/Local/osu!` (first match), or an
    /// explicit override.
    pub fn locate_osu_dir(prefix: &Path, override_dir: Option<&Path>) -> Option<PathBuf> {
        if let Some(dir) = override_dir {
            return Some(dir.to_path_buf());
        }
        let users = prefix.join("drive_c").join("users");
        let Ok(entries) = std::fs::read_dir(&users) else {
            return None;
        };
        let mut candidates: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .map(|u| u.join("AppData").join("Local").join("osu!"))
            .filter(|p| p.is_dir())
            .collect();
        candidates.sort();
        candidates.into_iter().next()
    }

    /// True when the prefix looks like a Wine prefix.
    pub fn prefix_looks_valid(prefix: &Path) -> bool {
        prefix.join("drive_c").is_dir()
    }

    /// Logs directory inside the osu! installation.
    pub fn logs_dir(&self) -> PathBuf {
        self.osu_dir.join("Logs")
    }

    /// Tool working directory (event log, Wine output capture,
    /// backups) — a sibling of the osu! directory, inside the prefix.
    pub fn tool_dir(&self) -> PathBuf {
        self.osu_dir
            .parent()
            .map(|p| p.join("osu-stable-opener"))
            .unwrap_or_else(|| self.osu_dir.join("osu-stable-opener"))
    }

    /// Backups directory inside the tool directory.
    pub fn backups_dir(&self) -> PathBuf {
        self.tool_dir().join("backups")
    }
}

/// Candidate Wine binaries in priority order (lesson: wine-staging
/// was preferred in the lab; wine-stable is the fallback).
pub const WINE_CANDIDATES: &[&str] = &[
    "/opt/wine-staging/bin/wine",
    "/opt/wine-stable/bin/wine",
    "/usr/bin/wine",
    "/usr/local/bin/wine",
];

/// Resolve the Wine binary: explicit override, `WINE_BIN` env, then
/// the candidate list, then `PATH` lookup.
pub fn resolve_wine(explicit: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = explicit {
        return Some(p.to_path_buf());
    }
    if let Ok(env) = std::env::var("WINE_BIN") {
        if !env.is_empty() {
            return Some(PathBuf::from(env));
        }
    }
    for candidate in WINE_CANDIDATES {
        let path = PathBuf::from(candidate);
        if path.is_file() {
            return Some(path);
        }
    }
    // PATH lookup.
    let path_var = std::env::var("PATH").ok()?;
    for dir in path_var.split(':') {
        let candidate = Path::new(dir).join("wine");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// Make a path absolute (canonicalize when it exists). Wine requires
/// an absolute `WINEPREFIX`; relative paths are rejected at launch.
pub fn absolutize(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| {
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            std::env::current_dir()
                .map(|cwd| cwd.join(path))
                .unwrap_or_else(|_| path.to_path_buf())
        }
    })
}

/// Query the Wine version string (`wine --version`).
pub fn wine_version(wine: &Path) -> Option<String> {
    let output = std::process::Command::new(wine)
        .arg("--version")
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8(output.stdout)
        .ok()
        .map(|s| s.trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locates_osu_dir_in_prefix_layout() {
        let prefix = tempfile::tempdir().unwrap();
        let osu = prefix.path().join("drive_c/users/coder/AppData/Local/osu!");
        std::fs::create_dir_all(&osu).unwrap();
        std::fs::write(osu.join("osu!.exe"), "x").unwrap();
        let found = Install::locate_osu_dir(prefix.path(), None).unwrap();
        assert_eq!(found, osu);
    }

    #[test]
    fn override_wins_and_missing_layout_returns_none() {
        let prefix = tempfile::tempdir().unwrap();
        assert!(Install::locate_osu_dir(prefix.path(), None).is_none());
        let custom = tempfile::tempdir().unwrap();
        assert_eq!(
            Install::locate_osu_dir(prefix.path(), Some(custom.path())).unwrap(),
            custom.path()
        );
    }

    #[test]
    fn prefix_validity_requires_drive_c() {
        let prefix = tempfile::tempdir().unwrap();
        assert!(!Install::prefix_looks_valid(prefix.path()));
        std::fs::create_dir_all(prefix.path().join("drive_c")).unwrap();
        assert!(Install::prefix_looks_valid(prefix.path()));
    }

    #[test]
    fn absolutize_makes_relative_paths_absolute() {
        let dir = tempfile::tempdir().unwrap();
        let rel = dir.path().strip_prefix("/").unwrap();
        let abs = absolutize(rel);
        assert!(abs.is_absolute());
        // Existing paths canonicalize to themselves.
        assert_eq!(absolutize(dir.path()), dir.path().canonicalize().unwrap());
    }

    #[test]
    fn explicit_wine_override_wins() {
        let p = Path::new("/nonexistent/wine");
        assert_eq!(resolve_wine(Some(p)), Some(p.to_path_buf()));
    }
}
