//! Atomic, versioned motion config persistence (motion-system.md §8, MT-09).
//!
//! - Schema versioned (`schema = 1`), defaults live in code and only
//!   deltas are stored.
//! - Unknown top-level keys are preserved with a load warning.
//! - Writes are atomic (temp file + fsync + rename) with backup rotation.
//! - A corrupt main file is recovered from its backup and reported.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::config::MotionConfig;

/// Current persistence schema version.
pub const MOTION_SCHEMA_VERSION: u32 = 1;

/// Top-level config keys owned by the schema (everything else is preserved
/// as an unknown forward-compatible key).
const KNOWN_CONFIG_KEYS: &[&str] = &[
    "profile",
    "speed_multiplier",
    "reduced_motion",
    "flash_suppression",
    "resume_on_focus",
    "categories",
    "combo_milestones",
    "curve_overrides",
];

/// Persistence errors.
#[derive(Debug, thiserror::Error)]
pub enum PersistenceError {
    /// Filesystem failure.
    #[error("motion config I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// Main file and backup are both unreadable/corrupt.
    #[error("motion config corrupt and no valid backup: {0}")]
    Corrupt(String),
    /// Serialization failure.
    #[error("motion config serialization failed: {0}")]
    Serialize(String),
}

/// Result of a successful atomic save.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveOutcome {
    /// Bytes written to the active file.
    pub bytes: usize,
    /// Whether the previous file was rotated to backup.
    pub backup_written: bool,
    /// Number of preserved unknown keys.
    pub preserved_unknown_keys: usize,
    /// Non-fatal load/save warnings (unknown keys, future schema, recovery).
    pub warnings: Vec<String>,
}

type LoadedDoc = (MotionConfig, Vec<String>, BTreeMap<String, toml::Value>);

/// Atomic motion-config store bound to a file path.
#[derive(Debug, Clone)]
pub struct MotionConfigStore {
    path: PathBuf,
    backup_path: PathBuf,
    temp_path: PathBuf,
    unknown: BTreeMap<String, toml::Value>,
    warnings: Vec<String>,
}

impl MotionConfigStore {
    /// Creates a store for `path` (`motion.toml` typically).
    pub fn new(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let backup_path = path.with_extension("bak.toml");
        let temp_path = path.with_extension("tmp");
        Self {
            path,
            backup_path,
            temp_path,
            unknown: BTreeMap::new(),
            warnings: Vec::new(),
        }
    }

    /// The active configuration path.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Warnings collected during the last load/save.
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    /// Unknown keys preserved for round-trip.
    pub fn unknown_keys(&self) -> &BTreeMap<String, toml::Value> {
        &self.unknown
    }

    /// Loads the configuration; missing files yield defaults, corrupt files
    /// fall back to the valid backup.
    pub fn load(&mut self) -> Result<MotionConfig, PersistenceError> {
        self.warnings.clear();
        self.unknown.clear();
        if !self.path.exists() {
            return Ok(MotionConfig::default());
        }
        match self.read_doc(&self.path) {
            Ok((motion, warnings, unknown)) => {
                self.unknown = unknown;
                self.warnings.extend(warnings);
                Ok(motion)
            }
            Err(primary_err) => {
                if !self.backup_path.exists() {
                    return Err(PersistenceError::Corrupt(primary_err));
                }
                match self.read_doc(&self.backup_path) {
                    Ok((motion, mut warnings, unknown)) => {
                        warnings.insert(
                            0,
                            format!(
                                "main motion config was corrupt ({primary_err}); recovered from backup"
                            ),
                        );
                        self.unknown = unknown;
                        self.warnings.extend(warnings);
                        Ok(motion)
                    }
                    Err(backup_err) => Err(PersistenceError::Corrupt(format!(
                        "primary: {primary_err}; backup: {backup_err}"
                    ))),
                }
            }
        }
    }

    fn read_doc(&self, path: &Path) -> Result<LoadedDoc, String> {
        let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        let mut table: toml::Table = toml::from_str(&text).map_err(|e| e.to_string())?;
        let mut warnings = Vec::new();
        let schema = table
            .remove("schema")
            .and_then(|v| v.as_integer())
            .unwrap_or(0);
        if schema == 0 {
            // Legacy/default schema accepted without warning.
        } else if schema > i64::from(MOTION_SCHEMA_VERSION) {
            warnings.push(format!(
                "motion config schema {schema} is newer than supported schema {MOTION_SCHEMA_VERSION}; defaults used for unknown fields"
            ));
        }
        let known = KNOWN_CONFIG_KEYS;
        let mut unknown: BTreeMap<String, toml::Value> = BTreeMap::new();
        let mut motion_table = toml::Table::new();
        for (k, v) in table {
            if known.contains(&k.as_str()) {
                motion_table.insert(k, v);
            } else {
                warnings.push(format!("unknown motion config key '{k}' preserved"));
                unknown.insert(k, v);
            }
        }
        let motion: MotionConfig = toml::Value::Table(motion_table)
            .try_into()
            .map_err(|e: toml::de::Error| e.to_string())?;
        Ok((motion, warnings, unknown))
    }

    /// Atomically saves `config` to the active path, rotating the previous
    /// file to backup first.
    pub fn save(&mut self, config: &MotionConfig) -> Result<SaveOutcome, PersistenceError> {
        let mut table = match toml::Value::try_from(config) {
            Ok(toml::Value::Table(t)) => t,
            Ok(_) => return Err(PersistenceError::Serialize("config is not a table".into())),
            Err(e) => return Err(PersistenceError::Serialize(e.to_string())),
        };
        table.insert(
            "schema".to_string(),
            toml::Value::Integer(i64::from(MOTION_SCHEMA_VERSION)),
        );
        for (k, v) in &self.unknown {
            if !KNOWN_CONFIG_KEYS.contains(&k.as_str()) {
                table.entry(k.clone()).or_insert_with(|| v.clone());
            }
        }
        let text = toml::to_string_pretty(&toml::Value::Table(table.clone()))
            .map_err(|e| PersistenceError::Serialize(e.to_string()))?;
        if let Some(parent) = self.path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        {
            use std::io::Write;
            let mut file = std::fs::File::create(&self.temp_path)?;
            file.write_all(text.as_bytes())?;
            file.sync_all()?;
        }
        let mut backup_written = false;
        if self.path.exists() {
            let backup_temp = self.backup_path.with_extension("bak.tmp");
            std::fs::copy(&self.path, &backup_temp)?;
            if let Ok(f) = std::fs::File::open(&backup_temp) {
                let _ = f.sync_all();
            }
            std::fs::rename(&backup_temp, &self.backup_path)?;
            backup_written = true;
        }
        std::fs::rename(&self.temp_path, &self.path)?;
        self.warnings.clear();
        for key in self.unknown.keys() {
            self.warnings
                .push(format!("unknown motion config key '{key}' preserved"));
        }
        Ok(SaveOutcome {
            bytes: text.len(),
            backup_written,
            preserved_unknown_keys: self.unknown.len(),
            warnings: self.warnings.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{FrontendProfile, ReducedMotion};

    fn temp_path(tag: &str) -> PathBuf {
        let mut p = std::env::temp_dir();
        let uniq = format!(
            "nagoya-motion-test-{}-{}-{}",
            std::process::id(),
            tag,
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        );
        p.push(uniq);
        p.push("motion.toml");
        p
    }

    #[test]
    fn roundtrip_unknown_keys_and_backup_recovery() {
        let path = temp_path("roundtrip");
        let mut store = MotionConfigStore::new(&path);
        assert_eq!(store.load().unwrap(), MotionConfig::default());
        let cfg = MotionConfig {
            profile: FrontendProfile::OldSkool,
            reduced_motion: ReducedMotion::Reduced,
            speed_multiplier: 1.5,
            combo_milestones: vec![50, 100],
            ..MotionConfig::default()
        };
        let first = store.save(&cfg).unwrap();
        assert_eq!(first.preserved_unknown_keys, 0);
        assert!(!first.backup_written);

        // Write a hand-edited file with an unknown top-level key.
        let raw = std::fs::read_to_string(&path).unwrap();
        let mut table: toml::Table = toml::from_str(&raw).unwrap();
        table.insert("future_setting".to_string(), toml::Value::Integer(42));
        std::fs::write(&path, toml::to_string_pretty(&table).unwrap()).unwrap();
        let mut reload = MotionConfigStore::new(&path);
        let loaded = reload.load().unwrap();
        assert_eq!(loaded, cfg);
        assert!(reload
            .warnings()
            .iter()
            .any(|w| w.contains("future_setting")));
        assert_eq!(
            reload
                .unknown_keys()
                .get("future_setting")
                .and_then(|v| v.as_integer()),
            Some(42)
        );
        // Save rotates the good current file to backup and preserves unknown.
        let second = reload.save(&loaded).unwrap();
        assert!(second.backup_written);
        assert_eq!(second.preserved_unknown_keys, 1);
        let mut verify = MotionConfigStore::new(&path);
        assert_eq!(verify.load().unwrap(), cfg);
        assert!(verify.unknown_keys().contains_key("future_setting"));

        // Corrupt the main file: recover from backup.
        std::fs::write(&path, b"this is not valid toml [[[").unwrap();
        let mut recovered = MotionConfigStore::new(&path);
        let loaded = recovered.load().unwrap();
        assert_eq!(loaded, cfg);
        assert!(recovered
            .warnings()
            .iter()
            .any(|w| w.contains("recovered from backup")));

        // Corrupt both: explicit error.
        std::fs::write(store.backup_path.clone(), b"bad").unwrap();
        assert!(matches!(
            recovered.load(),
            Err(PersistenceError::Corrupt(_))
        ));
    }

    #[test]
    fn atomic_write_leaves_previous_file_if_temp_exists() {
        let path = temp_path("atomic");
        let mut store = MotionConfigStore::new(&path);
        let cfg = MotionConfig::default();
        store.save(&cfg).unwrap();
        let original = std::fs::read_to_string(&path).unwrap();
        // Simulate a killed writer: stale partial temp file left behind.
        let temp = path.with_extension("tmp");
        std::fs::write(&temp, b"partial garbage").unwrap();
        // Active file remains valid/unchanged.
        let mut loader = MotionConfigStore::new(&path);
        assert_eq!(loader.load().unwrap(), cfg);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
        // A later save overwrites the stale temp atomically.
        store.save(&cfg).unwrap();
        assert_eq!(loader.load().unwrap(), cfg);
    }
}
