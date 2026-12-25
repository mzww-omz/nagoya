//! PostgreSQL persistence tests for the v0.11.0 user preferences
//! (migration 0021, `PreferenceRepository`).
//!
//! ```sh
//! NAGOYA_TEST_DATABASE_URL=postgres://postgres:postgres@127.0.0.1:55432/nagoya_test \
//!   cargo test -p nagoya-storage --features postgres --test preferences_postgres
//! ```

#![cfg(feature = "postgres")]

use std::sync::Arc;

use nagoya_core::{AccountService, AuthRateLimit, PreferenceRepository, PreferenceService};
use nagoya_domain::{
    CredentialKind, InvitePermission, PmPermission, PresenceVisibility, UserPreferences, Visibility,
};
use nagoya_storage::PostgresStorage;

static DB_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn connect() -> Option<Arc<PostgresStorage>> {
    let url = std::env::var("NAGOYA_TEST_DATABASE_URL").ok()?;
    let storage = PostgresStorage::connect(&url)
        .await
        .expect("connect + migrate must succeed");
    sqlx::query("TRUNCATE TABLE user_preferences, sessions, users RESTART IDENTITY CASCADE")
        .execute(storage.pool())
        .await
        .expect("truncate");
    Some(Arc::new(storage))
}

#[tokio::test]
async fn preferences_roundtrip_and_defaults() {
    let _guard = DB_LOCK.lock().await;
    let Some(storage) = connect().await else {
        eprintln!("NAGOYA_TEST_DATABASE_URL unset; skipping");
        return;
    };
    let accounts = AccountService::new(
        storage.clone(),
        AuthRateLimit {
            capacity: 100,
            refill_per_sec: 10.0,
        },
    );
    let user = accounts
        .register("prefuser", "password123", CredentialKind::RawPassword)
        .await
        .unwrap();

    let repo: Arc<dyn PreferenceRepository> = storage.clone();
    let service = PreferenceService::new(repo);

    // No row: behavior-preserving defaults.
    let defaults = service.get(user.id).await.unwrap();
    assert_eq!(defaults, UserPreferences::default());

    // Roundtrip every field.
    let prefs = UserPreferences {
        notify_private_messages: false,
        notify_mentions: false,
        notify_social: true,
        profile_visibility: Visibility::Friends,
        presence_visibility: PresenceVisibility::Hidden,
        pm_permissions: PmPermission::None,
        invite_permissions: InvitePermission::Friends,
    };
    service.set(user.id, &prefs).await.unwrap();
    let loaded = service.get(user.id).await.unwrap();
    assert_eq!(loaded, prefs);

    // Update (upsert on conflict) persists.
    let updated = UserPreferences {
        profile_visibility: Visibility::Public,
        ..prefs
    };
    service.set(user.id, &updated).await.unwrap();
    assert_eq!(service.get(user.id).await.unwrap(), updated);

    // Persistence across a fresh connection (restart simulation):
    // a new service over a new pool sees the same row.
    let url = std::env::var("NAGOYA_TEST_DATABASE_URL").unwrap();
    let storage2 = Arc::new(PostgresStorage::connect(&url).await.unwrap());
    let repo2: Arc<dyn PreferenceRepository> = storage2;
    let service2 = PreferenceService::new(repo2);
    assert_eq!(service2.get(user.id).await.unwrap(), updated);
}
