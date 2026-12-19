//! PostgreSQL adapter integration tests.
//!
//! These run only when `NAGOYA_TEST_DATABASE_URL` points at a disposable
//! PostgreSQL database (see `docs/development.md`); otherwise they skip
//! with a clear message. The database is truncated between tests.
//!
//! Example:
//! ```sh
//! docker run --rm -d --name nagoya-test-pg \
//!   -e POSTGRES_PASSWORD=nagoya -e POSTGRES_DB=nagoya_test \
//!   -p 127.0.0.1:55432:5432 postgres:18-alpine
//! NAGOYA_TEST_DATABASE_URL=postgres://postgres:nagoya@127.0.0.1:55432/nagoya_test \
//!   cargo test -p nagoya-storage --features postgres --test services_postgres
//! ```

#![cfg(feature = "postgres")]

use std::sync::Arc;
use std::time::Duration;

use nagoya_core::{AccountService, AuthRateLimit, SessionService};
use nagoya_domain::{CredentialKind, SessionState};
use nagoya_storage::PostgresStorage;

const MD5_OF_PASSWORD: &str = "5f4dcc3b5aa765d61d8327deb882cf99";

/// Tests share one database and truncate it, so they must not run
/// concurrently.
static DB_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn storage() -> Option<PostgresStorage> {
    let url = std::env::var("NAGOYA_TEST_DATABASE_URL").ok()?;
    let storage = PostgresStorage::connect(&url)
        .await
        .expect("connect + migrate must succeed");
    // Truncate between tests; restart the user ID sequence at 3.
    sqlx::query("TRUNCATE TABLE sessions, users RESTART IDENTITY CASCADE")
        .execute(storage.pool())
        .await
        .expect("truncate");
    sqlx::query("ALTER SEQUENCE user_id_seq RESTART WITH 3")
        .execute(storage.pool())
        .await
        .expect("restart sequence");
    Some(storage)
}

macro_rules! require_db {
    () => {
        match storage().await {
            Some(s) => s,
            None => {
                eprintln!(
                    "skipping: NAGOYA_TEST_DATABASE_URL is not set (see docs/development.md)"
                );
                return;
            }
        }
    };
}

#[tokio::test]
async fn postgres_user_crud_and_unique_usernames() {
    let _guard = DB_LOCK.lock().await;
    let storage = require_db!();
    let storage = Arc::new(storage);
    let accounts = AccountService::new(storage.clone(), AuthRateLimit::default());

    let user = accounts
        .register("alice", MD5_OF_PASSWORD, CredentialKind::StableMd5Hex)
        .await
        .unwrap();
    assert_eq!(user.id.get(), 3);

    // Duplicate (case-insensitive) is rejected by the database constraint.
    let err = accounts
        .register("ALICE", MD5_OF_PASSWORD, CredentialKind::StableMd5Hex)
        .await
        .unwrap_err();
    assert!(matches!(err, nagoya_core::RegisterError::DuplicateUsername));

    // Authentication round trip through the database.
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

    // Lookup by ID reconstructs the domain user.
    let found = accounts.find_user(user.id).await.unwrap().expect("found");
    assert_eq!(found.username.as_str(), "alice");
    assert_eq!(found.credential_kind, CredentialKind::StableMd5Hex);
}

#[tokio::test]
async fn postgres_session_lifecycle() {
    let _guard = DB_LOCK.lock().await;
    let storage = require_db!();
    let storage = Arc::new(storage);
    let accounts = AccountService::new(storage.clone(), AuthRateLimit::default());
    let sessions = SessionService::new(storage.clone(), Duration::from_secs(3600));

    let user = accounts
        .register("alice", MD5_OF_PASSWORD, CredentialKind::StableMd5Hex)
        .await
        .unwrap();
    let kind = nagoya_domain::ClientKind::Stable {
        version: "b20240101.1".to_owned(),
    };
    let (session, token) = sessions.login(user.id, kind).await.unwrap();
    assert_eq!(session.state, SessionState::Active);

    let resolved = sessions.resolve(&token).await.unwrap().expect("resolves");
    assert_eq!(resolved.id, session.id);
    assert_eq!(
        resolved.client_kind,
        nagoya_domain::ClientKind::Stable {
            version: "b20240101.1".to_owned()
        }
    );

    sessions.revoke_token(&token).await.unwrap();
    assert!(sessions.resolve(&token).await.unwrap().is_none());

    // Expiry + purge through SQL.
    let (_s2, t2) = sessions
        .login_with_ttl(
            user.id,
            nagoya_domain::ClientKind::Lazer {
                version: "2024.1".to_owned(),
            },
            Duration::from_secs(0),
        )
        .await
        .unwrap();
    assert!(sessions.resolve(&t2).await.unwrap().is_none());
    let purged = sessions.purge_expired().await.unwrap();
    assert!(purged >= 1);
}

#[tokio::test]
async fn postgres_ping_and_migrations_are_idempotent() {
    let _guard = DB_LOCK.lock().await;
    let storage = require_db!();
    storage.ping().await.unwrap();
    // Re-running migrations on an up-to-date database is a no-op.
    let url = std::env::var("NAGOYA_TEST_DATABASE_URL").unwrap();
    let again = PostgresStorage::connect(&url).await.unwrap();
    again.ping().await.unwrap();
}

#[tokio::test]
async fn postgres_refresh_rotation_is_compare_and_swap() {
    use nagoya_auth::SessionToken;
    use nagoya_core::SessionRepository;
    use nagoya_domain::{ClientKind, Timestamp, UserId};

    let _guard = DB_LOCK.lock().await;
    let storage = require_db!();
    let storage = Arc::new(storage);
    let sessions = SessionService::new(storage.clone(), Duration::from_secs(3600));

    let user = UserId::new_trusted(3);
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
    let new_refresh = SessionToken::generate();
    let expires_at = Timestamp::now().add_seconds(3600);

    // First rotation with the presented digest succeeds.
    let ok = repo
        .rotate_session_tokens(
            session.id,
            Some(presented),
            SessionToken::generate().digest(),
            Some(new_refresh.digest()),
            expires_at,
        )
        .await
        .unwrap();
    assert!(ok);

    // Replaying the same presented digest fails (concurrent reuse).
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

    // The rotated refresh token still resolves.
    let current = repo
        .find_session_by_refresh_digest(&new_refresh.digest())
        .await
        .unwrap()
        .expect("rotated refresh token resolves");
    assert_eq!(current.id, session.id);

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
