//! Runtime profiles: named endpoint and runtime configurations.
//!
//! Built-in profiles cover the two supported laboratory shapes:
//! - `nagoya-local`: actual Stable client pointed at the local Nagoya
//!   laboratory endpoint through the client's own `-devserver` flag and
//!   a per-prefix trusted laboratory CA.
//! - `stock`: no endpoint override (official behavior), no lab CA
//!   requirement.
//!
//! A profile can be overridden with `<root>/profiles/<name>.json`.

use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EndpointConfig {
    /// Value passed to the client's documented `-devserver` flag, if any.
    pub devserver: Option<String>,
    /// Host name used for TLS endpoint expectation and diagnostics.
    pub bancho_host: String,
    /// Local HTTP address of the Nagoya server (lab helper).
    pub server_http: String,
    /// Host port where the TLS lab proxy must listen.
    pub tls_port: u16,
    /// Whether the prefix must trust the laboratory CA.
    pub trust_lab_ca: bool,
    /// Relative/absolute CA certificate path (resolved by the opener when
    /// the value is relative to the lab root).
    pub ca_cert: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Profile {
    pub name: String,
    pub description: String,
    pub endpoint: EndpointConfig,
    /// Additional environment variables for the Wine process (no
    /// credentials). Empty by default.
    #[serde(default)]
    pub wine_env: std::collections::BTreeMap<String, String>,
    /// Required Wine engine family hint (informational/diagnostics).
    #[serde(default)]
    pub runtime_hint: Option<String>,
}

impl Profile {
    pub fn builtin(name: &str) -> Option<Self> {
        match name {
            "nagoya-local" => Some(Self {
                name: "nagoya-local".into(),
                description: "Actual Stable client against the local Nagoya laboratory endpoint"
                    .into(),
                endpoint: EndpointConfig {
                    devserver: Some("localhost".into()),
                    bancho_host: "c.localhost".into(),
                    server_http: "http://127.0.0.1:8080".into(),
                    tls_port: 443,
                    trust_lab_ca: true,
                    ca_cert: Some("certs/lab-ca.crt".into()),
                },
                wine_env: Default::default(),
                runtime_hint: Some(
                    "Wine 11.19 with CrossOver macOS patches (Whisky 4.8.11 engine)".into(),
                ),
            }),
            "stock" => Some(Self {
                name: "stock".into(),
                description: "Stock Stable client runtime without endpoint overrides".into(),
                endpoint: EndpointConfig {
                    devserver: None,
                    bancho_host: "c.ppy.sh".into(),
                    server_http: "http://127.0.0.1:8080".into(),
                    tls_port: 443,
                    trust_lab_ca: false,
                    ca_cert: None,
                },
                wine_env: Default::default(),
                runtime_hint: Some(
                    "Wine 11.19 with CrossOver macOS patches (Whisky 4.8.11 engine)".into(),
                ),
            }),
            _ => None,
        }
    }

    /// Load a profile from a JSON file or built-in name. Returns `None`
    /// for unknown names.
    pub fn load(root: &Path, name: &str) -> Option<Self> {
        let file = root.join("profiles").join(format!("{name}.json"));
        if file.is_file() {
            if let Ok(text) = std::fs::read_to_string(&file) {
                if let Ok(profile) = serde_json::from_str::<Profile>(&text) {
                    return Some(profile);
                }
            }
            return None;
        }
        Self::builtin(name)
    }

    pub fn ca_cert_path(&self, root: &Path) -> Option<std::path::PathBuf> {
        let ca = self.endpoint.ca_cert.as_ref()?;
        let p = Path::new(ca);
        if p.is_absolute() {
            Some(p.to_path_buf())
        } else {
            Some(root.join(p))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_profiles_are_well_formed() {
        let local = Profile::builtin("nagoya-local").unwrap();
        assert_eq!(local.endpoint.devserver.as_deref(), Some("localhost"));
        assert_eq!(local.endpoint.tls_port, 443);
        assert!(local.endpoint.trust_lab_ca);
        let stock = Profile::builtin("stock").unwrap();
        assert!(stock.endpoint.devserver.is_none());
        assert!(!stock.endpoint.trust_lab_ca);
        assert!(Profile::builtin("does-not-exist").is_none());
    }

    #[test]
    fn custom_profile_file_overrides_builtin() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("profiles")).unwrap();
        let custom = Profile::builtin("stock").unwrap();
        std::fs::write(
            dir.path().join("profiles/stock.json"),
            serde_json::to_string(&custom).unwrap(),
        )
        .unwrap();
        let loaded = Profile::load(dir.path(), "stock").unwrap();
        assert_eq!(loaded, custom);
    }

    #[test]
    fn ca_cert_path_is_relative_to_root() {
        let p = Profile::builtin("nagoya-local").unwrap();
        assert_eq!(
            p.ca_cert_path(Path::new("/tmp/root")).unwrap(),
            Path::new("/tmp/root/certs/lab-ca.crt")
        );
    }
}
