//! Integration tests for the v0.10.0 media subsystem, avatar/profile-cover
//! workflows, beatmap artwork, news management/artwork and web auth
//! boundaries. Real HTTP over in-memory storage + in-memory media blobs.

use std::io::{Cursor, Write};
use std::sync::Arc;
use std::time::Duration;

use nagoya_beatmaps::MockSetProvider;
use nagoya_core::{
    AccountService, AuthRateLimit, MediaConfig, MediaService, NewsService, PresenceService,
    RankingService, SessionService, UserRepository,
};
use nagoya_domain::{
    BeatmapId, BeatmapMetadata, BeatmapSetMetadata, BeatmapStatus, BeatmapsetId, ClientPrivileges,
    Ruleset, Timestamp, UserId,
};
use nagoya_lazer_gateway::{router, LazerGatewayState};
use nagoya_social::{MessageRouter, SocialConfig, SocialRepository, SocialService};
use nagoya_storage::{MemoryMediaBlobStore, MemoryStorage};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

struct TestServer {
    addr: std::net::SocketAddr,
    storage: Arc<MemoryStorage>,
    social: Arc<SocialService>,
    shutdown: tokio::sync::oneshot::Sender<()>,
}

struct RawResponse {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl RawResponse {
    fn json(&self) -> serde_json::Value {
        serde_json::from_slice(&self.body).expect("JSON response")
    }
}

impl TestServer {
    async fn start() -> Self {
        Self::start_with_limits(MediaConfig::default()).await
    }

    async fn start_with_limits(media_config: MediaConfig) -> Self {
        let storage = Arc::new(MemoryStorage::new());
        let accounts = Arc::new(AccountService::new(
            storage.clone(),
            AuthRateLimit {
                capacity: 1000,
                refill_per_sec: 100.0,
            },
        ));
        let sessions = Arc::new(SessionService::new(
            storage.clone(),
            Duration::from_secs(3600),
        ));
        let presence = Arc::new(PresenceService::new());
        let social = Arc::new(SocialService::new(
            storage.clone(),
            storage.clone(),
            Arc::new(MessageRouter::new()),
            SocialConfig::default(),
        ));
        let news = Arc::new(NewsService::new(storage.clone(), storage.clone()));
        let media = Arc::new(MediaService::new(
            storage.clone(),
            storage.clone(),
            storage.clone(),
            Arc::new(MemoryMediaBlobStore::new()),
            media_config,
        ));
        let state = LazerGatewayState::new(accounts, sessions, presence, Duration::from_secs(3600))
            .with_social(social.clone())
            .with_news(news)
            .with_media(media)
            .with_ranking(Arc::new(RankingService::new(storage.clone())))
            .with_beatmap_sets(Arc::new(mock_sets()))
            .with_cookie_secure(false);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        let app = router(Arc::new(state));
        tokio::spawn(async move {
            axum::serve(
                listener,
                app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
            )
            .with_graceful_shutdown(async move {
                let _ = rx.await;
            })
            .await
            .unwrap();
        });
        Self {
            addr,
            storage,
            social,
            shutdown: tx,
        }
    }

    async fn register_and_login(&self, username: &str) -> (i64, String, String) {
        let reg = request(
            self.addr,
            "POST",
            "/api/v2/users",
            &[("Content-Type", "application/json")],
            format!(r#"{{"username":"{username}","password":"correct-horse-9"}}"#).as_bytes(),
        )
        .await;
        assert_eq!(reg.status, 201, "{:?}", reg.json());
        let id = reg.json()["id"].as_i64().unwrap();
        let login = request(
            self.addr,
            "POST",
            "/api/v2/auth/login",
            &[("Content-Type", "application/json")],
            format!(r#"{{"username":"{username}","password":"correct-horse-9"}}"#).as_bytes(),
        )
        .await;
        assert_eq!(login.status, 200);
        let body = login.json();
        let csrf = body["csrf_token"].as_str().unwrap().to_owned();
        let cookie = login
            .headers
            .iter()
            .filter(|(k, _)| k == "set-cookie")
            .filter_map(|(_, v)| v.split(';').next())
            .filter(|pair| pair.starts_with("nagoya_session=") || pair.starts_with("nagoya_csrf="))
            .collect::<Vec<_>>()
            .join("; ");
        assert!(cookie.contains("nagoya_session="));
        assert!(cookie.contains("nagoya_csrf="));
        (id, cookie, csrf)
    }

    async fn make_moderator(&self, user_id: i64) {
        let uid = UserId::new(user_id as i32).unwrap();
        let stored = self.storage.find_user_by_id(uid).await.unwrap().unwrap();
        let privileges = ClientPrivileges(stored.user.privileges.0 | ClientPrivileges::MODERATOR);
        self.storage
            .set_user_privileges(uid, privileges)
            .await
            .unwrap();
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        let shutdown = std::mem::replace(&mut self.shutdown, tx);
        let _ = shutdown.send(());
        drop(rx);
    }
}

fn mock_sets() -> MockSetProvider {
    let beatmap = BeatmapMetadata {
        beatmap_id: BeatmapId::new_trusted(90011),
        beatmapset_id: BeatmapsetId::new_trusted(9001),
        md5: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_owned(),
        status: BeatmapStatus::Ranked,
        ruleset: Ruleset::Osu,
        mapper: "mapper".to_owned(),
        title: "Artwork Test".to_owned(),
        artist: "Artist".to_owned(),
        version: "Normal".to_owned(),
        difficulty_rating: 3.0,
        hp_drain: 5.0,
        circle_size: 4.0,
        overall_difficulty: 6.0,
        approach_rate: 7.0,
        bpm: 160.0,
        hit_length_ms: 60_000,
        total_length_ms: 70_000,
        count_circles: 100,
        count_sliders: 0,
        count_spinners: 0,
        last_updated: None,
        ranked_date: Some(Timestamp::from_unix(1_700_000_000)),
    };
    let set = BeatmapSetMetadata {
        beatmapset_id: BeatmapsetId::new_trusted(9001),
        title: "Artwork Test".to_owned(),
        artist: "Artist".to_owned(),
        creator: "mapper".to_owned(),
        creator_user_id: None,
        status: BeatmapStatus::Ranked,
        bpm: 160.0,
        source: String::new(),
        tags: vec![],
        featured_artist: false,
        has_video: false,
        has_storyboard: false,
        beatmaps: vec![beatmap],
        last_updated: None,
        ranked_date: Some(Timestamp::from_unix(1_700_000_000)),
        submitted_date: None,
    };
    MockSetProvider::new(vec![set])
}

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut image = image::RgbImage::new(width, height);
    for (x, y, pixel) in image.enumerate_pixels_mut() {
        *pixel = image::Rgb([(x % 200) as u8, (y % 180) as u8, 70]);
    }
    let mut out = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(image)
        .write_to(&mut out, image::ImageFormat::Png)
        .unwrap();
    out.into_inner()
}

fn zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, data) in entries {
        writer.start_file(*name, options).unwrap();
        writer.write_all(data).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

fn multipart(field_name: &str, filename: &str, bytes: &[u8]) -> (String, Vec<u8>) {
    let boundary = "----nagoyaMediaBoundary";
    let mut body = Vec::new();
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"{field_name}\"; filename=\"{filename}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={boundary}"), body)
}

async fn request(
    addr: std::net::SocketAddr,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) -> RawResponse {
    let mut stream = TcpStream::connect(addr).await.unwrap();
    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nContent-Length: {}\r\n",
        body.len()
    );
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes()).await.unwrap();
    stream.write_all(body).await.unwrap();
    let mut raw = Vec::new();
    let mut buffer = [0u8; 8192];
    loop {
        match stream.read(&mut buffer).await {
            Ok(0) => break,
            Ok(read) => raw.extend_from_slice(&buffer[..read]),
            Err(err) if err.kind() == std::io::ErrorKind::ConnectionReset => break,
            Err(err) => panic!("read response: {err}"),
        }
    }
    let split = raw
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .unwrap_or(raw.len());
    let head = String::from_utf8_lossy(&raw[..split]);
    let mut lines = head.lines();
    let status = lines
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse().ok())
        .unwrap_or(0);
    let headers = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_owned()))
        .collect();
    RawResponse {
        status,
        headers,
        body: raw[(split + 4).min(raw.len())..].to_vec(),
    }
}

fn header<'a>(response: &'a RawResponse, name: &str) -> Option<&'a str> {
    response
        .headers
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
}

#[tokio::test]
async fn avatar_upload_requires_auth_csrf_valid_image_and_serves_cached_variants() {
    let server = TestServer::start().await;
    let (user_id, cookie, csrf) = server.register_and_login("alice").await;
    let (ctype, body) = multipart("file", "avatar.png", &png(400, 300));
    let auth_cookie = cookie.clone();

    // Unauthenticated upload rejected.
    let unauth = request(
        server.addr,
        "POST",
        "/api/v2/auth/avatar",
        &[("Content-Type", &ctype)],
        &body,
    )
    .await;
    assert_eq!(unauth.status, 401);

    // Cookie without CSRF rejected.
    let no_csrf = request(
        server.addr,
        "POST",
        "/api/v2/auth/avatar",
        &[("Content-Type", &ctype), ("Cookie", &auth_cookie)],
        &body,
    )
    .await;
    assert_eq!(no_csrf.status, 403);

    // Invalid image rejected and unsupported format rejected.
    let (bad_ctype, bad_body) = multipart(
        "file",
        "bad.png",
        b"\x89PNG\r\n\x1a\nnot-a-real-png-payload",
    );
    let invalid = request(
        server.addr,
        "POST",
        "/api/v2/auth/avatar",
        &[
            ("Content-Type", &bad_ctype),
            ("Cookie", &auth_cookie),
            ("X-CSRF-Token", &csrf),
        ],
        &bad_body,
    )
    .await;
    assert_eq!(invalid.status, 422);
    let (bmp_ctype, bmp_body) = multipart("file", "x.bmp", b"BM\x00\x00\x00\x00\x00\x00\x00\x00");
    let unsupported = request(
        server.addr,
        "POST",
        "/api/v2/auth/avatar",
        &[
            ("Content-Type", &bmp_ctype),
            ("Cookie", &auth_cookie),
            ("X-CSRF-Token", &csrf),
        ],
        &bmp_body,
    )
    .await;
    assert_eq!(unsupported.status, 415);

    // Valid upload.
    let uploaded = request(
        server.addr,
        "POST",
        "/api/v2/auth/avatar",
        &[
            ("Content-Type", &ctype),
            ("Cookie", &auth_cookie),
            ("X-CSRF-Token", &csrf),
        ],
        &body,
    )
    .await;
    assert_eq!(uploaded.status, 200, "{:?}", uploaded.json());
    let json = uploaded.json();
    let avatar_url = json["avatar_url"].as_str().unwrap().to_owned();
    assert!(avatar_url.starts_with("/api/v2/media/"));
    assert!(avatar_url.ends_with("/thumb"));
    let media_id = json["media"]["id"].as_u64().unwrap();

    // Profile API reflects the real avatar_url/cover fields.
    let profile = request(
        server.addr,
        "GET",
        &format!("/api/v2/users/{user_id}"),
        &[],
        b"",
    )
    .await;
    assert_eq!(profile.status, 200);
    assert_eq!(
        profile.json()["avatar_url"].as_str(),
        Some(avatar_url.as_str())
    );

    // Media variant delivery: public, immutable cache, ETag + 304.
    let image = request(server.addr, "GET", &avatar_url, &[], b"").await;
    assert_eq!(image.status, 200);
    assert_eq!(header(&image, "content-type"), Some("image/png"));
    assert!(header(&image, "cache-control")
        .unwrap_or("")
        .contains("immutable"));
    let etag = header(&image, "etag").unwrap().to_owned();
    let not_modified = request(
        server.addr,
        "GET",
        &avatar_url,
        &[("If-None-Match", &etag)],
        b"",
    )
    .await;
    assert_eq!(not_modified.status, 304);
    let original = request(
        server.addr,
        "GET",
        &format!("/api/v2/media/{media_id}/original"),
        &[],
        b"",
    )
    .await;
    assert_eq!(original.status, 200);
    let decoded = image::load_from_memory(&original.body).unwrap();
    assert_eq!((decoded.width(), decoded.height()), (400, 300));
    let missing = request(
        server.addr,
        "GET",
        &format!("/api/v2/media/{media_id}/../secret"),
        &[],
        b"",
    )
    .await;
    assert_eq!(missing.status, 404);
    let bad_variant = request(
        server.addr,
        "GET",
        &format!("/api/v2/media/{media_id}/huge"),
        &[],
        b"",
    )
    .await;
    assert_eq!(bad_variant.status, 404);

    // Another user cannot replace/remove Alice's avatar via their own session;
    // their upload only touches their own reference.
    let (other_id, other_cookie, other_csrf) = server.register_and_login("bob").await;
    let other_auth = other_cookie.clone();
    let other_upload = request(
        server.addr,
        "POST",
        "/api/v2/auth/avatar",
        &[
            ("Content-Type", &ctype),
            ("Cookie", &other_auth),
            ("X-CSRF-Token", &other_csrf),
        ],
        &body,
    )
    .await;
    assert_eq!(other_upload.status, 200);
    let alice_after = request(
        server.addr,
        "GET",
        &format!("/api/v2/users/{user_id}"),
        &[],
        b"",
    )
    .await;
    assert_eq!(
        alice_after.json()["avatar_url"].as_str(),
        Some(avatar_url.as_str())
    );
    let bob_after = request(
        server.addr,
        "GET",
        &format!("/api/v2/users/{other_id}"),
        &[],
        b"",
    )
    .await;
    assert_ne!(
        bob_after.json()["avatar_url"].as_str(),
        Some(avatar_url.as_str())
    );

    // Removal requires CSRF and restores the default fallback + deletes blobs.
    let delete_no_csrf = request(
        server.addr,
        "DELETE",
        "/api/v2/auth/avatar",
        &[("Cookie", &auth_cookie)],
        b"",
    )
    .await;
    assert_eq!(delete_no_csrf.status, 403);
    let deleted = request(
        server.addr,
        "DELETE",
        "/api/v2/auth/avatar",
        &[("Cookie", &auth_cookie), ("X-CSRF-Token", &csrf)],
        b"",
    )
    .await;
    assert_eq!(deleted.status, 200);
    assert!(deleted.json()["avatar_url"].is_null());
    let gone = request(server.addr, "GET", &avatar_url, &[], b"").await;
    assert_eq!(gone.status, 404);
}

#[tokio::test]
async fn profile_cover_upload_and_remove_work() {
    let server = TestServer::start().await;
    let (_id, cookie, csrf) = server.register_and_login("coveruser").await;
    let auth = cookie.clone();
    let (ctype, body) = multipart("file", "cover.png", &png(1200, 600));
    let up = request(
        server.addr,
        "POST",
        "/api/v2/auth/profile-cover",
        &[
            ("Content-Type", &ctype),
            ("Cookie", &auth),
            ("X-CSRF-Token", &csrf),
        ],
        &body,
    )
    .await;
    assert_eq!(up.status, 200, "{:?}", up.json());
    let url = up.json()["profile_cover_url"].as_str().unwrap().to_owned();
    assert!(url.ends_with("/original"));
    let removed = request(
        server.addr,
        "DELETE",
        "/api/v2/auth/profile-cover",
        &[("Cookie", &auth), ("X-CSRF-Token", &csrf)],
        b"",
    )
    .await;
    assert_eq!(removed.status, 200);
    assert!(removed.json()["profile_cover_url"].is_null());
    assert_eq!(
        request(server.addr, "GET", &url, &[], b"").await.status,
        404
    );
}

#[tokio::test]
async fn beatmap_artwork_is_moderator_managed_archive_safe_and_decorates_beatsets() {
    let server = TestServer::start().await;
    let (_, user_cookie, user_csrf) = server.register_and_login("player").await;
    let user_auth = user_cookie.clone();
    let (mod_id, mod_cookie, mod_csrf) = server.register_and_login("moderator").await;
    server.make_moderator(mod_id).await;
    let mod_auth = mod_cookie.clone();
    let image = png(600, 600);
    let (ctype, body) = multipart("file", "cover.png", &image);

    // Non-moderators are denied.
    let denied = request(
        server.addr,
        "POST",
        "/api/v2/mod/beatmapsets/9001/cover",
        &[
            ("Content-Type", &ctype),
            ("Cookie", &user_auth),
            ("X-CSRF-Token", &user_csrf),
        ],
        &body,
    )
    .await;
    assert_eq!(denied.status, 403);

    // Unknown beatmapset rejected.
    let unknown = request(
        server.addr,
        "POST",
        "/api/v2/mod/beatmapsets/123456/cover",
        &[
            ("Content-Type", &ctype),
            ("Cookie", &mod_auth),
            ("X-CSRF-Token", &mod_csrf),
        ],
        &body,
    )
    .await;
    assert_eq!(unknown.status, 404);

    // Valid upload exposes covers in set/search JSON.
    let uploaded = request(
        server.addr,
        "POST",
        "/api/v2/mod/beatmapsets/9001/cover",
        &[
            ("Content-Type", &ctype),
            ("Cookie", &mod_auth),
            ("X-CSRF-Token", &mod_csrf),
        ],
        &body,
    )
    .await;
    assert_eq!(uploaded.status, 200, "{:?}", uploaded.json());
    let covers = uploaded.json()["covers"].clone();
    assert!(covers["card"].as_str().unwrap().ends_with("/thumb"));
    let set = request(server.addr, "GET", "/api/v2/beatmapsets/9001", &[], b"").await;
    assert_eq!(set.json()["covers"]["cover"], covers["cover"]);
    let search = request(
        server.addr,
        "GET",
        "/api/v2/beatmapsets/search?q=artwork",
        &[],
        b"",
    )
    .await;
    assert_eq!(
        search.json()["beatmapsets"][0]["covers"]["card"],
        covers["card"]
    );

    // Archive upload: bounded extraction picks the cover image.
    let osz = zip(&[("map/readme.txt", b"hi"), ("map/cover.png", &image)]);
    let (archive_ctype, archive_body) = multipart("archive", "map.osz", &osz);
    let from_archive = request(
        server.addr,
        "POST",
        "/api/v2/mod/beatmapsets/9001/cover",
        &[
            ("Content-Type", &archive_ctype),
            ("Cookie", &mod_auth),
            ("X-CSRF-Token", &mod_csrf),
        ],
        &archive_body,
    )
    .await;
    assert_eq!(from_archive.status, 200, "{:?}", from_archive.json());
    // The old cover blobs are cleaned up after replacement.
    let old_card = covers["card"].as_str().unwrap();
    assert_eq!(
        request(server.addr, "GET", old_card, &[], b"").await.status,
        404
    );

    // Traversal entry in an untrusted archive is rejected.
    let traversal = zip(&[("../cover.png", &image)]);
    let (t_ctype, t_body) = multipart("archive", "bad.osz", &traversal);
    let rejected = request(
        server.addr,
        "POST",
        "/api/v2/mod/beatmapsets/9001/cover",
        &[
            ("Content-Type", &t_ctype),
            ("Cookie", &mod_auth),
            ("X-CSRF-Token", &mod_csrf),
        ],
        &t_body,
    )
    .await;
    assert_eq!(rejected.status, 422);

    // Delete cover (moderator + CSRF).
    let no_csrf = request(
        server.addr,
        "DELETE",
        "/api/v2/mod/beatmapsets/9001/cover",
        &[("Cookie", &mod_auth)],
        b"",
    )
    .await;
    assert_eq!(no_csrf.status, 403);
    let removed = request(
        server.addr,
        "DELETE",
        "/api/v2/mod/beatmapsets/9001/cover",
        &[("Cookie", &mod_auth), ("X-CSRF-Token", &mod_csrf)],
        b"",
    )
    .await;
    assert_eq!(removed.status, 200);
    let set_after = request(server.addr, "GET", "/api/v2/beatmapsets/9001", &[], b"").await;
    assert!(set_after.json().get("covers").is_none());
}

#[tokio::test]
async fn news_management_drafts_publishing_artwork_and_public_listing() {
    let server = TestServer::start().await;
    let (_, user_cookie, user_csrf) = server.register_and_login("reader").await;
    let user_auth = user_cookie.clone();
    let (mod_id, mod_cookie, mod_csrf) = server.register_and_login("editor").await;
    server.make_moderator(mod_id).await;
    let mod_auth = mod_cookie.clone();

    let create_body =
        r##"{"title":"Draft Announcement","body":"# Hello\n\nDraft body.","visible":false}"##;
    // Non-moderators cannot manage news.
    let denied = request(
        server.addr,
        "POST",
        "/api/v2/mod/news",
        &[
            ("Content-Type", "application/json"),
            ("Cookie", &user_auth),
            ("X-CSRF-Token", &user_csrf),
        ],
        create_body.as_bytes(),
    )
    .await;
    assert_eq!(denied.status, 403);
    // CSRF required for cookie writes.
    let no_csrf = request(
        server.addr,
        "POST",
        "/api/v2/mod/news",
        &[("Content-Type", "application/json"), ("Cookie", &mod_auth)],
        create_body.as_bytes(),
    )
    .await;
    assert_eq!(no_csrf.status, 403);
    let created = request(
        server.addr,
        "POST",
        "/api/v2/mod/news",
        &[
            ("Content-Type", "application/json"),
            ("Cookie", &mod_auth),
            ("X-CSRF-Token", &mod_csrf),
        ],
        create_body.as_bytes(),
    )
    .await;
    assert_eq!(created.status, 201, "{:?}", created.json());
    let created_json = created.json();
    let post_id = created_json["id"].as_u64().unwrap();
    assert_eq!(created_json["visible"].as_bool(), Some(false));
    assert_eq!(created_json["status"].as_str(), Some("draft"));

    // Drafts are not in the public listing, but visible in the admin list.
    let public_empty = request(server.addr, "GET", "/api/v2/news", &[], b"").await;
    assert_eq!(
        public_empty.json()["news_posts"].as_array().unwrap().len(),
        0
    );
    let admin_list = request(
        server.addr,
        "GET",
        "/api/v2/mod/news",
        &[("Cookie", &mod_auth)],
        b"",
    )
    .await;
    assert_eq!(admin_list.status, 200);
    assert_eq!(admin_list.json()["posts"][0]["id"].as_u64(), Some(post_id));

    // Artwork upload (moderator only + CSRF) attaches and appears publicly.
    let (ctype, image_body) = multipart("file", "art.png", &png(800, 450));
    let art = request(
        server.addr,
        "POST",
        &format!("/api/v2/mod/news/{post_id}/artwork"),
        &[
            ("Content-Type", &ctype),
            ("Cookie", &mod_auth),
            ("X-CSRF-Token", &mod_csrf),
        ],
        &image_body,
    )
    .await;
    assert_eq!(art.status, 200, "{:?}", art.json());
    let artwork_url = art.json()["artwork_url"].as_str().unwrap().to_owned();
    assert!(artwork_url.ends_with("/original"));
    assert_eq!(
        request(server.addr, "GET", &artwork_url, &[], b"")
            .await
            .status,
        200
    );

    // Publish + edit content.
    let update_body = r##"{"title":"Published Announcement","slug":"published-announcement","body":"# Published\n\nLive now.","visible":true}"##;
    let updated = request(
        server.addr,
        "PUT",
        &format!("/api/v2/mod/news/{post_id}"),
        &[
            ("Content-Type", "application/json"),
            ("Cookie", &mod_auth),
            ("X-CSRF-Token", &mod_csrf),
        ],
        update_body.as_bytes(),
    )
    .await;
    assert_eq!(updated.status, 200, "{:?}", updated.json());
    assert_eq!(updated.json()["visible"].as_bool(), Some(true));
    assert_eq!(updated.json()["status"].as_str(), Some("published"));

    let public = request(server.addr, "GET", "/api/v2/news", &[], b"").await;
    let post = &public.json()["news_posts"][0];
    assert_eq!(post["title"].as_str(), Some("Published Announcement"));
    assert_eq!(post["artwork_url"].as_str(), Some(artwork_url.as_str()));
    let detail = request(
        server.addr,
        "GET",
        &format!("/api/v2/news/{post_id}"),
        &[],
        b"",
    )
    .await;
    assert!(detail.json()["content_markdown"]
        .as_str()
        .unwrap()
        .contains("Live now"));
    assert_eq!(
        detail.json()["artwork_url"].as_str(),
        Some(artwork_url.as_str())
    );

    // Duplicate slug conflict is honest.
    let duplicate = request(
        server.addr,
        "POST",
        "/api/v2/mod/news",
        &[
            ("Content-Type", "application/json"),
            ("Cookie", &mod_auth),
            ("X-CSRF-Token", &mod_csrf),
        ],
        br#"{"title":"Other","slug":"published-announcement","body":"Body","visible":true}"#,
    )
    .await;
    assert_eq!(duplicate.status, 409);

    // Delete removes the post and unreferenced artwork.
    let deleted = request(
        server.addr,
        "DELETE",
        &format!("/api/v2/mod/news/{post_id}"),
        &[("Cookie", &mod_auth), ("X-CSRF-Token", &mod_csrf)],
        b"",
    )
    .await;
    assert_eq!(deleted.status, 204);
    assert_eq!(
        request(server.addr, "GET", &artwork_url, &[], b"")
            .await
            .status,
        404
    );
    let public_after = request(server.addr, "GET", "/api/v2/news", &[], b"").await;
    assert_eq!(
        public_after.json()["news_posts"].as_array().unwrap().len(),
        0
    );
}

#[tokio::test]
async fn notification_and_relation_endpoints_accept_cookie_auth_with_csrf() {
    let server = TestServer::start().await;
    let (alice_id, alice_cookie, alice_csrf) = server.register_and_login("alice2").await;
    let (bob_id, bob_cookie, bob_csrf) = server.register_and_login("bob2").await;
    let alice_auth = alice_cookie.clone();
    let bob_auth = bob_cookie.clone();

    // Seed a persistent notification for Alice through the shared social service.
    let alice_uid = UserId::new(alice_id as i32).unwrap();
    server
        .social
        .notify_user(&nagoya_social::NewNotification {
            user_id: alice_uid,
            name: "test_event".to_owned(),
            object_type: Some("room".to_owned()),
            object_id: Some(7),
            source_user_id: Some(UserId::new(bob_id as i32).unwrap()),
            details: r#"{"message":"hello"}"#.to_owned(),
            idempotency_key: None,
            created_at: Timestamp::now(),
        })
        .await
        .unwrap();
    let bundle = request(
        server.addr,
        "GET",
        "/api/v2/notifications",
        &[("Cookie", &alice_auth)],
        b"",
    )
    .await;
    assert_eq!(bundle.status, 200);
    assert_eq!(bundle.json()["unread_count"].as_u64(), Some(1));
    let notif_id = bundle.json()["notifications"][0]["id"].as_u64().unwrap();
    // Mark-read requires CSRF for cookie auth.
    let no_csrf = request(
        server.addr,
        "POST",
        "/api/v2/notifications/mark-read",
        &[
            ("Content-Type", "application/json"),
            ("Cookie", &alice_auth),
        ],
        format!(r#"{{"ids":[{notif_id}]}}"#).as_bytes(),
    )
    .await;
    assert_eq!(no_csrf.status, 403);
    let marked = request(
        server.addr,
        "POST",
        "/api/v2/notifications/mark-read",
        &[
            ("Content-Type", "application/json"),
            ("Cookie", &alice_auth),
            ("X-CSRF-Token", &alice_csrf),
        ],
        format!(r#"{{"ids":[{notif_id}]}}"#).as_bytes(),
    )
    .await;
    assert_eq!(marked.status, 204);
    let after = request(
        server.addr,
        "GET",
        "/api/v2/notifications",
        &[("Cookie", &alice_auth)],
        b"",
    )
    .await;
    assert_eq!(after.json()["unread_count"].as_u64(), Some(0));
    assert_eq!(
        after.json()["notifications"][0]["is_read"].as_bool(),
        Some(true)
    );

    // Friends/blocks/mutes accept cookie auth, require CSRF on mutations.
    let add_no_csrf = request(
        server.addr,
        "POST",
        &format!("/api/v2/friends?target={bob_id}"),
        &[("Cookie", &alice_auth)],
        b"",
    )
    .await;
    assert_eq!(add_no_csrf.status, 403);
    let add = request(
        server.addr,
        "POST",
        &format!("/api/v2/friends?target={bob_id}"),
        &[("Cookie", &alice_auth), ("X-CSRF-Token", &alice_csrf)],
        b"",
    )
    .await;
    assert_eq!(add.status, 200);
    let friends = request(
        server.addr,
        "GET",
        "/api/v2/friends",
        &[("Cookie", &alice_auth)],
        b"",
    )
    .await;
    assert_eq!(friends.json()[0]["target_id"].as_i64(), Some(bob_id));
    let block = request(
        server.addr,
        "POST",
        &format!("/api/v2/blocks?target={bob_id}"),
        &[("Cookie", &alice_auth), ("X-CSRF-Token", &alice_csrf)],
        b"",
    )
    .await;
    assert_eq!(block.status, 200);
    let blocks = request(
        server.addr,
        "GET",
        "/api/v2/blocks",
        &[("Cookie", &alice_auth)],
        b"",
    )
    .await;
    assert_eq!(blocks.json()[0]["relation_type"].as_str(), Some("block"));
    let mute = request(
        server.addr,
        "POST",
        &format!("/api/v2/mutes?target={bob_id}"),
        &[("Cookie", &alice_auth), ("X-CSRF-Token", &alice_csrf)],
        b"",
    )
    .await;
    assert_eq!(mute.status, 200);
    let mutes = request(
        server.addr,
        "GET",
        "/api/v2/mutes",
        &[("Cookie", &alice_auth)],
        b"",
    )
    .await;
    assert_eq!(mutes.json()[0]["relation_type"].as_str(), Some("mute"));
    // Bob cannot see Alice's relationships.
    let bob_friends = request(
        server.addr,
        "GET",
        "/api/v2/friends",
        &[("Cookie", &bob_auth)],
        b"",
    )
    .await;
    assert_eq!(bob_friends.json().as_array().unwrap().len(), 0);
    let _ = bob_csrf;
}
