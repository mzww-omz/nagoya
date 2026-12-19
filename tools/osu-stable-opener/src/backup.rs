//! Configuration backup, integrity checking and recovery.
//!
//! Lessons from the client lab (2026-12-19):
//! - Killed osu!stable instances leave `osu!.cfg` checksum lines
//!   (`h_<dll> = <md5>`) **truncated mid-write**, which sends the
//!   updater into re-update loops on the next launch.
//! - User configuration (`osu!.<name>.cfg`) stores credential
//!   material (password MD5). Backups therefore copy files wholesale
//!   and **never log their contents** — only sizes and line counts.

use std::path::{Path, PathBuf};

/// Configuration files managed by this tool (relative to the osu!
/// directory). `osu!.*.cfg` covers per-user configs.
pub fn cfg_files(osu_dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    if let Ok(entries) = std::fs::read_dir(osu_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            let is_cfg =
                name == "osu!.cfg" || (name.starts_with("osu!.") && name.ends_with(".cfg"));
            if is_cfg {
                files.push(entry.path());
            }
        }
    }
    files.sort();
    files
}

/// Integrity heuristic for a configuration file.
///
/// A healthy cfg is non-empty, valid UTF-8, contains no NUL bytes and
/// ends with a newline. A cfg truncated by a killed process fails at
/// least the trailing-newline check in practice (observed 2026-12-19).
/// This is a heuristic, not a parse: osu! cfg syntax is not fully
/// documented.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CfgIntegrity {
    pub path: PathBuf,
    pub bytes: u64,
    pub lines: usize,
    pub intact: bool,
    /// Human-readable reason when not intact (never file content).
    pub reason: Option<String>,
}

pub fn check_integrity(path: &Path) -> std::io::Result<CfgIntegrity> {
    let bytes = std::fs::read(path)?;
    let intact_utf8 = std::str::from_utf8(&bytes).is_ok();
    let has_nul = bytes.contains(&0);
    let ends_with_newline = bytes.last() == Some(&b'\n');
    let non_empty = !bytes.is_empty();
    let lines = bytes.iter().filter(|&&b| b == b'\n').count();

    let mut reason = None;
    if !non_empty {
        reason = Some("empty file".to_owned());
    } else if !intact_utf8 {
        reason = Some("not valid UTF-8".to_owned());
    } else if has_nul {
        reason = Some("contains NUL bytes".to_owned());
    } else if !ends_with_newline {
        reason = Some("missing trailing newline (truncated write?)".to_owned());
    }

    Ok(CfgIntegrity {
        path: path.to_path_buf(),
        bytes: bytes.len() as u64,
        lines,
        intact: reason.is_none(),
        reason,
    })
}

/// A configuration backup set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Backup {
    /// Backup identifier (directory name, timestamp-based).
    pub id: String,
    pub dir: PathBuf,
    pub files: Vec<String>,
}

/// Create a backup of all cfg files into `backups_root/<id>`.
/// Returns the backup descriptor. File contents are copied verbatim.
pub fn create_backup(osu_dir: &Path, backups_root: &Path, id: &str) -> std::io::Result<Backup> {
    let dir = backups_root.join(id);
    std::fs::create_dir_all(&dir)?;
    let mut files = Vec::new();
    for cfg in cfg_files(osu_dir) {
        let Some(name) = cfg.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        std::fs::copy(&cfg, dir.join(name))?;
        files.push(name.to_owned());
    }
    files.sort();
    Ok(Backup {
        id: id.to_owned(),
        dir,
        files,
    })
}

/// List existing backups, newest first.
pub fn list_backups(backups_root: &Path) -> Vec<Backup> {
    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir(backups_root) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let Some(id) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let mut files: Vec<String> = cfg_files(&path)
                .iter()
                .filter_map(|p| p.file_name().and_then(|n| n.to_str()).map(str::to_owned))
                .collect();
            files.sort();
            out.push(Backup {
                id: id.to_owned(),
                dir: path,
                files,
            });
        }
    }
    out.sort_by(|a, b| b.id.cmp(&a.id));
    out
}

/// Delete oldest backups beyond `keep` (retention bound).
pub fn prune_backups(backups_root: &Path, keep: usize) -> std::io::Result<Vec<String>> {
    let backups = list_backups(backups_root);
    let mut removed = Vec::new();
    for backup in backups.iter().skip(keep) {
        std::fs::remove_dir_all(&backup.dir)?;
        removed.push(backup.id.clone());
    }
    Ok(removed)
}

/// Restore cfg files from a backup into the osu! directory. Only
/// files present in the backup are restored; the backup itself is
/// integrity-checked first and refused when corrupt.
pub fn restore_backup(osu_dir: &Path, backup: &Backup) -> std::io::Result<Vec<String>> {
    for name in &backup.files {
        let src = backup.dir.join(name);
        let integrity = check_integrity(&src)?;
        if !integrity.intact {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!(
                    "backup file {name} failed integrity check: {:?}",
                    integrity.reason
                ),
            ));
        }
    }
    let mut restored = Vec::new();
    for name in &backup.files {
        std::fs::copy(backup.dir.join(name), osu_dir.join(name))?;
        restored.push(name.clone());
    }
    Ok(restored)
}

/// Timestamp-based backup id (UTC, second precision, filesystem-safe).
pub fn backup_id_now() -> String {
    crate::eventlog::utc_now_iso()
        .replace([':', '-'], "")
        .replace('T', "-")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_cfg(dir: &Path, name: &str, content: &str) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, content).unwrap();
        path
    }

    #[test]
    fn cfg_discovery_matches_osu_configs_only() {
        let dir = tempfile::tempdir().unwrap();
        write_cfg(dir.path(), "osu!.cfg", "a = b\n");
        write_cfg(dir.path(), "osu!.coder.cfg", "Username = x\n");
        write_cfg(dir.path(), "other.cfg", "no\n");
        write_cfg(dir.path(), "osu!.exe", "binary\n");
        let names: Vec<String> = cfg_files(dir.path())
            .iter()
            .map(|p| p.file_name().unwrap().to_str().unwrap().to_owned())
            .collect();
        assert_eq!(names, vec!["osu!.cfg", "osu!.coder.cfg"]);
    }

    #[test]
    fn integrity_accepts_healthy_cfg() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_cfg(dir.path(), "osu!.cfg", "a = b\nc = d\n");
        let integrity = check_integrity(&path).unwrap();
        assert!(integrity.intact);
        assert_eq!(integrity.lines, 2);
    }

    #[test]
    fn integrity_detects_truncated_write() {
        let dir = tempfile::tempdir().unwrap();
        // Killed mid-write: no trailing newline.
        let path = write_cfg(dir.path(), "osu!.cfg", "a = b\nh_osu!.dll = abc");
        let integrity = check_integrity(&path).unwrap();
        assert!(!integrity.intact);
        assert_eq!(
            integrity.reason.as_deref(),
            Some("missing trailing newline (truncated write?)")
        );
    }

    #[test]
    fn integrity_detects_empty_and_nul() {
        let dir = tempfile::tempdir().unwrap();
        let empty = write_cfg(dir.path(), "osu!.cfg", "");
        assert!(!check_integrity(&empty).unwrap().intact);
        let nul = dir.path().join("osu!.x.cfg");
        std::fs::write(&nul, b"a\0b\n").unwrap();
        assert!(!check_integrity(&nul).unwrap().intact);
    }

    #[test]
    fn backup_restore_round_trip_and_prune() {
        let osu = tempfile::tempdir().unwrap();
        let backups = tempfile::tempdir().unwrap();
        write_cfg(osu.path(), "osu!.cfg", "a = 1\n");

        let b1 = create_backup(osu.path(), backups.path(), "2026-01-01-000000").unwrap();
        assert_eq!(b1.files, vec!["osu!.cfg"]);

        // Corrupt the live cfg, then restore.
        write_cfg(osu.path(), "osu!.cfg", "truncated");
        let restored = restore_backup(osu.path(), &b1).unwrap();
        assert_eq!(restored, vec!["osu!.cfg"]);
        assert!(
            check_integrity(&osu.path().join("osu!.cfg"))
                .unwrap()
                .intact
        );

        // Retention: keep only the newest 2 of 3.
        create_backup(osu.path(), backups.path(), "2026-01-02-000000").unwrap();
        create_backup(osu.path(), backups.path(), "2026-01-03-000000").unwrap();
        let removed = prune_backups(backups.path(), 2).unwrap();
        assert_eq!(removed, vec!["2026-01-01-000000"]);
        assert_eq!(list_backups(backups.path()).len(), 2);
    }

    #[test]
    fn restore_refuses_corrupt_backup() {
        let osu = tempfile::tempdir().unwrap();
        let backups = tempfile::tempdir().unwrap();
        write_cfg(osu.path(), "osu!.cfg", "a = 1\n");
        let backup = create_backup(osu.path(), backups.path(), "b1").unwrap();
        // Corrupt the backup copy itself.
        std::fs::write(backup.dir.join("osu!.cfg"), "broken").unwrap();
        assert!(restore_backup(osu.path(), &backup).is_err());
    }
}
