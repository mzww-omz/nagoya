//! Client settings, data paths and atomic persistence.
//!
//! Settings live under the client data directory (`NAGOYA_CLIENT_DATA_DIR`
//! if set, otherwise `~/.nagoya-client`). Writes are atomic (temp + rename)
//! with a rotating backup. Unknown/missing fields fall back to documented
//! defaults (never silently zeroing values).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Resolved filesystem paths for the client's local data.
#[derive(Debug, Clone)]
pub struct ClientPaths {
    /// Root data directory.
    pub root: PathBuf,
    /// `settings.toml`.
    pub settings_file: PathBuf,
    /// `motion.toml` (motion config store).
    pub motion_file: PathBuf,
    /// Local song library directory.
    pub library_dir: PathBuf,
    /// Imported user skins (`.osk` files or folders).
    pub skins_dir: PathBuf,
    /// Recorded native replays.
    pub replays_dir: PathBuf,
}

impl ClientPaths {
    /// Computes paths under the selected root.
    pub fn from_root(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        Self {
            settings_file: root.join("settings.toml"),
            motion_file: root.join("motion.toml"),
            library_dir: root.join("library"),
            skins_dir: root.join("skins"),
            replays_dir: root.join("replays"),
            root,
        }
    }

    /// Default root: `NAGOYA_CLIENT_DATA_DIR`, else `$HOME/.nagoya-client`
    /// (or `$USERPROFILE/.nagoya-client` on Windows), else current dir.
    pub fn default_root() -> PathBuf {
        if let Ok(dir) = std::env::var("NAGOYA_CLIENT_DATA_DIR") {
            if !dir.trim().is_empty() {
                return PathBuf::from(dir);
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            if !home.trim().is_empty() {
                return PathBuf::from(home).join(".nagoya-client");
            }
        }
        if let Ok(profile) = std::env::var("USERPROFILE") {
            if !profile.trim().is_empty() {
                return PathBuf::from(profile).join(".nagoya-client");
            }
        }
        PathBuf::from(".nagoya-client")
    }

    /// Creates all managed directories.
    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.root)?;
        std::fs::create_dir_all(&self.library_dir)?;
        std::fs::create_dir_all(&self.skins_dir)?;
        std::fs::create_dir_all(&self.replays_dir)?;
        Ok(())
    }
}

/// User settings (original nagoya! defaults; all fields tolerate absence).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Master volume multiplier `0.0..=1.0`.
    pub master_volume: f32,
    /// Music volume multiplier `0.0..=1.0`.
    pub music_volume: f32,
    /// Effects/hitsound volume multiplier `0.0..=1.0`.
    pub effects_volume: f32,
    /// Audio offset in milliseconds (positive shifts beatmap timing
    /// earlier relative to wall clock).
    pub audio_offset_ms: i32,
    /// Logical UI scale multiplier `0.75..=2.0`.
    pub ui_scale: f32,
    /// Prefer `@2x` HD skin assets when available.
    pub high_resolution: bool,
    /// Selected user skin name (`"default"` for the generated original).
    pub selected_skin: String,
    /// Compatibility profile for importing user skins
    /// (`strict` / `legacy-public` / `lazer-reference` / `stable-compat`).
    pub skin_profile: String,
    /// Allow beatmap-local skin textures.
    pub beatmap_skins: bool,
    /// Allow beatmap-local `[Colours]`.
    pub beatmap_colours: bool,
    /// Allow beatmap-local hitsound samples.
    pub beatmap_hitsounds: bool,
    /// Window width in physical pixels (initial/default).
    pub window_width: u32,
    /// Window height in physical pixels (initial/default).
    pub window_height: u32,
    /// Last selected song id (library context preservation).
    pub last_song: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            master_volume: 0.8,
            music_volume: 0.7,
            effects_volume: 0.8,
            audio_offset_ms: 0,
            ui_scale: 1.0,
            high_resolution: true,
            selected_skin: "default".to_string(),
            skin_profile: "stable-compat".to_string(),
            beatmap_skins: true,
            beatmap_colours: true,
            beatmap_hitsounds: true,
            window_width: 1280,
            window_height: 800,
            last_song: String::new(),
        }
    }
}

impl Settings {
    /// Clamps out-of-range values after loading.
    pub fn normalize(&mut self) {
        self.master_volume = sanitize_unit(self.master_volume, 0.8);
        self.music_volume = sanitize_unit(self.music_volume, 0.7);
        self.effects_volume = sanitize_unit(self.effects_volume, 0.8);
        self.audio_offset_ms = self.audio_offset_ms.clamp(-250, 250);
        self.ui_scale = if self.ui_scale.is_finite() {
            self.ui_scale.clamp(0.75, 2.0)
        } else {
            1.0
        };
        if self.window_width < 640 || self.window_width > 7680 {
            self.window_width = 1280;
        }
        if self.window_height < 480 || self.window_height > 4320 {
            self.window_height = 800;
        }
        if self.skin_profile.is_empty() {
            self.skin_profile = "stable-compat".to_string();
        }
        if self.selected_skin.is_empty() {
            self.selected_skin = "default".to_string();
        }
    }

    /// Latency/offset in nanoseconds.
    pub fn audio_offset_ns(&self) -> i64 {
        i64::from(self.audio_offset_ms) * 1_000_000
    }
}

fn sanitize_unit(v: f32, default: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        default
    }
}

/// Loads settings, returning defaults plus warnings when missing/corrupt.
pub fn load_settings(path: &Path) -> (Settings, Vec<String>) {
    let mut warnings = Vec::new();
    if !path.exists() {
        return (Settings::default(), warnings);
    }
    match std::fs::read_to_string(path) {
        Ok(text) => match toml::from_str::<Settings>(&text) {
            Ok(mut s) => {
                s.normalize();
                (s, warnings)
            }
            Err(err) => {
                warnings.push(format!(
                    "settings file is corrupt ({err}); trying backup or defaults"
                ));
                let backup = path.with_extension("bak.toml");
                if let Ok(b) = std::fs::read_to_string(&backup) {
                    if let Ok(mut s) = toml::from_str::<Settings>(&b) {
                        s.normalize();
                        warnings.push("recovered settings from backup".to_string());
                        return (s, warnings);
                    }
                }
                (Settings::default(), warnings)
            }
        },
        Err(err) => {
            warnings.push(format!("cannot read settings: {err}; using defaults"));
            (Settings::default(), warnings)
        }
    }
}

/// Atomically saves settings (temp file + rename, rotating previous file).
pub fn save_settings(path: &Path, settings: &Settings) -> Result<(), String> {
    let text = toml::to_string_pretty(settings).map_err(|e| e.to_string())?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let temp = path.with_extension("tmp");
    {
        use std::io::Write;
        let mut file = std::fs::File::create(&temp).map_err(|e| e.to_string())?;
        file.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
        file.sync_all().map_err(|e| e.to_string())?;
    }
    if path.exists() {
        let backup = path.with_extension("bak.toml");
        let _ = std::fs::copy(path, &backup);
    }
    std::fs::rename(&temp, path).map_err(|e| e.to_string())
}

/// Parses a skin profile name (falls back to stable-compat).
pub fn parse_skin_profile(name: &str) -> nagoya_client_skin::config::CompatibilityProfile {
    use nagoya_client_skin::config::CompatibilityProfile;
    CompatibilityProfile::parse(name).unwrap_or(CompatibilityProfile::StableCompat)
}

/// Cycles to the next skin compatibility profile name.
pub fn next_skin_profile(name: &str) -> &'static str {
    use nagoya_client_skin::config::CompatibilityProfile as P;
    let all = P::ALL;
    let idx = all
        .iter()
        .position(|p| p.as_str() == name)
        .unwrap_or(all.len() - 1);
    all[(idx + 1) % all.len()].as_str()
}
