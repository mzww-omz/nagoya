//! Integration tests: core services over the in-memory storage adapter.
//!
//! These run everywhere, no external services required.

use std::sync::Arc;
use std::time::Duration;

use nagoya_auth::SessionToken;
use nagoya_core::{AccountService, AuthError, AuthRateLimit, RegisterError, SessionService};
use nagoya_domain::{ClientKind, CredentialKind, SessionState};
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

#[tokio::test]
async fn refresh_rotation_is_compare_and_swap() {
    use nagoya_core::SessionRepository;
    use nagoya_domain::Timestamp;

    let (storage, _accounts, sessions) = services();
    let user = nagoya_domain::UserId::new_trusted(3);
    let (session, _access, refresh) = sessions
        .login_with_refresh(
            user,
            ClientKind::Lazer {
                version: "test".to_owned(),
            },
        )
        .await
        .unwrap();

    let repo = storage.as_ref() as &dyn SessionRepository;
    let presented = refresh.digest();
    let new_access = SessionToken::generate();
    let new_refresh = SessionToken::generate();
    let expires_at = Timestamp::now().add_seconds(3600);

    // First rotation with the presented digest succeeds.
    let ok = repo
        .rotate_session_tokens(
            session.id,
            Some(presented),
            new_access.digest(),
            Some(new_refresh.digest()),
            expires_at,
        )
        .await
        .unwrap();
    assert!(ok);

    // Replaying the same presented digest (concurrent reuse) fails and
    // leaves the rotated row untouched.
    let replay = repo
        .rotate_session_tokens(
            session.id,
            Some(presented),
            SessionToken::generate().digest(),
            Some(SessionToken::generate().digest()),
            expires_at,
        )
        .await
        .unwrap();
    assert!(!replay);
    let current = repo
        .find_session_by_refresh_digest(&new_refresh.digest())
        .await
        .unwrap()
        .expect("rotated refresh token resolves");
    assert_eq!(current.id, session.id);

    // A wrong expected digest also fails.
    let wrong = repo
        .rotate_session_tokens(
            session.id,
            Some(SessionToken::generate().digest()),
            SessionToken::generate().digest(),
            None,
            expires_at,
        )
        .await
        .unwrap();
    assert!(!wrong);

    // Rotation on a revoked session fails.
    repo.set_session_state(session.id, SessionState::Revoked)
        .await
        .unwrap();
    let revoked = repo
        .rotate_session_tokens(
            session.id,
            Some(new_refresh.digest()),
            SessionToken::generate().digest(),
            Some(SessionToken::generate().digest()),
            expires_at,
        )
        .await
        .unwrap();
    assert!(!revoked);
}

#[tokio::test]
async fn concurrent_refresh_tokens_are_detected_and_revoked() {
    let (_storage, accounts, sessions) = services();
    let user = accounts
        .register("alice", MD5_OF_PASSWORD, CredentialKind::StableMd5Hex)
        .await
        .unwrap();
    let (_session, _access, refresh) = sessions
        .login_with_refresh(
            user.id,
            ClientKind::Lazer {
                version: "test".to_owned(),
            },
        )
        .await
        .unwrap();

    // Two concurrent refreshes of the same token: exactly one may win.
    let (a, b) = tokio::join!(sessions.refresh(&refresh), sessions.refresh(&refresh));
    let outcomes = [a, b];
    let winners = outcomes.iter().filter(|r| matches!(r, Ok(Some(_)))).count();
    assert_eq!(winners, 1, "exactly one concurrent refresh may succeed");

    // The presented token never resolves again.
    assert!(matches!(
        sessions.refresh(&refresh).await,
        Ok(None) | Err(_)
    ));

    // If the loser detected the race, the session was revoked; either way
    // no second token pair can ever be minted from the presented token.
    let reuse_detected = outcomes
        .iter()
        .any(|r| matches!(r, Err(nagoya_core::SessionError::RefreshTokenReuse)));
    if reuse_detected {
        // Revocation response: the winner's fresh refresh token is dead too.
        let winner = outcomes
            .iter()
            .find_map(|r| r.as_ref().ok().and_then(|o| o.as_ref()))
            .expect("one winner");
        let winner_refresh = &winner.2;
        assert!(matches!(
            sessions.refresh(winner_refresh).await,
            Ok(None) | Err(_)
        ));
    }
}
