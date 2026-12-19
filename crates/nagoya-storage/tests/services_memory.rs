//! Integration tests: core services over the in-memory storage adapter.
//!
//! These run everywhere, no external services required.

use std::sync::Arc;
use std::time::Duration;

use nagoya_auth::SessionToken;
use nagoya_core::{AccountService, AuthError, AuthRateLimit, RegisterError, SessionService};
use nagoya_domain::{CredentialKind, SessionState};
use nagoya_storage::MemoryStorage;

const MD5_OF_PASSWORD: &str = "5f4dcc3b5aa765d61d8327deb882cf99";

fn services() -> (Arc<MemoryStorage>, AccountService, SessionService) {
    let storage = Arc::new(MemoryStorage::new());
    let accounts = AccountService::new(storage.clone(), AuthRateLimit::default());
    let sessions = SessionService::new(storage.clone(), Duration::from_secs(3600));
    (storage, accounts, sessions)
}

#[tokio::test]
async fn register_then_authenticate_round_trip() {
    let (_storage, accounts, _sessions) = services();
    let user = accounts
        .register("alice", MD5_OF_PASSWORD, CredentialKind::StableMd5Hex)
        .await
        .unwrap();
    assert_eq!(user.id.get(), 3, "first user ID is 3 (1 = bot, 2 reserved)");
    assert_eq!(user.username.as_str(), "alice");

    let authed = accounts
        .authenticate(
            "alice",
            MD5_OF_PASSWORD,
            CredentialKind::StableMd5Hex,
            "127.0.0.1",
        )
        .await
        .unwrap();
    assert_eq!(authed.id, user.id);
}

#[tokio::test]
async fn duplicate_usernames_are_rejected_case_insensitively() {
    let (_storage, accounts, _sessions) = services();
    accounts
        .register("alice", MD5_OF_PASSWORD, CredentialKind::StableMd5Hex)
        .await
        .unwrap();
    let err = accounts
        .register("ALICE", MD5_OF_PASSWORD, CredentialKind::StableMd5Hex)
        .await
        .unwrap_err();
    assert!(matches!(err, RegisterError::DuplicateUsername));
}

#[tokio::test]
async fn invalid_usernames_and_credentials_are_rejected() {
    let (_storage, accounts, _sessions) = services();
    assert!(matches!(
        accounts
            .register("a", MD5_OF_PASSWORD, CredentialKind::StableMd5Hex)
            .await
            .unwrap_err(),
        RegisterError::InvalidUsername(_)
    ));
    assert!(matches!(
        accounts
            .register("alice", "not-hex", CredentialKind::StableMd5Hex)
            .await
            .unwrap_err(),
        RegisterError::InvalidCredential(_)
    ));
    assert!(matches!(
        accounts
            .register("alice", "", CredentialKind::RawPassword)
            .await
            .unwrap_err(),
        RegisterError::InvalidCredential(_)
    ));
}

#[tokio::test]
async fn wrong_credentials_and_unknown_users_are_indistinguishable() {
    let (_storage, accounts, _sessions) = services();
    accounts
        .register("alice", MD5_OF_PASSWORD, CredentialKind::StableMd5Hex)
        .await
        .unwrap();

    let wrong = accounts
        .authenticate(
            "alice",
            "00000000000000000000000000000000",
            CredentialKind::StableMd5Hex,
            "127.0.0.1",
        )
        .await
        .unwrap_err();
    let unknown = accounts
        .authenticate(
            "mallory",
            MD5_OF_PASSWORD,
            CredentialKind::StableMd5Hex,
            "127.0.0.1",
        )
        .await
        .unwrap_err();
    assert!(matches!(wrong, AuthError::InvalidCredentials));
    assert!(matches!(unknown, AuthError::InvalidCredentials));
}

#[tokio::test]
async fn credential_kind_is_enforced() {
    let (_storage, accounts, _sessions) = services();
    accounts
        .register("alice", MD5_OF_PASSWORD, CredentialKind::StableMd5Hex)
        .await
        .unwrap();
    // Same secret, wrong kind: must fail (ADR-0005).
    let err = accounts
        .authenticate(
            "alice",
            MD5_OF_PASSWORD,
            CredentialKind::RawPassword,
            "127.0.0.1",
        )
        .await
        .unwrap_err();
    assert!(matches!(err, AuthError::InvalidCredentials));
}

#[tokio::test]
async fn authentication_is_rate_limited() {
    let storage = Arc::new(MemoryStorage::new());
    let accounts = AccountService::new(
        storage,
        AuthRateLimit {
            capacity: 3,
            refill_per_sec: 0.0,
        },
    );
    accounts
        .register("alice", MD5_OF_PASSWORD, CredentialKind::StableMd5Hex)
        .await
        .unwrap();

    for _ in 0..3 {
        let _ = accounts
            .authenticate(
                "alice",
                "00000000000000000000000000000000",
                CredentialKind::StableMd5Hex,
                "127.0.0.1",
            )
            .await;
    }
    let err = accounts
        .authenticate(
            "alice",
            "00000000000000000000000000000000",
            CredentialKind::StableMd5Hex,
            "127.0.0.1",
        )
        .await
        .unwrap_err();
    assert!(matches!(err, AuthError::RateLimited(_)));

    // A different IP has its own bucket.
    let err = accounts
        .authenticate(
            "alice",
            "00000000000000000000000000000000",
            CredentialKind::StableMd5Hex,
            "10.0.0.2",
        )
        .await
        .unwrap_err();
    assert!(matches!(err, AuthError::InvalidCredentials));
}

#[tokio::test]
async fn session_lifecycle_login_resolve_revoke() {
    let (_storage, accounts, sessions) = services();
    let user = accounts
        .register("alice", MD5_OF_PASSWORD, CredentialKind::StableMd5Hex)
        .await
        .unwrap();

    let kind = nagoya_domain::ClientKind::Stable {
        version: "b20240101.1".to_owned(),
    };
    let (session, token) = sessions.login(user.id, kind).await.unwrap();
    assert_eq!(session.user_id, user.id);
    assert_eq!(session.state, SessionState::Active);

    // Resolve with the bearer token.
    let resolved = sessions
        .resolve(&token)
        .await
        .unwrap()
        .expect("session resolves");
    assert_eq!(resolved.id, session.id);

    // Unknown token does not resolve.
    let bogus = SessionToken::generate();
    assert!(sessions.resolve(&bogus).await.unwrap().is_none());

    // Revocation takes effect immediately.
    sessions.revoke_token(&token).await.unwrap();
    assert!(sessions.resolve(&token).await.unwrap().is_none());
}

#[tokio::test]
async fn expired_sessions_do_not_resolve() {
    let (_storage, accounts, sessions) = services();
    let user = accounts
        .register("alice", MD5_OF_PASSWORD, CredentialKind::StableMd5Hex)
        .await
        .unwrap();
    let kind = nagoya_domain::ClientKind::Lazer {
        version: "2024.1".to_owned(),
    };
    let (_session, token) = sessions
        .login_with_ttl(user.id, kind, Duration::from_secs(0))
        .await
        .unwrap();
    // TTL of 0 seconds: already expired.
    assert!(sessions.resolve(&token).await.unwrap().is_none());
}

#[tokio::test]
async fn purge_removes_expired_sessions() {
    let (storage, accounts, sessions) = services();
    let user = accounts
        .register("alice", MD5_OF_PASSWORD, CredentialKind::StableMd5Hex)
        .await
        .unwrap();
    let kind = nagoya_domain::ClientKind::Stable {
        version: "b20240101.1".to_owned(),
    };
    let (_s1, _t1) = sessions
        .login_with_ttl(user.id, kind.clone(), Duration::from_secs(0))
        .await
        .unwrap();
    let (_s2, _t2) = sessions
        .login_with_ttl(user.id, kind, Duration::from_secs(3600))
        .await
        .unwrap();
    assert_eq!(storage.session_count(), 2);

    let purged = sessions.purge_expired().await.unwrap();
    assert_eq!(purged, 1);
    assert_eq!(storage.session_count(), 1);
}
