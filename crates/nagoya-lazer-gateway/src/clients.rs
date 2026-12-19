//! OAuth2 client registry and validation.
//!
//! v0.1.0 accepted any `client_id`/`client_secret` pair (documented
//! limitation). This module closes that gap: operators register the OAuth
//! clients their deployment issues, and the token endpoint validates
//! client identity, client secrets (for confidential clients) and
//! per-client grant-type allowlists before issuing tokens.
//!
//! Policy (docs/security.md):
//!
//! - Nagoya never embeds or validates ppy's official client credentials;
//!   self-hosters issue and register their own clients.
//! - **Confidential clients** must present a secret, verified against a
//!   stored Argon2id PHC hash (never plaintext).
//! - **Public clients** (e.g. desktop clients that cannot keep a secret)
//!   present no secret. Grant types are allowlisted per client, so
//!   allowing a public client to use the password grant is an explicit
//!   operator decision with documented risk.
//! - When no registry is configured the gateway runs in **open
//!   development mode** (v0.1.0 behavior) and logs a prominent warning;
//!   this mode is not suitable for production.

use std::collections::HashMap;

use nagoya_auth::PasswordHasher;
use serde::Deserialize;
use thiserror::Error;

/// An OAuth2 grant type the token endpoint supports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OAuthGrant {
    /// Resource owner password credentials grant.
    Password,
    /// Refresh token grant.
    RefreshToken,
}

impl OAuthGrant {
    /// Parse the wire name of a grant type.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "password" => Some(Self::Password),
            "refresh_token" => Some(Self::RefreshToken),
            _ => None,
        }
    }

    /// The wire name of the grant type.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Password => "password",
            Self::RefreshToken => "refresh_token",
        }
    }
}

/// A registered OAuth2 client.
#[derive(Debug, Clone)]
pub struct OAuthClient {
    /// The client identifier presented in token requests.
    pub client_id: String,
    /// Whether the client can keep a secret confidential.
    pub confidential: bool,
    /// Argon2id PHC hash of the client secret. Required for confidential
    /// clients; must be `None` for public clients.
    pub secret_phc: Option<String>,
    /// Grant types this client may use (allowlist).
    pub grants: Vec<OAuthGrant>,
}

impl OAuthClient {
    fn allows(&self, grant: OAuthGrant) -> bool {
        self.grants.contains(&grant)
    }
}

/// Client authentication/authorization failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ClientAuthError {
    #[error("unknown or missing client_id")]
    UnknownClient,
    #[error("client is not authorized for this grant type")]
    UnauthorizedGrant,
    #[error("client secret is missing or invalid")]
    InvalidSecret,
}

/// Client registry configuration errors.
#[derive(Debug, Error)]
pub enum ClientConfigError {
    #[error("invalid client registry JSON: {0}")]
    InvalidJson(String),
    #[error("client '{0}' is confidential but has no secret_phc")]
    MissingSecret(String),
    #[error("client '{0}' is public but has a secret_phc")]
    UnexpectedSecret(String),
    #[error("client '{0}' has a malformed secret_phc hash")]
    MalformedSecret(String),
    #[error("client '{0}' has an unknown grant type '{1}'")]
    UnknownGrant(String, String),
    #[error("duplicate client_id '{0}'")]
    DuplicateClient(String),
    #[error("client registry is empty")]
    Empty,
}

/// The OAuth2 client registry used by the token endpoint.
#[derive(Debug, Clone)]
pub enum ClientRegistry {
    /// No registry configured: any client identity is accepted.
    ///
    /// This preserves the v0.1.0 development behavior. It is **not**
    /// suitable for production; the gateway logs a warning when constructed
    /// in this mode.
    OpenDevelopment,
    /// Registered clients are enforced.
    Enforcing(HashMap<String, OAuthClient>),
}

/// Serde view of the registry configuration file.
#[derive(Debug, Deserialize)]
struct RegistryFile {
    clients: Vec<ClientFile>,
}

#[derive(Debug, Deserialize)]
struct ClientFile {
    client_id: String,
    #[serde(default)]
    confidential: bool,
    #[serde(default)]
    secret_phc: Option<String>,
    grants: Vec<String>,
}

impl ClientRegistry {
    /// Parse a registry from its JSON configuration.
    ///
    /// Expected shape:
    /// ```json
    /// { "clients": [ { "client_id": "...", "confidential": true,
    ///   "secret_phc": "$argon2id$...", "grants": ["password", "refresh_token"] } ] }
    /// ```
    pub fn from_json(json: &str) -> Result<Self, ClientConfigError> {
        let file: RegistryFile = serde_json::from_str(json)
            .map_err(|e| ClientConfigError::InvalidJson(e.to_string()))?;
        if file.clients.is_empty() {
            return Err(ClientConfigError::Empty);
        }
        let mut clients = HashMap::new();
        for entry in file.clients {
            if entry.client_id.is_empty() {
                return Err(ClientConfigError::InvalidJson(
                    "client_id must not be empty".to_owned(),
                ));
            }
            let grants = entry
                .grants
                .iter()
                .map(|g| {
                    OAuthGrant::parse(g).ok_or_else(|| {
                        ClientConfigError::UnknownGrant(entry.client_id.clone(), g.clone())
                    })
                })
                .collect::<Result<Vec<_>, _>>()?;
            match (entry.confidential, &entry.secret_phc) {
                (true, None) => {
                    return Err(ClientConfigError::MissingSecret(entry.client_id.clone()))
                }
                (false, Some(_)) => {
                    return Err(ClientConfigError::UnexpectedSecret(entry.client_id.clone()))
                }
                (true, Some(phc)) => {
                    // Validate the PHC format at load time so a broken
                    // configuration fails fast instead of at request time.
                    if !PasswordHasher::is_well_formed_phc(phc) {
                        return Err(ClientConfigError::MalformedSecret(entry.client_id.clone()));
                    }
                }
                (false, None) => {}
            }
            let client = OAuthClient {
                client_id: entry.client_id.clone(),
                confidential: entry.confidential,
                secret_phc: entry.secret_phc,
                grants,
            };
            if clients.insert(entry.client_id.clone(), client).is_some() {
                return Err(ClientConfigError::DuplicateClient(entry.client_id));
            }
        }
        Ok(Self::Enforcing(clients))
    }

    /// Load a registry from a JSON file on disk.
    pub fn load_file(path: &std::path::Path) -> Result<Self, ClientConfigError> {
        let json = std::fs::read_to_string(path)
            .map_err(|e| ClientConfigError::InvalidJson(format!("{path:?}: {e}")))?;
        Self::from_json(&json)
    }

    /// True when client validation is enforced.
    pub fn is_enforcing(&self) -> bool {
        matches!(self, Self::Enforcing(_))
    }

    /// Validate a token request's client identity for a grant type.
    ///
    /// In [`ClientRegistry::OpenDevelopment`] mode every request passes.
    /// In enforcing mode the client must be registered, allow the grant,
    /// and — when confidential — present a secret matching the stored
    /// Argon2id hash.
    pub fn verify(
        &self,
        client_id: Option<&str>,
        client_secret: Option<&str>,
        grant: OAuthGrant,
    ) -> Result<(), ClientAuthError> {
        let Self::Enforcing(clients) = self else {
            return Ok(());
        };
        let Some(client_id) = client_id else {
            return Err(ClientAuthError::UnknownClient);
        };
        let Some(client) = clients.get(client_id) else {
            return Err(ClientAuthError::UnknownClient);
        };
        if !client.allows(grant) {
            return Err(ClientAuthError::UnauthorizedGrant);
        }
        if client.confidential {
            let Some(secret) = client_secret else {
                return Err(ClientAuthError::InvalidSecret);
            };
            let Some(phc) = &client.secret_phc else {
                // Configuration validated at load time; defensive only.
                return Err(ClientAuthError::InvalidSecret);
            };
            let ok = PasswordHasher.verify(secret, phc).unwrap_or(false);
            if !ok {
                return Err(ClientAuthError::InvalidSecret);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn phc(secret: &str) -> String {
        PasswordHasher.hash(secret).unwrap()
    }

    fn enforcing_json() -> String {
        format!(
            r#"{{"clients":[
                {{"client_id":"confidential-app","confidential":true,"secret_phc":"{}","grants":["password","refresh_token"]}},
                {{"client_id":"public-app","confidential":false,"grants":["refresh_token"]}}
            ]}}"#,
            phc("s3cret")
        )
    }

    #[test]
    fn open_development_accepts_anything() {
        let registry = ClientRegistry::OpenDevelopment;
        assert!(!registry.is_enforcing());
        assert!(registry.verify(None, None, OAuthGrant::Password).is_ok());
        assert!(registry
            .verify(Some("anything"), Some("x"), OAuthGrant::RefreshToken)
            .is_ok());
    }

    #[test]
    fn enforcing_rejects_unknown_and_missing_clients() {
        let registry = ClientRegistry::from_json(&enforcing_json()).unwrap();
        assert!(registry.is_enforcing());
        assert_eq!(
            registry.verify(None, None, OAuthGrant::Password),
            Err(ClientAuthError::UnknownClient)
        );
        assert_eq!(
            registry.verify(Some("nope"), Some("s3cret"), OAuthGrant::Password),
            Err(ClientAuthError::UnknownClient)
        );
    }

    #[test]
    fn confidential_client_requires_valid_secret() {
        let registry = ClientRegistry::from_json(&enforcing_json()).unwrap();
        assert_eq!(
            registry.verify(Some("confidential-app"), None, OAuthGrant::Password),
            Err(ClientAuthError::InvalidSecret)
        );
        assert_eq!(
            registry.verify(
                Some("confidential-app"),
                Some("wrong"),
                OAuthGrant::Password
            ),
            Err(ClientAuthError::InvalidSecret)
        );
        assert!(registry
            .verify(
                Some("confidential-app"),
                Some("s3cret"),
                OAuthGrant::Password
            )
            .is_ok());
        assert!(registry
            .verify(
                Some("confidential-app"),
                Some("s3cret"),
                OAuthGrant::RefreshToken
            )
            .is_ok());
    }

    #[test]
    fn grant_types_are_allowlisted_per_client() {
        let registry = ClientRegistry::from_json(&enforcing_json()).unwrap();
        // Public client may refresh but not use the password grant.
        assert_eq!(
            registry.verify(Some("public-app"), None, OAuthGrant::Password),
            Err(ClientAuthError::UnauthorizedGrant)
        );
        assert!(registry
            .verify(Some("public-app"), None, OAuthGrant::RefreshToken)
            .is_ok());
        // A public client presenting a secret anyway is still public.
        assert!(registry
            .verify(
                Some("public-app"),
                Some("ignored"),
                OAuthGrant::RefreshToken
            )
            .is_ok());
    }

    #[test]
    fn malformed_configurations_fail_fast() {
        assert!(ClientRegistry::from_json("not json").is_err());
        assert!(ClientRegistry::from_json(r#"{"clients":[]}"#).is_err());
        // Confidential without secret.
        assert!(ClientRegistry::from_json(
            r#"{"clients":[{"client_id":"a","confidential":true,"grants":["password"]}]}"#
        )
        .is_err());
        // Public with a secret.
        assert!(ClientRegistry::from_json(
            r#"{"clients":[{"client_id":"a","confidential":false,"secret_phc":"x","grants":["password"]}]}"#
        )
        .is_err());
        // Malformed PHC.
        assert!(ClientRegistry::from_json(
            r#"{"clients":[{"client_id":"a","confidential":true,"secret_phc":"not-a-phc","grants":["password"]}]}"#
        )
        .is_err());
        // Unknown grant.
        assert!(ClientRegistry::from_json(
            r#"{"clients":[{"client_id":"a","confidential":false,"grants":["client_credentials"]}]}"#
        )
        .is_err());
        // Duplicate client id.
        assert!(ClientRegistry::from_json(
            r#"{"clients":[{"client_id":"a","grants":[]},{"client_id":"a","grants":[]}]}"#
        )
        .is_err());
    }
}
