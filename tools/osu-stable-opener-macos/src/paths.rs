//! Filesystem layout for one isolated macOS laboratory root.
//!
//! Everything managed by the opener lives under a single explicit root
//! (default: `<workspace>/tools/client-lab/work/macos`, which is
//! git-ignored). No user Wine prefix, installation or system service is
//! ever modified.

use std::path::{Path, PathBuf};

pub const MARKER_FILE: &str = ".nagoya-macos-lab";
pub const DEFAULT_ROOT_ENV: &str = "NAGOYA_MACOS_LAB_ROOT";

#[derive(Debug, Clone)]
pub struct LabPaths {
    pub root: PathBuf,
}

impl LabPaths {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        let root = absolutize(&root.into());
        Self { root }
    }

    /// Resolve the root from an explicit argument, environment variable
    /// or the workspace default.
    pub fn resolve(explicit: Option<&Path>) -> Self {
        if let Some(p) = explicit {
            return Self::new(p);
        }
        if let Ok(env) = std::env::var(DEFAULT_ROOT_ENV) {
            if !env.trim().is_empty() {
                return Self::new(PathBuf::from(env));
            }
        }
        let workspace = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(|p| p.parent())
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."));
        Self::new(workspace.join("tools/client-lab/work/macos"))
    }

    pub fn marker(&self) -> PathBuf {
        self.root.join(MARKER_FILE)
    }
    pub fn manifest(&self) -> PathBuf {
        self.root.join("manifest.json")
    }
    pub fn prefix(&self) -> PathBuf {
        self.root.join("prefix")
    }
    pub fn drive_c(&self) -> PathBuf {
        self.prefix().join("drive_c")
    }
    pub fn osu_dir(&self) -> PathBuf {
        self.drive_c().join("osu!")
    }
    pub fn runtime_dir(&self) -> PathBuf {
        self.root.join("runtime")
    }
    pub fn downloads_dir(&self) -> PathBuf {
        self.runtime_dir().join("downloads")
    }
    pub fn certs_dir(&self) -> PathBuf {
        self.root.join("certs")
    }
    pub fn ca_cert(&self) -> PathBuf {
        self.certs_dir().join("lab-ca.crt")
    }
    pub fn server_cert(&self) -> PathBuf {
        self.certs_dir().join("lab-server.crt")
    }
    pub fn server_key(&self) -> PathBuf {
        self.certs_dir().join("lab-server.key")
    }
    pub fn backup_ca_key(&self) -> PathBuf {
        self.certs_dir().join("lab-ca.key")
    }
    pub fn logs_dir(&self) -> PathBuf {
        self.root.join("logs")
    }
    pub fn events_file(&self) -> PathBuf {
        self.logs_dir().join("events.jsonl")
    }
    pub fn launches_dir(&self) -> PathBuf {
        self.logs_dir().join("launches")
    }
    pub fn state_dir(&self) -> PathBuf {
        self.root.join("state")
    }
    pub fn session_file(&self) -> PathBuf {
        self.state_dir().join("session.json")
    }
    pub fn profiles_dir(&self) -> PathBuf {
        self.root.join("profiles")
    }
    pub fn backups_dir(&self) -> PathBuf {
        self.root.join("backups")
    }
    pub fn tools_dir(&self) -> PathBuf {
        self.root.join("tools")
    }
    pub fn provisioned_marker(&self) -> PathBuf {
        self.prefix().join(".nagoya-macos-provisioned")
    }
    pub fn runtime_marker(&self) -> PathBuf {
        self.runtime_dir().join(".nagoya-runtime-installed")
    }
}

/// Make a path absolute and resolve `~` minimally; canonicalize when it
/// exists so Wine rejects no relative prefixes.
pub fn absolutize(path: &Path) -> PathBuf {
    let expanded = if let Some(s) = path.to_str() {
        if let Some(rest) = s.strip_prefix("~/") {
            if let Ok(home) = std::env::var("HOME") {
                PathBuf::from(home).join(rest)
            } else {
                path.to_path_buf()
            }
        } else {
            path.to_path_buf()
        }
    } else {
        path.to_path_buf()
    };
    if let Ok(c) = std::fs::canonicalize(&expanded) {
        return c;
    }
    if expanded.is_absolute() {
        expanded
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(&expanded))
            .unwrap_or(expanded)
    }
}

/// Refuse roots that would endanger user data or system locations when
/// used with destructive operations (reset).
pub fn root_is_safe_for_reset(path: &Path) -> Result<(), String> {
    let abs = absolutize(path);
    if abs == Path::new("/") {
        return Err("refusing to reset filesystem root".into());
    }
    if let Ok(home) = std::env::var("HOME") {
        if abs == Path::new(&home) {
            return Err("refusing to reset the user home directory".into());
        }
        let protected = [
            "Applications",
            "Desktop",
            "Documents",
            "Downloads",
            "Library",
            "Pictures",
            "Music",
            "Movies",
        ];
        for p in protected {
            if abs == PathBuf::from(&home).join(p) {
                return Err(format!("refusing to reset protected directory ~/{p}"));
            }
        }
    }
    if abs.starts_with("/System") || abs.starts_with("/Library") || abs.starts_with("/Applications")
    {
        return Err("refusing to reset a system or application directory".into());
    }
    if !abs.join(MARKER_FILE).is_file() {
        return Err(format!(
            "refusing to reset {}: not marked as a Nagoya macOS lab root ({MARKER_FILE} missing)",
            abs.display()
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_contains_all_managed_paths() {
        let p = LabPaths::new("/tmp/example-root");
        assert_eq!(p.prefix(), PathBuf::from("/tmp/example-root/prefix"));
        assert_eq!(
            p.osu_dir(),
            PathBuf::from("/tmp/example-root/prefix/drive_c/osu!")
        );
        assert_eq!(
            p.events_file(),
            PathBuf::from("/tmp/example-root/logs/events.jsonl")
        );
        assert!(p.manifest().ends_with("manifest.json"));
    }

    #[test]
    fn reset_requires_marker_and_refuses_protected_paths() {
        let dir = tempfile::tempdir().unwrap();
        assert!(root_is_safe_for_reset(dir.path()).is_err());
        std::fs::write(dir.path().join(MARKER_FILE), "test").unwrap();
        assert!(root_is_safe_for_reset(dir.path()).is_ok());
        assert!(root_is_safe_for_reset(Path::new("/")).is_err());
        assert!(root_is_safe_for_reset(Path::new("/Applications")).is_err());
    }

    #[test]
    fn absolutize_expands_tilde() {
        let home = std::env::var("HOME").unwrap_or_default();
        if !home.is_empty() {
            assert!(absolutize(Path::new("~/x")).starts_with(&home));
        }
    }
}
