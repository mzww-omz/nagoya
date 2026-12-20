//! Replay blob store and replay service tests (v0.4.1).
//!
//! Covers the filesystem backend (atomic writes, checksums, safe path
//! handling, temp cleanup), the in-memory backend, and the
//! transport-independent replay service (attach ordering, retrieval,
//! re-synchronization of orphaned metadata).

use std::sync::Arc;

use nagoya_core::{ReplayBlobStore, ReplayService, ScoreRepository};
use nagoya_domain::{ReplayFormat, ScoreId};
use nagoya_storage::{FileReplayBlobStore, MemoryReplayBlobStore, MemoryStorage};

fn temp_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "nagoya-replay-test-{}-{}",
        name,
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[tokio::test]
async fn filesystem_store_atomic_write_and_checksum() {
    let dir = temp_dir("fs-basic");
    let store = FileReplayBlobStore::open(&dir).unwrap();
    let payload = b"replay-bytes-123";

    let stored = store
        .put_replay(ScoreId(42), ReplayFormat::StableOsr, payload)
        .await
        .unwrap();
    assert_eq!(stored.storage_key, "42.osr");
    assert_eq!(stored.size, payload.len() as u64);
    assert_eq!(stored.md5.len(), 32);

    // Read-back verifies the checksum.
    let read = store
        .get_replay(&stored.storage_key, &stored.md5)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(read, payload);

    // Wrong checksum → treated as absent (never served).
    assert!(store
        .get_replay(&stored.storage_key, "00000000000000000000000000000000")
        .await
        .unwrap()
        .is_none());

    assert!(store.replay_exists("42.osr").await.unwrap());
    assert!(store.delete_replay("42.osr").await.unwrap());
    assert!(!store.replay_exists("42.osr").await.unwrap());
    assert!(store
        .get_replay("42.osr", &stored.md5)
        .await
        .unwrap()
        .is_none());

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn filesystem_store_rejects_unsafe_keys() {
    let dir = temp_dir("fs-keys");
    let store = FileReplayBlobStore::open(&dir).unwrap();
    for key in [
        "../escape.osr",
        "..\\escape.osr",
        "42.osr/extra",
        "42.exe",
        "abc.osr",
        "0.osr",
        "042.osr",
        "42.OSR",
        "",
        ".osr",
    ] {
        assert!(
            store.get_replay(key, "x").await.is_err(),
            "key {key:?} must be rejected"
        );
        assert!(
            store.delete_replay(key).await.is_err(),
            "key {key:?} must be rejected"
        );
        assert!(
            store.replay_exists(key).await.is_err(),
            "key {key:?} must be rejected"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn filesystem_store_sweeps_stale_temp_files() {
    let dir = temp_dir("fs-sweep");
    // Simulate an interrupted write.
    std::fs::write(dir.join("7.osr.tmp-999-1"), b"partial").unwrap();
    std::fs::write(dir.join("7.osr"), b"complete").unwrap();
    let store = FileReplayBlobStore::open(&dir).unwrap();
    assert!(!dir.join("7.osr.tmp-999-1").exists());
    assert!(dir.join("7.osr").exists());
    assert!(store.replay_exists("7.osr").await.unwrap());
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn memory_store_round_trip() {
    let store = MemoryReplayBlobStore::new();
    let stored = store
        .put_replay(ScoreId(1), ReplayFormat::LazerJson, b"{}")
        .await
        .unwrap();
    assert_eq!(stored.storage_key, "1.json");
    let read = store
        .get_replay(&stored.storage_key, &stored.md5)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(read, b"{}");
    assert!(store
        .get_replay(&stored.storage_key, "bad")
        .await
        .unwrap()
        .is_none());
}

/// A stored score for service tests, recorded through the repository.
async fn seed_score(storage: &Arc<MemoryStorage>, key: &str) -> ScoreId {
    use nagoya_core::{ScoreRecord, ScoreRepository, StatsUpdate};
    use nagoya_domain::{
        AccuracySource, BeatmapId, ClientKind, Grade, HitCounts, ModConfiguration, RankingCategory,
        RankingPartition, Ruleset, Timestamp, UserId,
    };
    let repo = storage.as_ref() as &dyn ScoreRepository;
    let score = nagoya_domain::Score {
        id: ScoreId(0),
        user_id: UserId::new_trusted(3),
        beatmap_id: BeatmapId::new_trusted(75),
        ruleset: Ruleset::Osu,
        mods: ModConfiguration::stable_nomod(),
        ranking_category: RankingCategory::Vanilla,
        client_kind: ClientKind::Stable {
            version: "b20240101".to_owned(),
        },
        submission_key: key.to_owned(),
        counts: HitCounts {
            n300: 1,
            n100: 0,
            n50: 0,
            n_geki: 0,
            n_katu: 0,
            n_miss: 0,
        },
        judgement_stats: None,
        grade: Grade::X,
        passed: true,
        perfect: false,
        client_total_score: 1000,
        client_accuracy: None,
        client_max_combo: 1,
        accuracy_percent: 100.0,
        accuracy_source: AccuracySource::ServerComputed,
        competitive: true,
        unranked_reason: None,
        performance: None,
        replay: None,
        submitted_at: Timestamp::from_unix(1_700_000_000),
    };
    let record = ScoreRecord {
        score,
        stats: StatsUpdate {
            user_id: UserId::new_trusted(3),
            ruleset: Ruleset::Osu,
            category: RankingCategory::Vanilla,
            partition: RankingPartition::Stable,
            play_count_delta: 1,
            pass_count_delta: 1,
            ranked_score_delta: 1000,
            total_score_delta: 1000,
            weighted_pp: None,
            weighted_accuracy: None,
        },
    };
    repo.record_submission(&record).await.unwrap().id
}

#[tokio::test]
async fn service_attach_then_retrieve() {
    let storage = Arc::new(MemoryStorage::new());
    let blobs = Arc::new(MemoryReplayBlobStore::new());
    let service = ReplayService::new(storage.clone(), blobs.clone());
    let score_id = seed_score(&storage, "replay-svc-1").await;

    // No replay yet.
    assert!(service.get_replay(score_id).await.unwrap().is_none());

    // Attach: metadata set only after the blob exists.
    let reference = service
        .attach_replay(score_id, ReplayFormat::StableOsr, b"replay-data")
        .await
        .unwrap();
    assert_eq!(reference.score_id, score_id);
    let score = (storage.as_ref() as &dyn ScoreRepository)
        .find_score(score_id)
        .await
        .unwrap()
        .unwrap();
    assert!(score.replay.is_some(), "has_replay reflects the attach");

    // Retrieve: bytes match.
    let (reference2, bytes) = service.get_replay(score_id).await.unwrap().unwrap();
    assert_eq!(reference2.md5, reference.md5);
    assert_eq!(bytes, b"replay-data");
}

#[tokio::test]
async fn service_rejects_invalid_payloads_and_unknown_scores() {
    let storage = Arc::new(MemoryStorage::new());
    let blobs = Arc::new(MemoryReplayBlobStore::new());
    let service = ReplayService::new(storage.clone(), blobs);
    let score_id = seed_score(&storage, "replay-svc-2").await;

    assert!(matches!(
        service
            .attach_replay(score_id, ReplayFormat::StableOsr, b"")
            .await,
        Err(nagoya_core::ReplayError::Empty)
    ));
    let huge = vec![0u8; nagoya_core::MAX_REPLAY_BYTES + 1];
    assert!(matches!(
        service
            .attach_replay(score_id, ReplayFormat::StableOsr, &huge)
            .await,
        Err(nagoya_core::ReplayError::TooLarge)
    ));
    assert!(matches!(
        service
            .attach_replay(ScoreId(999), ReplayFormat::StableOsr, b"x")
            .await,
        Err(nagoya_core::ReplayError::ScoreNotFound(_))
    ));
    // Failed attaches leave no metadata.
    let score = (storage.as_ref() as &dyn ScoreRepository)
        .find_score(score_id)
        .await
        .unwrap()
        .unwrap();
    assert!(score.replay.is_none());
}

#[tokio::test]
async fn service_resynchronizes_missing_blobs() {
    let storage = Arc::new(MemoryStorage::new());
    let blobs = Arc::new(MemoryReplayBlobStore::new());
    let service = ReplayService::new(storage.clone(), blobs.clone());
    let score_id = seed_score(&storage, "replay-svc-3").await;

    let reference = service
        .attach_replay(score_id, ReplayFormat::StableOsr, b"data")
        .await
        .unwrap();

    // The blob disappears out-of-band (operator cleanup, disk loss).
    blobs.delete_replay(&reference.storage_key).await.unwrap();

    // Retrieval re-synchronizes: metadata cleared, None returned.
    assert!(service.get_replay(score_id).await.unwrap().is_none());
    let score = (storage.as_ref() as &dyn ScoreRepository)
        .find_score(score_id)
        .await
        .unwrap()
        .unwrap();
    assert!(
        score.replay.is_none(),
        "has_replay must not keep claiming an inaccessible replay"
    );
}

#[tokio::test]
async fn service_resynchronizes_corrupt_blobs() {
    let storage = Arc::new(MemoryStorage::new());
    let blobs = Arc::new(MemoryReplayBlobStore::new());
    let service = ReplayService::new(storage.clone(), blobs.clone());
    let score_id = seed_score(&storage, "replay-svc-4").await;

    let reference = service
        .attach_replay(score_id, ReplayFormat::StableOsr, b"data")
        .await
        .unwrap();

    // Corrupt the blob out-of-band (same key, different bytes).
    blobs
        .put_replay(score_id, ReplayFormat::StableOsr, b"tampered")
        .await
        .unwrap();

    assert!(service.get_replay(score_id).await.unwrap().is_none());
    let score = (storage.as_ref() as &dyn ScoreRepository)
        .find_score(score_id)
        .await
        .unwrap()
        .unwrap();
    assert!(score.replay.is_none());
    let _ = reference;
}
