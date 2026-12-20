//! Persistent runtime manifest for an isolated laboratory root.
//!
//! Records only versions, hashes, paths and capabilities. Never records
//! credentials or configuration contents.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::paths::LabPaths;
use crate::profiles::Profile;

pub const MANIFEST_SCHEMA: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RuntimeInfo {
    pub name: String,
    pub source: String,
    pub wine: String,
    pub wine_version: String,
    pub wineserver: String,
    pub arch: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ClientInfo {
    pub osu_dir: String,
    pub exe_sha256: String,
    pub exe_size: u64,
    #[serde(default)]
    pub auth_sha256: Option<String>,
    #[serde(default)]
    pub version_notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HostRecord {
    pub os_version: String,
    pub arch: String,
    pub apple_silicon: bool,
    pub rosetta_available: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Manifest {
    pub schema: u32,
    pub profile: String,
    pub created_at: String,
    pub updated_at: String,
    pub root: String,
    pub prefix: String,
    pub host: HostRecord,
    pub runtime: RuntimeInfo,
    pub client: ClientInfo,
    pub profile_snapshot: Profile,
    #[serde(default)]
    pub dependencies: Dependencies,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct Dependencies {
    pub dotnet48: bool,
    pub gdiplus: bool,
    pub lab_ca_trusted: bool,
}

impl Manifest {
    pub fn load(paths: &LabPaths) -> Result<Self, String> {
        let text = std::fs::read_to_string(paths.manifest())
            .map_err(|e| format!("cannot read manifest {}: {e}", paths.manifest().display()))?;
        serde_json::from_str(&text).map_err(|e| format!("invalid manifest: {e}"))
    }

    pub fn save(&self, paths: &LabPaths) -> Result<(), String> {
        std::fs::create_dir_all(&paths.root).map_err(|e| e.to_string())?;
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        let tmp = paths.manifest().with_extension("json.tmp");
        std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, paths.manifest()).map_err(|e| e.to_string())?;
        Ok(())
    }
}

/// Compute SHA-256 hex digest of a file (streamed).
pub fn sha256_file(path: &Path) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    let mut file =
        std::fs::File::open(path).map_err(|e| format!("open {}: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    std::io::copy(&mut file, &mut hasher).map_err(|e| format!("hash {}: {e}", path.display()))?;
    Ok(hex_lower(&hasher.finalize()))
}

pub fn sha256_bytes(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex_lower(&hasher.finalize())
}

fn hex_lower(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(s, "{b:02x}");
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_are_stable_known_vectors() {
        assert_eq!(
            sha256_bytes(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("f");
        std::fs::write(&p, b"abc").unwrap();
        assert_eq!(sha256_file(&p).unwrap(), sha256_bytes(b"abc"));
    }

    #[test]
    fn manifest_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let paths = LabPaths::new(dir.path());
        let m = Manifest {
            schema: MANIFEST_SCHEMA,
            profile: "stock".into(),
            created_at: "t".into(),
            updated_at: "t".into(),
            root: paths.root.display().to_string(),
            prefix: paths.prefix().display().to_string(),
            host: HostRecord {
                os_version: "27".into(),
                arch: "arm64".into(),
                apple_silicon: true,
                rosetta_available: true,
            },
            runtime: RuntimeInfo {
                name: "whisky-4.8.11".into(),
                source: "test".into(),
                wine: "/x/wine".into(),
                wine_version: "wine-11.19".into(),
                wineserver: "/x/wineserver".into(),
                arch: "x86_64".into(),
            },
            client: ClientInfo {
                osu_dir: "/x".into(),
                exe_sha256: "abc".into(),
                exe_size: 1,
                auth_sha256: None,
                version_notes: None,
            },
            profile_snapshot: Profile::builtin("stock").unwrap(),
            dependencies: Dependencies::default(),
        };
        m.save(&paths).unwrap();
        let loaded = Manifest::load(&paths).unwrap();
        assert_eq!(loaded, m);
    }
}
