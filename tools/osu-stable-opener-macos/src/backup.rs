//! Configuration backup, integrity checking and recovery.
//!
//! osu!stable keeps global settings/checksums in `osu!.cfg` and
//! per-user settings (including a credential digest when the user opted
//! into saving it) in `osu!.<name>.cfg`. Killed instances can leave
//! checksum lines truncated, which sends the updater into re-update
//! loops. Backups copy files verbatim with owner-only permissions and
//! never log file contents.

use std::path::{Path, PathBuf};

/// Configuration files managed by the opener (relative to osu dir).
pub fn cfg_files(osu_dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let Ok(entries) = std::fs::read_dir(osu_dir) else {
        return files;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let is_cfg = name == "osu!.cfg" || (name.starts_with("osu!.") && name.ends_with(".cfg"));
        if is_cfg {
            files.push(entry.path());
        }
    }
    files.sort();
    files
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CfgIntegrity {
    pub path: PathBuf,
    pub bytes: u64,
    pub lines: usize,
    pub intact: bool,
    pub reason: Option<String>,
}

/// Integrity heuristic: non-empty, valid UTF-8, no NUL bytes, ends with
/// newline. This mirrors the failure mode observed in earlier lab work.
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Backup {
    pub id: String,
    pub dir: PathBuf,
    pub files: Vec<String>,
}

pub fn create_backup(osu_dir: &Path, backups_root: &Path, id: &str) -> std::io::Result<Backup> {
    let dir = backups_root.join(id);
    std::fs::create_dir_all(&dir)?;
    restrict_dir(&dir);
    let mut files = Vec::new();
    for cfg in cfg_files(osu_dir) {
        let Some(name) = cfg.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let dst = dir.join(name);
        std::fs::copy(&cfg, &dst)?;
        restrict_file(&dst);
        files.push(name.to_owned());
    }
    files.sort();
    Ok(Backup {
        id: id.to_owned(),
        dir,
        files,
    })
}

fn restrict_dir(dir: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    }
    #[cfg(not(unix))]
    let _ = dir;
}

fn restrict_file(file: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    let _ = file;
}

pub fn list_backups(backups_root: &Path) -> Vec<Backup> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(backups_root) else {
        return out;
    };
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
    out.sort_by(|a, b| b.id.cmp(&a.id));
    out
}

pub fn prune_backups(backups_root: &Path, keep: usize) -> std::io::Result<Vec<String>> {
    let backups = list_backups(backups_root);
    let mut removed = Vec::new();
    for backup in backups.iter().skip(keep) {
        std::fs::remove_dir_all(&backup.dir)?;
        removed.push(backup.id.clone());
    }
    Ok(removed)
}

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
        restrict_file(&osu_dir.join(name));
        restored.push(name.clone());
    }
    Ok(restored)
}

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
    fn only_osu_cfg_files_are_managed() {
        let dir = tempfile::tempdir().unwrap();
        write_cfg(dir.path(), "osu!.cfg", "a = b\n");
        write_cfg(dir.path(), "osu!.tester.cfg", "Username = x\n");
        write_cfg(dir.path(), "network.log", "no\n");
        write_cfg(dir.path(), "osu!.db", "binary\n");
        let names: Vec<String> = cfg_files(dir.path())
            .iter()
            .map(|p| p.file_name().unwrap().to_str().unwrap().to_owned())
            .collect();
        assert_eq!(names, vec!["osu!.cfg", "osu!.tester.cfg"]);
    }

    #[test]
    fn detects_truncation_empty_nul_and_healthy() {
        let dir = tempfile::tempdir().unwrap();
        let ok = write_cfg(dir.path(), "osu!.cfg", "a = 1\n");
        assert!(check_integrity(&ok).unwrap().intact);
        let trunc = write_cfg(dir.path(), "osu!.x.cfg", "a = 1");
        let i = check_integrity(&trunc).unwrap();
        assert!(!i.intact);
        assert!(i.reason.unwrap().contains("trailing newline"));
        let empty = write_cfg(dir.path(), "osu!.e.cfg", "");
        assert!(!check_integrity(&empty).unwrap().intact);
        let nul = dir.path().join("osu!.n.cfg");
        std::fs::write(&nul, b"a\0b\n").unwrap();
        assert!(!check_integrity(&nul).unwrap().intact);
    }

    #[test]
    fn backup_restore_and_prune_round_trip() {
        let osu = tempfile::tempdir().unwrap();
        let backups = tempfile::tempdir().unwrap();
        write_cfg(osu.path(), "osu!.cfg", "a = 1\n");
        let b1 = create_backup(osu.path(), backups.path(), "2026-01-01-000000").unwrap();
        assert_eq!(b1.files, vec!["osu!.cfg"]);
        write_cfg(osu.path(), "osu!.cfg", "truncated");
        let restored = restore_backup(osu.path(), &b1).unwrap();
        assert_eq!(restored, vec!["osu!.cfg"]);
        assert!(
            check_integrity(&osu.path().join("osu!.cfg"))
                .unwrap()
                .intact
        );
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
        std::fs::write(backup.dir.join("osu!.cfg"), "bad").unwrap();
        assert!(restore_backup(osu.path(), &backup).is_err());
    }
}
