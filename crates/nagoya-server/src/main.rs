//! # nagoya-server
//!
//! The Nagoya server executable. Owns all dependency wiring (ADR-0001):
//! storage selection, service construction, gateway mounting and
//! graceful shutdown. Also provides the controlled local-development
//! account provisioning command (`nagoya create-user`).
//!
//! Configuration is via environment variables (12-factor, self-host
//! friendly); see `docs/development.md`:
//!
//! | Variable | Default | Meaning |
//! |---|---|---|
//! | `NAGOYA_BIND` | `127.0.0.1:8080` | HTTP bind address |
//! | `NAGOYA_DATABASE_URL` | unset | PostgreSQL URL; unset = in-memory storage (dev) |
//! | `NAGOYA_LOG` | `info` | tracing filter |
//! | `NAGOYA_SESSION_TTL_SECS` | `86400` | session TTL |
//! | `NAGOYA_OAUTH_CLIENTS_FILE` | unset | OAuth2 client registry JSON; unset = open development mode (not for production) |
//! | `NAGOYA_BEATMAP_PROVIDER` | `mock` | `mock` (development) or `official` (requires the `official-api` feature + `NAGOYA_OSU_CLIENT_ID`/`NAGOYA_OSU_CLIENT_SECRET`) |
//! | `NAGOYA_BEATMAP_CACHE_TTL_SECS` | `3600` | beatmap metadata cache TTL |
//! | `NAGOYA_BEATMAP_FILE_BASE_URL` | unset | base URL for .osu file downloads (`{base}/osu/{id}`); unset = no file source (pp calculation unavailable) |
//! | `NAGOYA_NOTIFICATIONS_WS_URL` | unset | public WebSocket URL advertised to lazer clients as `notification_endpoint` (realtime chat socket) |
//! | `NAGOYA_REGISTRATION_ENABLED` | `true` | self-service registration (`POST /api/v2/users`); `false`/`0` disables |
//! | `NAGOYA_SHUTDOWN_GRACE_SECS` | `10` | bounded graceful-shutdown connection drain |
//! | `NAGOYA_WEB_ORIGINS` | unset | comma-separated allowed `Origin` values for the browser realtime socket (v0.11.0); unset = same-host origins only |
//! | `NAGOYA_MEDIA_PER_USER_BYTES` | `67108864` | per-user stored media budget (v0.11.0) |
//! | `NAGOYA_MEDIA_GLOBAL_BYTES` | `8589934592` | global media storage budget (v0.11.0) |
//! | `NAGOYA_MEDIA_UPLOADS_PER_MINUTE` | `12` | per-user upload rate limit (v0.11.0) |
//! | `NAGOYA_MEDIA_MAX_CONCURRENT_PROCESSING` | `2` | concurrent image decodes process-wide (v0.11.0) |
//!
//! Numeric settings are validated at startup: malformed values abort
//! with a clear error instead of silently falling back to defaults
//! (v0.8.0).

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::response::IntoResponse;
use clap::{Parser, Subcommand};
use nagoya_bancho_gateway::{router as bancho_router, BanchoGatewayConfig, BanchoGatewayState};
use nagoya_beatmaps::{
    BeatmapFileProvider, BeatmapProvider, CachingProvider, MemoryBeatmapCache, MockFileProvider,
    MockProvider,
};
#[cfg(feature = "official-api")]
use nagoya_beatmaps::{RateLimitedProvider, RetryingProvider};
use nagoya_core::{AccountService, AuthRateLimit, PresenceService, SessionService};
use nagoya_domain::CredentialKind;
use nagoya_lazer_gateway::{
    router as lazer_router, ClientRegistry, LazerGatewayState, ScoreServices,
};
use nagoya_performance::PerformanceCalculator;
use nagoya_social::{ChannelKind, MessageRouter, SocialConfig, SocialService};
use nagoya_storage::MemoryStorage;
use tracing::{error, info, warn};
use tracing_subscriber::EnvFilter;

/// Nagoya server command line.
#[derive(Debug, Parser)]
#[command(name = "nagoya", version, about = "Nagoya osu! server engine")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Run the server (Bancho gateway for osu!stable).
    Run(RunArgs),
    /// Create a local development account (controlled provisioning).
    CreateUser(CreateUserArgs),
    /// Hash an OAuth2 client secret for the client registry configuration.
    ///
    /// Prompts for the secret with hidden input (never via argv) and prints
    /// the Argon2id PHC hash to paste into the `secret_phc` field of the
    /// `NAGOYA_OAUTH_CLIENTS_FILE` JSON.
    #[command(name = "oauth-client-secret")]
    OAuthClientSecret,
    /// Create a chat channel (administrative; requires an acting
    /// moderator account).
    CreateChannel(AdminChannelArgs),
    /// Grant the moderator privilege to an account (requires an acting
    /// administrator; the first administrator is provisioned with
    /// `create-user --admin`).
    AddModerator(AdminUserArgs),
    /// Revoke the moderator privilege from an account (acting
    /// administrator).
    RemoveModerator(AdminUserArgs),
    /// Restrict an account (restricted users are treated as nonexistent
    /// by social features).
    RestrictAccount(AdminUserArgs),
    /// Remove the restricted flag from an account.
    UnrestrictAccount(AdminUserArgs),
    /// Silence a user (they cannot write chat messages until expiry).
    SilenceUser(AdminSilenceArgs),
    /// Remove a user's silence.
    UnsilenceUser(AdminUserArgs),
    /// Kick a user from a channel.
    KickUser(AdminKickArgs),
    /// Revoke all active sessions of a user.
    RevokeSessions(AdminUserArgs),
    /// List user reports (moderator only).
    ListReports(AdminReportsArgs),
    /// Resolve or dismiss a report (moderator only).
    ResolveReport(AdminResolveArgs),
    /// List the moderation audit log (moderator only).
    ListModerationActions(AdminActionsArgs),
    /// Rebuild player statistics and global ranks from the stored
    /// scores (safe ranking recalculation, v0.4.1).
    ///
    /// Reproducible: the result is a pure function of the stored scores
    /// and the pinned aggregation policy, so re-running converges to
    /// the same state and repairs drift from interrupted updates. Each
    /// bucket is replaced transactionally.
    RecalculateRankings(RecalculateRankingsArgs),
    /// Publish a news post (operator action; requires an acting
    /// moderator account). Served by `GET /api/v2/news` (v0.8.0).
    PublishNews(PublishNewsArgs),
    /// List published news posts (newest first; public data, no
    /// moderator required).
    ListNews(ListNewsArgs),
}

/// Common arguments for administrative commands. Authorization: the
/// acting `--moderator` account must hold the moderator privilege,
/// enforced by the same `nagoya-social` service checks that gate
/// gateway operations; every action is recorded in the append-only
/// moderation audit log. The CLI itself runs on the server host with
/// direct storage access (local operator trust boundary, documented in
/// docs/development.md) — no web dashboard is introduced.
#[derive(Debug, clap::Args)]
struct AdminArgs {
    /// Username of the acting moderator account (must hold the
    /// moderator privilege).
    #[arg(long)]
    moderator: String,

    /// PostgreSQL URL; unset = in-memory storage (ephemeral, dev only).
    #[arg(long, env = "NAGOYA_DATABASE_URL")]
    database_url: Option<String>,
}

#[derive(Debug, clap::Args)]
struct AdminChannelArgs {
    #[command(flatten)]
    admin: AdminArgs,

    /// Channel name (must start with '#').
    #[arg(long)]
    name: String,

    /// Channel topic.
    #[arg(long, default_value = "")]
    topic: String,

    /// Create a private (invite-only) channel instead of a public one.
    #[arg(long)]
    private: bool,

    /// Only moderators may write to the channel.
    #[arg(long)]
    moderated: bool,

    /// Disable message history retention for the channel.
    #[arg(long)]
    no_history: bool,
}

#[derive(Debug, clap::Args)]
struct AdminUserArgs {
    #[command(flatten)]
    admin: AdminArgs,

    /// Username of the target account.
    #[arg(long)]
    username: String,

    /// Audit reason (required for moderation actions).
    #[arg(long)]
    reason: String,
}

#[derive(Debug, clap::Args)]
struct AdminSilenceArgs {
    #[command(flatten)]
    admin: AdminArgs,

    /// Username of the target account.
    #[arg(long)]
    username: String,

    /// Silence duration in seconds.
    #[arg(long)]
    duration_secs: i64,

    /// Audit reason.
    #[arg(long)]
    reason: String,
}

#[derive(Debug, clap::Args)]
struct AdminKickArgs {
    #[command(flatten)]
    admin: AdminArgs,

    /// Username of the target account.
    #[arg(long)]
    username: String,

    /// Channel name to kick from.
    #[arg(long)]
    channel: String,

    /// Audit reason.
    #[arg(long)]
    reason: String,
}

#[derive(Debug, clap::Args)]
struct AdminReportsArgs {
    #[command(flatten)]
    admin: AdminArgs,

    /// Filter by status (open, resolved, dismissed).
    #[arg(long)]
    status: Option<String>,
}

#[derive(Debug, clap::Args)]
struct AdminResolveArgs {
    #[command(flatten)]
    admin: AdminArgs,

    /// Report ID.
    #[arg(long)]
    id: u64,

    /// Resolution: "resolved" or "dismissed".
    #[arg(long)]
    resolution: String,

    /// Resolution note (audit).
    #[arg(long)]
    note: String,
}

#[derive(Debug, clap::Args)]
struct AdminActionsArgs {
    #[command(flatten)]
    admin: AdminArgs,

    /// Filter by target username.
    #[arg(long)]
    username: Option<String>,
}

#[derive(Debug, clap::Args)]
struct PublishNewsArgs {
    #[command(flatten)]
    admin: AdminArgs,

    /// Post title.
    #[arg(long)]
    title: String,

    /// Markdown body.
    #[arg(long)]
    body: String,

    /// URL slug (lowercase alphanumerics and hyphens); derived from
    /// the title when omitted.
    #[arg(long)]
    slug: Option<String>,

    /// Author username; the acting moderator when omitted.
    #[arg(long)]
    author: Option<String>,
}

#[derive(Debug, clap::Args)]
struct ListNewsArgs {
    /// PostgreSQL URL; unset = in-memory storage (ephemeral, dev only).
    #[arg(long, env = "NAGOYA_DATABASE_URL")]
    database_url: Option<String>,
}

#[derive(Debug, clap::Args)]
struct RecalculateRankingsArgs {
    /// PostgreSQL URL; unset = in-memory storage (ephemeral, dev only).
    #[arg(long, env = "NAGOYA_DATABASE_URL")]
    database_url: Option<String>,

    /// Only recalculate this ruleset (osu, taiko, fruits, mania).
    #[arg(long)]
    ruleset: Option<String>,

    /// Only recalculate this category (vanilla, relax, autopilot).
    #[arg(long)]
    category: Option<String>,

    /// Only recalculate this client partition (stable, lazer).
    #[arg(long)]
    partition: Option<String>,
}

#[derive(Debug, clap::Args)]
struct RunArgs {
    /// HTTP bind address.
    #[arg(long, env = "NAGOYA_BIND", default_value = "127.0.0.1:8080")]
    bind: SocketAddr,
}

#[derive(Debug, clap::Args)]
struct CreateUserArgs {
    /// Username for the new account.
    #[arg(long)]
    username: String,

    /// Credential for the account. For `--kind stable-md5-hex` this is the
    /// 32-char lowercase MD5 hex digest the stable client sends; for
    /// `--kind raw-password` it is the raw password (lazer OAuth flow).
    ///
    /// Prefer the interactive hidden prompt (omit this option on a
    /// terminal) or the env var over passing secrets in argv, which is
    /// visible in process listings and shell history.
    #[arg(long, env = "NAGOYA_CREDENTIAL")]
    credential: Option<String>,

    /// Credential semantics (ADR-0005).
    #[arg(long, default_value = "stable-md5-hex")]
    kind: CredentialKindArg,

    /// PostgreSQL URL; unset = in-memory storage (ephemeral, dev only).
    #[arg(long, env = "NAGOYA_DATABASE_URL")]
    database_url: Option<String>,

    /// Provision the account with the moderator privilege. This is the
    /// bootstrap path for the first moderator (account provisioning is
    /// an operator-trust operation on the server host); later grants
    /// use `nagoya add-moderator` with an acting administrator.
    #[arg(long)]
    moderator: bool,

    /// Provision the account with the administrator privilege (OWNER).
    /// This is the bootstrap path for the first administrator
    /// (operator-trust provisioning on the server host); administrator
    /// actions such as `add-moderator` require an acting administrator
    /// (v0.9.1 hardening).
    #[arg(long)]
    admin: bool,
}

#[derive(Debug, Clone, Copy, clap::ValueEnum)]
enum CredentialKindArg {
    StableMd5Hex,
    RawPassword,
}

impl From<CredentialKindArg> for CredentialKind {
    fn from(value: CredentialKindArg) -> Self {
        match value {
            CredentialKindArg::StableMd5Hex => CredentialKind::StableMd5Hex,
            CredentialKindArg::RawPassword => CredentialKind::RawPassword,
        }
    }
}

/// Storage handle: either adapter behind the core ports.
/// Invite authorization policy (v0.11.0): the target's invite
/// permissions evaluated over the social friendship graph.
struct SocialInvitePolicy {
    social: Arc<SocialService>,
    preferences: Arc<nagoya_core::PreferenceService>,
}

#[async_trait::async_trait]
impl nagoya_multiplayer::InvitePolicy for SocialInvitePolicy {
    async fn allows_invite(
        &self,
        actor: nagoya_domain::UserId,
        target: nagoya_domain::UserId,
    ) -> bool {
        let prefs = self.preferences.get(target).await.unwrap_or_default();
        // Same direction as the PM policy: the target must have
        // friended the actor.
        let sender_is_friend = self.social.is_friend(target, actor).await.unwrap_or(false);
        prefs.allows_invite_from(sender_is_friend)
    }
}

enum Storage {
    Memory(Arc<MemoryStorage>),
    Postgres(Arc<nagoya_storage::PostgresStorage>),
}

impl Storage {
    fn user_repository(&self) -> Arc<dyn nagoya_core::UserRepository> {
        match self {
            Self::Memory(s) => s.clone(),
            Self::Postgres(s) => s.clone(),
        }
    }

    fn session_repository(&self) -> Arc<dyn nagoya_core::SessionRepository> {
        match self {
            Self::Memory(s) => s.clone(),
            Self::Postgres(s) => s.clone(),
        }
    }

    fn score_repository(&self) -> Arc<dyn nagoya_core::ScoreRepository> {
        match self {
            Self::Memory(s) => s.clone(),
            Self::Postgres(s) => s.clone(),
        }
    }

    fn score_token_repository(&self) -> Arc<dyn nagoya_core::ScoreTokenRepository> {
        match self {
            Self::Memory(s) => s.clone(),
            Self::Postgres(s) => s.clone(),
        }
    }

    fn social_repository(&self) -> Arc<dyn nagoya_social::SocialRepository> {
        match self {
            Self::Memory(s) => s.clone(),
            Self::Postgres(s) => s.clone(),
        }
    }

    fn multiplayer_repository(&self) -> Arc<dyn nagoya_multiplayer::MultiplayerRepository> {
        match self {
            Self::Memory(s) => s.clone(),
            Self::Postgres(s) => s.clone(),
        }
    }

    fn favourite_repository(&self) -> Arc<dyn nagoya_core::FavouriteRepository> {
        match self {
            Self::Memory(s) => s.clone(),
            Self::Postgres(s) => s.clone(),
        }
    }

    fn news_repository(&self) -> Arc<dyn nagoya_core::NewsRepository> {
        match self {
            Self::Memory(s) => s.clone(),
            Self::Postgres(s) => s.clone(),
        }
    }

    fn media_repository(&self) -> Arc<dyn nagoya_core::MediaRepository> {
        match self {
            Self::Memory(s) => s.clone(),
            Self::Postgres(s) => s.clone(),
        }
    }

    fn preference_repository(&self) -> Arc<dyn nagoya_core::PreferenceRepository> {
        match self {
            Self::Memory(s) => s.clone(),
            Self::Postgres(s) => s.clone(),
        }
    }

    fn rank_history_repository(&self) -> Arc<dyn nagoya_core::RankHistoryRepository> {
        match self {
            Self::Memory(s) => s.clone(),
            Self::Postgres(s) => s.clone(),
        }
    }

    fn beatmap_cache(&self) -> Arc<dyn nagoya_beatmaps::BeatmapCache> {
        match self {
            Self::Memory(_) => Arc::new(MemoryBeatmapCache::new()),
            Self::Postgres(s) => s.clone(),
        }
    }

    /// Storage reachability for the readiness probe (v0.8.0). The
    /// in-memory adapter is always ready; PostgreSQL answers a real
    /// `SELECT 1`.
    async fn ping(&self) -> bool {
        match self {
            Self::Memory(_) => true,
            Self::Postgres(s) => s.ping().await.is_ok(),
        }
    }
}

/// Import authorized cover artwork from locally supplied beatmapset
/// directories (`<set_id>/cover.{jpg,jpeg,png,webp}` or `cover.osz`).
/// Image validation, archive bounds, metadata stripping and thumbnails are
/// all enforced by the media service; existing covers are left untouched.
async fn import_local_beatmap_covers(
    media: &Arc<nagoya_core::MediaService>,
    root: &std::path::Path,
) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    let mut set_dirs: Vec<(u64, std::path::PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let set_id = name.parse::<u64>().ok()?;
            entry
                .file_type()
                .ok()
                .filter(|kind| kind.is_dir())
                .map(|_| (set_id, entry.path()))
        })
        .collect();
    set_dirs.sort_by_key(|(id, _)| *id);
    let max_bytes = media.config().max_upload_bytes;
    for (set_id, dir) in set_dirs {
        match media.beatmap_cover(set_id).await {
            Ok(Some(_)) => continue,
            Ok(None) => {}
            Err(err) => {
                warn!(%err, set_id, "beatmap cover lookup failed during local import");
                continue;
            }
        }
        let Ok(files) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut candidates: Vec<(u8, std::path::PathBuf)> = files
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                let stem = name.strip_prefix("cover.")?;
                let rank = match stem {
                    "jpg" | "jpeg" | "png" | "webp" => 0u8,
                    "osz" | "zip" => 1u8,
                    _ => return None,
                };
                entry
                    .file_type()
                    .ok()
                    .filter(|kind| kind.is_file())
                    .map(|_| (rank, entry.path()))
            })
            .collect();
        candidates.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        let Some((rank, path)) = candidates.first() else {
            continue;
        };
        let bytes = match std::fs::read(path) {
            Ok(bytes) if bytes.len() <= max_bytes => bytes,
            Ok(_) => {
                warn!(
                    set_id,
                    "local cover file exceeds the media upload bound; skipped"
                );
                continue;
            }
            Err(err) => {
                warn!(%err, set_id, "local cover file read failed");
                continue;
            }
        };
        let result = if *rank == 1 {
            media.set_beatmap_cover_from_archive(set_id, &bytes).await
        } else {
            media.set_beatmap_cover(set_id, &bytes).await
        };
        match result {
            Ok(asset) => info!(
                set_id,
                media_id = asset.id.0,
                "imported local beatmapset cover artwork"
            ),
            Err(err) => warn!(%err, set_id, "local beatmapset cover import rejected"),
        }
    }
}

async fn connect_storage(database_url: Option<&str>) -> anyhow::Result<Storage> {
    match database_url {
        Some(url) => {
            let storage = nagoya_storage::PostgresStorage::connect(url).await?;
            info!("using PostgreSQL storage");
            Ok(Storage::Postgres(Arc::new(storage)))
        }
        None => {
            info!(
                "NAGOYA_DATABASE_URL unset: using ephemeral in-memory storage (development only)"
            );
            Ok(Storage::Memory(Arc::new(MemoryStorage::new())))
        }
    }
}

/// Read a positive-integer environment setting (v0.8.0).
///
/// Unlike the previous `var().ok().and_then(parse).unwrap_or(default)`
/// pattern, a malformed value now fails startup with a clear error
/// instead of silently falling back to the default — silent fallbacks
/// made misconfigured production deployments hard to diagnose. `min`
/// bounds the value (interval settings must be non-zero; a zero period
/// panics `tokio::time::interval`).
fn env_u64(name: &str, default: u64, min: u64) -> anyhow::Result<u64> {
    match std::env::var(name) {
        Ok(raw) => {
            let value = raw.parse::<u64>().map_err(|_| {
                anyhow::anyhow!("invalid {name}: '{raw}' is not a non-negative integer")
            })?;
            if value < min {
                anyhow::bail!("invalid {name}: {value} is below the minimum {min}");
            }
            Ok(value)
        }
        Err(_) => Ok(default),
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_env("NAGOYA_LOG").unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let cli = Cli::parse();
    match cli.command {
        Command::Run(args) => run(args).await,
        Command::CreateUser(args) => create_user(args).await,
        Command::OAuthClientSecret => oauth_client_secret(),
        Command::CreateChannel(args) => admin_create_channel(args).await,
        Command::AddModerator(args) => admin_set_moderator(args, true).await,
        Command::RemoveModerator(args) => admin_set_moderator(args, false).await,
        Command::RestrictAccount(args) => admin_set_restricted(args, true).await,
        Command::UnrestrictAccount(args) => admin_set_restricted(args, false).await,
        Command::SilenceUser(args) => admin_silence(args).await,
        Command::UnsilenceUser(args) => admin_unsilence(args).await,
        Command::KickUser(args) => admin_kick(args).await,
        Command::RevokeSessions(args) => admin_revoke_sessions(args).await,
        Command::ListReports(args) => admin_list_reports(args).await,
        Command::ResolveReport(args) => admin_resolve_report(args).await,
        Command::ListModerationActions(args) => admin_list_actions(args).await,
        Command::RecalculateRankings(args) => admin_recalculate_rankings(args).await,
        Command::PublishNews(args) => admin_publish_news(args).await,
        Command::ListNews(args) => admin_list_news(args).await,
    }
}

/// Build the social service for administrative commands and resolve
/// the acting moderator (authorization: the account must hold the
/// moderator privilege, enforced again by every service method;
/// administrator-tier actions are additionally checked by the
/// service and by the command itself).
async fn admin_context(
    admin: &AdminArgs,
) -> anyhow::Result<(Storage, Arc<SocialService>, nagoya_domain::User)> {
    let storage = connect_storage(admin.database_url.as_deref()).await?;
    let social = Arc::new(SocialService::new(
        storage.social_repository(),
        storage.user_repository(),
        Arc::new(MessageRouter::new()),
        SocialConfig::default(),
    ));
    let moderator = storage
        .user_repository()
        .find_user_by_name(&admin.moderator)
        .await
        .map_err(|e| anyhow::anyhow!("moderator lookup failed: {e}"))?
        .map(|stored| stored.user)
        .ok_or_else(|| anyhow::anyhow!("acting moderator '{}' not found", admin.moderator))?;
    if !social.is_moderator(moderator.id).await? {
        anyhow::bail!(
            "acting account '{}' does not hold the moderator privilege",
            admin.moderator
        );
    }
    Ok((storage, social, moderator))
}

/// Resolve a target username to a user.
async fn admin_target(storage: &Storage, username: &str) -> anyhow::Result<nagoya_domain::User> {
    storage
        .user_repository()
        .find_user_by_name(username)
        .await
        .map_err(|e| anyhow::anyhow!("target lookup failed: {e}"))?
        .map(|stored| stored.user)
        .ok_or_else(|| anyhow::anyhow!("target user '{username}' not found"))
}

fn print_action(action: &nagoya_social::ModerationAction) {
    println!(
        "moderation action #{}: {} -> {} ({}){}",
        action.id.0,
        action.moderator_id,
        action.target_id,
        action.kind.as_str(),
        if action.reason.is_empty() {
            String::new()
        } else {
            format!(": {}", action.reason)
        }
    );
}

async fn admin_create_channel(args: AdminChannelArgs) -> anyhow::Result<()> {
    let (_storage, social, moderator) = admin_context(&args.admin).await?;
    let kind = if args.private {
        ChannelKind::Private
    } else {
        ChannelKind::Public
    };
    let channel = social
        .create_channel(
            &args.name,
            &args.topic,
            kind,
            args.moderated,
            !args.no_history,
        )
        .await
        .map_err(|e| anyhow::anyhow!("channel creation failed: {e}"))?;
    social
        .log_action(
            moderator.id,
            moderator.id,
            nagoya_social::ModerationActionKind::Warning,
            &format!("created channel {}", channel.name),
            Some(channel.id),
            None,
        )
        .await?;
    println!(
        "created channel {} (id {}, kind {}, moderated {}, history {})",
        channel.name,
        channel.id,
        channel.kind.as_str(),
        channel.moderated,
        channel.history_enabled
    );
    Ok(())
}

async fn admin_set_moderator(args: AdminUserArgs, grant: bool) -> anyhow::Result<()> {
    let (_storage, social, moderator) = admin_context(&args.admin).await?;
    // v0.9.1 hardening: granting/revoking the moderator privilege is an
    // administrator action; fail with a clear error before the service
    // rejects it.
    if !moderator.privileges.is_admin() {
        anyhow::bail!(
            "acting account '{}' is not an administrator (OWNER/DEVELOPER); \
             grant/revoke moderator requires the administrator tier \
             (bootstrap one with `create-user --admin`)",
            moderator.username
        );
    }
    let target = admin_target(&_storage, &args.username).await?;
    let action = social
        .set_moderator(moderator.id, target.id, grant, &args.reason)
        .await
        .map_err(|e| anyhow::anyhow!("moderator update failed: {e}"))?;
    print_action(&action);
    println!(
        "{} {} moderator privilege",
        if grant { "granted" } else { "revoked" },
        target.username
    );
    Ok(())
}

async fn admin_set_restricted(args: AdminUserArgs, restricted: bool) -> anyhow::Result<()> {
    let (_storage, social, moderator) = admin_context(&args.admin).await?;
    let target = admin_target(&_storage, &args.username).await?;
    let action = social
        .set_restricted(moderator.id, target.id, restricted, &args.reason)
        .await
        .map_err(|e| anyhow::anyhow!("restriction update failed: {e}"))?;
    print_action(&action);
    println!(
        "{} account {}",
        if restricted {
            "restricted"
        } else {
            "unrestricted"
        },
        target.username
    );
    Ok(())
}

async fn admin_silence(args: AdminSilenceArgs) -> anyhow::Result<()> {
    let (_storage, social, moderator) = admin_context(&args.admin).await?;
    let target = admin_target(&_storage, &args.username).await?;
    let action = social
        .silence_user(moderator.id, target.id, args.duration_secs, &args.reason)
        .await
        .map_err(|e| anyhow::anyhow!("silence failed: {e}"))?;
    print_action(&action);
    println!(
        "silenced {} for {} seconds",
        target.username, args.duration_secs
    );
    Ok(())
}

async fn admin_unsilence(args: AdminUserArgs) -> anyhow::Result<()> {
    let (_storage, social, moderator) = admin_context(&args.admin).await?;
    let target = admin_target(&_storage, &args.username).await?;
    let action = social
        .unsilence_user(moderator.id, target.id, &args.reason)
        .await
        .map_err(|e| anyhow::anyhow!("unsilence failed: {e}"))?;
    print_action(&action);
    println!("unsilenced {}", target.username);
    Ok(())
}

async fn admin_kick(args: AdminKickArgs) -> anyhow::Result<()> {
    let (_storage, social, moderator) = admin_context(&args.admin).await?;
    let target = admin_target(&_storage, &args.username).await?;
    let channel = social
        .find_channel_by_name(&args.channel)
        .await?
        .ok_or_else(|| anyhow::anyhow!("channel '{}' not found", args.channel))?;
    let action = social
        .kick_from_channel(moderator.id, target.id, channel.id, &args.reason)
        .await
        .map_err(|e| anyhow::anyhow!("kick failed: {e}"))?;
    print_action(&action);
    println!("kicked {} from {}", target.username, channel.name);
    Ok(())
}

async fn admin_revoke_sessions(args: AdminUserArgs) -> anyhow::Result<()> {
    let (_storage, social, moderator) = admin_context(&args.admin).await?;
    let target = admin_target(&_storage, &args.username).await?;
    let count = social
        .revoke_sessions(moderator.id, target.id, &args.reason)
        .await
        .map_err(|e| anyhow::anyhow!("session revocation failed: {e}"))?;
    println!("revoked {count} session(s) of {}", target.username);
    Ok(())
}

async fn admin_list_reports(args: AdminReportsArgs) -> anyhow::Result<()> {
    let (_storage, social, moderator) = admin_context(&args.admin).await?;
    let status = match args.status.as_deref() {
        None => None,
        Some(raw) => Some(nagoya_social::ReportStatus::parse(raw).ok_or_else(|| {
            anyhow::anyhow!("invalid status '{raw}' (expected open|resolved|dismissed)")
        })?),
    };
    let reports = social
        .list_reports(moderator.id, status, 50)
        .await
        .map_err(|e| anyhow::anyhow!("report listing failed: {e}"))?;
    for report in reports {
        println!(
            "report #{}: reporter {} -> target {} [{}]: {}",
            report.id.0,
            report.reporter_id,
            report.target_id,
            report.status.as_str(),
            report.reason
        );
    }
    Ok(())
}

async fn admin_resolve_report(args: AdminResolveArgs) -> anyhow::Result<()> {
    let (_storage, social, moderator) = admin_context(&args.admin).await?;
    let status = match args.resolution.as_str() {
        "resolved" => nagoya_social::ReportStatus::Resolved,
        "dismissed" => nagoya_social::ReportStatus::Dismissed,
        other => anyhow::bail!("invalid resolution '{other}' (expected resolved|dismissed)"),
    };
    let report = social
        .resolve_report(
            moderator.id,
            nagoya_social::ReportId(args.id),
            status,
            &args.note,
        )
        .await
        .map_err(|e| anyhow::anyhow!("report resolution failed: {e}"))?;
    println!(
        "report #{} marked {} by {}",
        report.id.0,
        report.status.as_str(),
        moderator.username
    );
    Ok(())
}

async fn admin_list_actions(args: AdminActionsArgs) -> anyhow::Result<()> {
    let (storage, social, moderator) = admin_context(&args.admin).await?;
    let target = match &args.username {
        Some(name) => Some(admin_target(&storage, name).await?.id),
        None => None,
    };
    let actions = social
        .list_moderation_actions(moderator.id, target, 50)
        .await
        .map_err(|e| anyhow::anyhow!("audit listing failed: {e}"))?;
    for action in actions {
        println!(
            "action #{}: moderator {} -> target {} [{}] {}{}",
            action.id.0,
            action.moderator_id,
            action.target_id,
            action.kind.as_str(),
            action.reason,
            action
                .expires_at
                .map(|t| format!(" (expires unix {t})", t = t.unix()))
                .unwrap_or_default()
        );
    }
    Ok(())
}

/// Prompt for a secret with hidden terminal input.
///
/// Secrets must never appear in argv, environment variables of shared
/// hosts, logs or fixtures; an interactive hidden prompt is the safe
/// default for provisioning commands. Fails when no terminal is available.
fn prompt_hidden(prompt: &str) -> anyhow::Result<String> {
    rpassword::prompt_password(prompt)
        .map_err(|e| anyhow::anyhow!("cannot read secret from terminal: {e}"))
}

/// Hash an OAuth2 client secret interactively for the registry config.
fn oauth_client_secret() -> anyhow::Result<()> {
    let secret = prompt_hidden("OAuth client secret: ")?;
    if secret.is_empty() {
        anyhow::bail!("client secret must not be empty");
    }
    let confirm = prompt_hidden("Repeat client secret: ")?;
    if secret != confirm {
        anyhow::bail!("client secrets do not match");
    }
    let phc = nagoya_auth::PasswordHasher
        .hash(&secret)
        .map_err(|e| anyhow::anyhow!("hashing failed: {e}"))?;
    println!("{phc}");
    Ok(())
}

async fn create_user(args: CreateUserArgs) -> anyhow::Result<()> {
    // Credential provisioning: prefer the interactive hidden prompt;
    // fall back to --credential / NAGOYA_CREDENTIAL for scripted
    // provisioning; refuse to guess in non-interactive contexts.
    let credential = match args.credential {
        Some(c) => c,
        None => {
            eprintln!("no credential given; prompting on the terminal (input is hidden)");
            let first = prompt_hidden("Credential: ")?;
            let second = prompt_hidden("Repeat credential: ")?;
            if first != second {
                anyhow::bail!("credentials do not match");
            }
            first
        }
    };
    if credential.is_empty() {
        anyhow::bail!("credential must not be empty");
    }
    let kind = CredentialKind::from(args.kind);

    let storage = connect_storage(args.database_url.as_deref()).await?;
    let accounts = AccountService::new(storage.user_repository(), AuthRateLimit::default());
    match accounts.register(&args.username, &credential, kind).await {
        Ok(user) => {
            if args.moderator || args.admin {
                // Bootstrap path for the first moderator/administrator
                // (operator-trust provisioning on the server host;
                // documented in docs/development.md).
                let mut privileges = user.privileges;
                if args.moderator {
                    privileges.0 |= nagoya_domain::ClientPrivileges::MODERATOR;
                }
                if args.admin {
                    privileges.0 |= nagoya_domain::ClientPrivileges::OWNER;
                }
                storage
                    .social_repository()
                    .set_user_privileges(user.id, privileges)
                    .await
                    .map_err(|e| anyhow::anyhow!("privilege grant failed: {e}"))?;
            }
            println!(
                "created user {} (id {}) with credential kind {}{}{}",
                user.username,
                user.id,
                user.credential_kind.as_str(),
                if args.moderator { " (moderator)" } else { "" },
                if args.admin { " (administrator)" } else { "" }
            );
            Ok(())
        }
        Err(err) => {
            error!(%err, "account creation failed");
            Err(anyhow::anyhow!("account creation failed: {err}"))
        }
    }
}

/// Build the operator-configured local content provider
/// (`NAGOYA_BEATMAP_PROVIDER=local` + `NAGOYA_BEATMAPS_DIR`).
///
/// The directory holds the operator's own authorized beatmap content
/// (see `nagoya_beatmaps::LocalDirectoryProvider` for the layout); the
/// Nagoya project ships no beatmap content. One provider instance
/// serves all three ports (metadata, files, sets) from a single
/// consistent scan.
fn build_local_provider() -> anyhow::Result<Arc<nagoya_beatmaps::LocalDirectoryProvider>> {
    let dir = std::env::var("NAGOYA_BEATMAPS_DIR").map_err(|_| {
        anyhow::anyhow!("NAGOYA_BEATMAPS_DIR is required for the local beatmap provider")
    })?;
    let provider = nagoya_beatmaps::LocalDirectoryProvider::load(std::path::Path::new(&dir))
        .map_err(|e| anyhow::anyhow!("invalid local beatmaps directory: {e}"))?;
    info!(%dir, "using the local beatmap content provider");
    Ok(Arc::new(provider))
}

/// Build the beatmap metadata provider from the environment.
///
/// `NAGOYA_BEATMAP_PROVIDER=mock` (default) uses the deterministic mock
/// provider (development; no official metadata). `official` uses the
/// osu! API v2 with the operator's own OAuth client credentials and
/// requires the `official-api` cargo feature. `local` serves the
/// operator's own content directory (v0.4.0).
fn build_beatmap_provider(storage: &Storage) -> anyhow::Result<Arc<dyn BeatmapProvider>> {
    let ttl = Duration::from_secs(env_u64("NAGOYA_BEATMAP_CACHE_TTL_SECS", 3600, 1)?);
    let cache = storage.beatmap_cache();
    match std::env::var("NAGOYA_BEATMAP_PROVIDER").as_deref() {
        Ok("local") => {
            let local = build_local_provider()?;
            Ok(local)
        }
        Ok("official") => {
            #[cfg(feature = "official-api")]
            {
                let client_id = std::env::var("NAGOYA_OSU_CLIENT_ID").map_err(|_| {
                    anyhow::anyhow!(
                        "NAGOYA_OSU_CLIENT_ID is required for the official beatmap provider"
                    )
                })?;
                let client_secret = std::env::var("NAGOYA_OSU_CLIENT_SECRET").map_err(|_| {
                    anyhow::anyhow!(
                        "NAGOYA_OSU_CLIENT_SECRET is required for the official beatmap provider"
                    )
                })?;
                let official = nagoya_beatmaps::OfficialApiProvider::new(client_id, client_secret);
                // Client-side rate limit (2 req/s sustained) + bounded
                // retry, then the persistent cache.
                let limited = RateLimitedProvider::new(official, 10, 2.0, Duration::from_secs(5));
                let retrying = RetryingProvider::new(limited, 3, Duration::from_millis(500));
                info!("using the official osu! API beatmap provider");
                Ok(Arc::new(CachingProvider::new(retrying, cache, ttl)))
            }
            #[cfg(not(feature = "official-api"))]
            {
                let _ = (client_id_placeholder(), ttl, cache);
                anyhow::bail!(
                    "NAGOYA_BEATMAP_PROVIDER=official requires the `official-api` cargo feature"
                )
            }
        }
        Ok("mock") | Err(_) => {
            warn!(
                "using the mock beatmap provider (development): no official beatmap metadata;                  score submission will reject unknown beatmaps"
            );
            let mock = MockProvider::new(Vec::new());
            Ok(Arc::new(CachingProvider::new(mock, cache, ttl)))
        }
        Ok(other) => anyhow::bail!(
            "unknown NAGOYA_BEATMAP_PROVIDER '{other}' (expected mock|local|official)"
        ),
    }
}

#[cfg(not(feature = "official-api"))]
fn client_id_placeholder() {}

/// Build the beatmap file provider from the environment.
///
/// `NAGOYA_BEATMAP_FILE_BASE_URL` points at a permitted source serving
/// `{base}/osu/{beatmap_id}`; without it no file source exists and pp
/// calculation is unavailable (scores are recorded as unranked with
/// `performance_unavailable`).
fn build_file_provider() -> Arc<dyn BeatmapFileProvider> {
    if std::env::var("NAGOYA_BEATMAP_PROVIDER").as_deref() == Ok("local") {
        match build_local_provider() {
            Ok(local) => return local,
            Err(err) => {
                warn!(%err, "local beatmap provider unavailable for files");
                return Arc::new(MockFileProvider::new(Vec::new()));
            }
        }
    }
    match std::env::var("NAGOYA_BEATMAP_FILE_BASE_URL") {
        Ok(base) => {
            #[cfg(feature = "official-api")]
            {
                info!(%base, "using the configured beatmap file source");
                Arc::new(nagoya_beatmaps::OfficialApiFileProvider::with_base_url(
                    &base,
                ))
            }
            #[cfg(not(feature = "official-api"))]
            {
                warn!(
                    %base,
                    "NAGOYA_BEATMAP_FILE_BASE_URL requires the `official-api` cargo feature;                      pp calculation is unavailable"
                );
                let _ = base;
                Arc::new(MockFileProvider::new(Vec::new()))
            }
        }
        Err(_) => {
            warn!("no beatmap file source configured; pp calculation is unavailable");
            Arc::new(MockFileProvider::new(Vec::new()))
        }
    }
}

/// The beatmap provider set: the metadata, file and (optional) sets
/// ports the rest of the server consumes.
struct BeatmapProviders {
    metadata: Arc<dyn BeatmapProvider>,
    files: Arc<dyn BeatmapFileProvider>,
    sets: Option<Arc<dyn nagoya_beatmaps::BeatmapSetProvider>>,
}

/// Build the beatmap providers from the environment (v0.5.0).
///
/// `NAGOYA_BEATMAP_PROVIDERS` (comma-separated, priority order — first
/// is highest) builds a [`nagoya_beatmaps::ProviderChain`] of
/// interchangeable providers; each name maps to a member:
///
/// - `local` — the operator's own authorized content directory
///   (`NAGOYA_BEATMAPS_DIR`; metadata + files + sets).
/// - `official` — the official osu! API with the operator's own OAuth
///   client credentials (metadata + files; requires the `official-api`
///   feature and `NAGOYA_OSU_CLIENT_ID`/`NAGOYA_OSU_CLIENT_SECRET`).
/// - `mock` — the deterministic development mock (metadata + files).
///
/// Chain tuning: `NAGOYA_BEATMAP_PROVIDER_TIMEOUT_SECS` (per-attempt
/// timeout, default 10) and `NAGOYA_BEATMAP_MAX_ARCHIVE_BYTES`
/// (download bound, default 64 MiB). Unset =
/// the legacy single-provider `NAGOYA_BEATMAP_PROVIDER` mode.
fn build_providers(storage: &Storage) -> anyhow::Result<BeatmapProviders> {
    match std::env::var("NAGOYA_BEATMAP_PROVIDERS") {
        Ok(list) => build_provider_chain(storage, &list),
        Err(_) => {
            let metadata = build_beatmap_provider(storage)?;
            let files = build_file_provider();
            let sets: Option<Arc<dyn nagoya_beatmaps::BeatmapSetProvider>> =
                if std::env::var("NAGOYA_BEATMAP_PROVIDER").as_deref() == Ok("local") {
                    match build_local_provider() {
                        Ok(local) => Some(local),
                        Err(err) => {
                            warn!(%err, "local beatmap provider unavailable for discovery");
                            None
                        }
                    }
                } else {
                    None
                };
            Ok(BeatmapProviders {
                metadata,
                files,
                sets,
            })
        }
    }
}

/// Build a priority-ordered provider chain from a
/// `NAGOYA_BEATMAP_PROVIDERS` list (v0.5.0).
fn build_provider_chain(storage: &Storage, list: &str) -> anyhow::Result<BeatmapProviders> {
    let timeout = Duration::from_secs(env_u64(
        "NAGOYA_BEATMAP_PROVIDER_TIMEOUT_SECS",
        nagoya_beatmaps::DEFAULT_ATTEMPT_TIMEOUT.as_secs(),
        1,
    )?);
    let max_archive_bytes = env_u64(
        "NAGOYA_BEATMAP_MAX_ARCHIVE_BYTES",
        nagoya_beatmaps::DEFAULT_MAX_ARCHIVE_BYTES as u64,
        1024,
    )? as usize;
    let mut members = Vec::new();
    for name in list.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        members.push(build_chain_member(storage, name)?);
    }
    if members.is_empty() {
        anyhow::bail!("NAGOYA_BEATMAP_PROVIDERS names no provider");
    }
    let chain = Arc::new(
        nagoya_beatmaps::ProviderChain::new(members, timeout)
            .with_max_archive_bytes(max_archive_bytes),
    );
    for (name, caps) in chain.capabilities() {
        info!(
            %name,
            metadata = caps.metadata,
            files = caps.files,
            sets = caps.sets,
            "beatmap provider chain member"
        );
    }
    let aggregate = chain.aggregate_capabilities();
    let metadata: Arc<dyn BeatmapProvider> = chain.clone();
    let files: Arc<dyn BeatmapFileProvider> = chain.clone();
    let sets: Option<Arc<dyn nagoya_beatmaps::BeatmapSetProvider>> = aggregate
        .sets
        .then(|| chain.clone() as Arc<dyn nagoya_beatmaps::BeatmapSetProvider>);
    Ok(BeatmapProviders {
        metadata,
        files,
        sets,
    })
}

/// Build one chain member by name (v0.5.0). No third-party mirror is
/// hardcoded: members are exactly the operator-listed names.
fn build_chain_member(
    storage: &Storage,
    name: &str,
) -> anyhow::Result<nagoya_beatmaps::ChainMember> {
    match name {
        "local" => {
            let local = build_local_provider()?;
            Ok(nagoya_beatmaps::ChainMember::new("local")
                .with_metadata(local.clone())
                .with_files(local.clone())
                .with_sets(local))
        }
        "official" => {
            #[cfg(feature = "official-api")]
            {
                let client_id = std::env::var("NAGOYA_OSU_CLIENT_ID").map_err(|_| {
                    anyhow::anyhow!(
                        "NAGOYA_OSU_CLIENT_ID is required for the official beatmap provider"
                    )
                })?;
                let client_secret = std::env::var("NAGOYA_OSU_CLIENT_SECRET").map_err(|_| {
                    anyhow::anyhow!(
                        "NAGOYA_OSU_CLIENT_SECRET is required for the official beatmap provider"
                    )
                })?;
                let ttl = Duration::from_secs(env_u64("NAGOYA_BEATMAP_CACHE_TTL_SECS", 3600, 1)?);
                let official = nagoya_beatmaps::OfficialApiProvider::new(client_id, client_secret);
                let limited = nagoya_beatmaps::RateLimitedProvider::new(
                    official,
                    10,
                    2.0,
                    Duration::from_secs(5),
                );
                let retrying =
                    nagoya_beatmaps::RetryingProvider::new(limited, 3, Duration::from_millis(500));
                let cached =
                    nagoya_beatmaps::CachingProvider::new(retrying, storage.beatmap_cache(), ttl);
                let files = nagoya_beatmaps::OfficialApiFileProvider::new();
                Ok(nagoya_beatmaps::ChainMember::new("official")
                    .with_metadata(Arc::new(cached))
                    .with_files(Arc::new(files)))
            }
            #[cfg(not(feature = "official-api"))]
            {
                let _ = storage;
                anyhow::bail!(
                    "the 'official' beatmap provider requires the `official-api` cargo feature"
                )
            }
        }
        "mock" => Ok(nagoya_beatmaps::ChainMember::new("mock")
            .with_metadata(Arc::new(MockProvider::new(Vec::new())))
            .with_files(Arc::new(MockFileProvider::new(Vec::new())))),
        other => anyhow::bail!("unknown beatmap provider '{other}' (expected local|official|mock)"),
    }
}

async fn run(args: RunArgs) -> anyhow::Result<()> {
    let database_url = std::env::var("NAGOYA_DATABASE_URL").ok();
    let storage = connect_storage(database_url.as_deref()).await?;

    let session_ttl = Duration::from_secs(env_u64("NAGOYA_SESSION_TTL_SECS", 86_400, 60)?);

    let bancho_config = BanchoGatewayConfig {
        session_ttl,
        welcome_message: std::env::var("NAGOYA_WELCOME_MESSAGE")
            .unwrap_or_else(|_| "Welcome to Nagoya.".to_owned()),
        ..BanchoGatewayConfig::default()
    };
    // Both gateways share the same core services (accounts, sessions,
    // presence) — the crossplay foundation (project requirements §8, §13).
    let accounts = Arc::new(AccountService::new(
        storage.user_repository(),
        AuthRateLimit::default(),
    ));
    let sessions = Arc::new(SessionService::new(
        storage.session_repository(),
        session_ttl,
    ));
    let presence = Arc::new(PresenceService::new());

    // The shared social service (v0.3.0): one instance consumed by both
    // gateways — no duplicated business logic (project requirements §8).
    let social_config = SocialConfig {
        pm_friends_only: std::env::var("NAGOYA_CHAT_PM_FRIENDS_ONLY")
            .map(|v| v != "false" && v != "0")
            .unwrap_or(true),
        message_max_len: env_u64(
            "NAGOYA_CHAT_MESSAGE_MAX_LEN",
            nagoya_social::DEFAULT_MESSAGE_MAX_LEN as u64,
            1,
        )? as usize,
        history_limit: env_u64(
            "NAGOYA_CHAT_HISTORY_LIMIT",
            nagoya_social::DEFAULT_HISTORY_LIMIT,
            1,
        )?,
        ..SocialConfig::default()
    };
    // Per-user notification/privacy preferences (v0.11.0).
    let preferences = Arc::new(nagoya_core::PreferenceService::new(
        storage.preference_repository(),
    ));
    let social = Arc::new(
        SocialService::new(
            storage.social_repository(),
            storage.user_repository(),
            Arc::new(MessageRouter::new()),
            social_config,
        )
        .with_preferences(preferences.clone()),
    );

    // The shared multiplayer service (v0.6.0): one instance consumed by
    // the gateways — authoritative room state is ephemeral (in this
    // service), durable match results and room chat go through the
    // storage port (ADR-0016).
    let multiplayer_config = nagoya_multiplayer::MultiplayerConfig {
        max_rooms: env_u64("NAGOYA_MULTIPLAYER_MAX_ROOMS", 256, 1)? as usize,
        countdown_seconds: env_u64("NAGOYA_MULTIPLAYER_COUNTDOWN_SECS", 5, 1)? as i64,
        ..nagoya_multiplayer::MultiplayerConfig::default()
    };
    let multiplayer = Arc::new(
        nagoya_multiplayer::MultiplayerService::new(
            storage.multiplayer_repository(),
            storage.user_repository(),
            Arc::new(nagoya_multiplayer::MultiplayerRouter::new()),
            multiplayer_config,
        )
        .with_invite_policy(Arc::new(SocialInvitePolicy {
            social: social.clone(),
            preferences: preferences.clone(),
        })),
    );
    // Default public channels (idempotent; operators can create more
    // with `nagoya create-channel`).
    for (name, topic) in [
        ("#osu", "The default channel."),
        ("#japanese", "Japanese discussion channel."),
    ] {
        match social.find_channel_by_name(name).await {
            Ok(Some(_)) => {}
            Ok(None) => {
                if let Err(err) = social
                    .create_channel(name, topic, ChannelKind::Public, false, true)
                    .await
                {
                    warn!(%err, %name, "default channel creation failed");
                }
            }
            Err(err) => warn!(%err, %name, "default channel lookup failed"),
        }
    }

    // Score lifecycle services shared by the gateways.
    // Beatmap providers (v0.5.0): `NAGOYA_BEATMAP_PROVIDERS` configures
    // a priority-ordered chain of interchangeable providers; unset
    // preserves the single-provider `NAGOYA_BEATMAP_PROVIDER` behavior.
    let providers = build_providers(&storage)?;
    let beatmap_provider = providers.metadata;
    let file_provider = providers.files;
    let score_service = Arc::new(nagoya_core::ScoreService::new(
        storage.score_repository(),
        beatmap_provider.clone(),
        file_provider,
        PerformanceCalculator::new(),
    ));
    // Ranking service shared by the stable and lazer leaderboard
    // endpoints (v0.4.0 lazer; v0.4.2 stable).
    let ranking_service = Arc::new(nagoya_core::RankingService::new(storage.score_repository()));
    let rank_history_service = Arc::new(nagoya_core::RankHistoryService::new(
        ranking_service.clone(),
        storage.rank_history_repository(),
        storage.user_repository(),
        nagoya_core::RankHistoryConfig {
            retention_secs: (env_u64("NAGOYA_RANK_HISTORY_RETENTION_DAYS", 365, 1)? as i64)
                .saturating_mul(86_400),
        },
    ));

    // Beatmapset provider for the discovery endpoints (v0.4.0) and the
    // stable filename-info contract (v0.4.2): only providers declaring
    // the sets port serve sets; other modes leave discovery disabled
    // (the endpoints answer 404 / honest empty filenames).
    let beatmap_sets = providers.sets;

    // Replay service (v0.4.1/v0.4.3): local filesystem blob store when
    // NAGOYA_REPLAY_DIR is set; unset = replay storage disabled (404,
    // has_replay stays false). Shared by the lazer download endpoint and
    // stable score submission replay association.
    let replay_service: Option<Arc<nagoya_core::ReplayService>> =
        match std::env::var("NAGOYA_REPLAY_DIR") {
            Ok(dir) => {
                let blobs = nagoya_storage::FileReplayBlobStore::open(std::path::Path::new(&dir))
                    .map_err(|e| anyhow::anyhow!("invalid NAGOYA_REPLAY_DIR: {e}"))?;
                info!(%dir, "using the local filesystem replay store");
                Some(Arc::new(nagoya_core::ReplayService::new(
                    storage.score_repository(),
                    Arc::new(blobs),
                )))
            }
            Err(_) => None,
        };

    // Favourites service (v0.5.0): per-user beatmapset marks, enabled
    // when a beatmapset provider exists (set existence is validated
    // against it). Shared by the lazer favourite endpoints and the
    // `s=favourites` search filter.
    let favourite_service: Option<Arc<nagoya_core::FavouriteService>> = match &beatmap_sets {
        Some(sets) => {
            info!("beatmapset favourites enabled");
            Some(Arc::new(nagoya_core::FavouriteService::new(
                storage.favourite_repository(),
                storage.user_repository(),
                sets.clone(),
            )))
        }
        None => {
            info!("no beatmapset provider: favourites disabled");
            None
        }
    };

    // News service (v0.8.0): operator-published announcements served by
    // GET /api/v2/news and the web platform. Both storage adapters
    // implement the port, so the service is always attached.
    let news_service = Arc::new(nagoya_core::NewsService::new(
        storage.news_repository(),
        storage.user_repository(),
    ));

    // Media service (v0.10.0): typed media metadata + filesystem blob
    // storage when NAGOYA_MEDIA_DIR is configured; unset disables media
    // upload/retrieval honestly (404/503) and keeps default fallbacks.
    let media_service: Option<Arc<nagoya_core::MediaService>> = match std::env::var(
        "NAGOYA_MEDIA_DIR",
    ) {
        Ok(dir) => {
            let blobs = nagoya_storage::FileMediaBlobStore::open(std::path::Path::new(&dir))
                .map_err(|e| anyhow::anyhow!("invalid NAGOYA_MEDIA_DIR: {e}"))?;
            let config = nagoya_core::MediaConfig {
                max_upload_bytes: env_u64("NAGOYA_MEDIA_MAX_UPLOAD_BYTES", 8 * 1024 * 1024, 1024)?
                    as usize,
                max_source_pixels: env_u64("NAGOYA_MEDIA_MAX_SOURCE_PIXELS", 24_000_000, 10_000)?,
                orphan_grace_secs: env_u64("NAGOYA_MEDIA_ORPHAN_GRACE_SECS", 3600, 0)? as i64,
                // v0.11.0 abuse prevention: storage budgets, upload
                // frequency and concurrent processing bounds.
                per_user_bytes: env_u64("NAGOYA_MEDIA_PER_USER_BYTES", 64 * 1024 * 1024, 1024)?,
                global_bytes: env_u64(
                    "NAGOYA_MEDIA_GLOBAL_BYTES",
                    8 * 1024 * 1024 * 1024,
                    1024 * 1024,
                )?,
                uploads_per_minute: env_u64("NAGOYA_MEDIA_UPLOADS_PER_MINUTE", 12, 1)? as u32,
                max_concurrent_processing: env_u64("NAGOYA_MEDIA_MAX_CONCURRENT_PROCESSING", 2, 1)?
                    as usize,
                ..nagoya_core::MediaConfig::default()
            };
            info!(%dir, max_upload_bytes = config.max_upload_bytes, "using the local filesystem media store");
            Some(Arc::new(nagoya_core::MediaService::new(
                storage.media_repository(),
                storage.user_repository(),
                storage.news_repository(),
                Arc::new(blobs),
                config,
            )))
        }
        Err(_) => {
            info!(
                "NAGOYA_MEDIA_DIR unset: media uploads disabled (defaults/fallbacks remain active)"
            );
            None
        }
    };

    if let Some(media) = &media_service {
        if let Ok(dir) = std::env::var("NAGOYA_BEATMAPS_DIR") {
            import_local_beatmap_covers(media, std::path::Path::new(&dir)).await;
        }
    }

    // Isolated legacy cipher provider (v0.4.3, ADR-0005): stable score
    // submission is enabled only when the Bouncy Castle helper binary is
    // configured and present; otherwise the endpoint answers honest 404.
    let legacy_crypto: Option<Arc<nagoya_legacy_crypto::Rijndael256Provider>> = match std::env::var(
        "NAGOYA_RIJNDAEL_PROVIDER",
    ) {
        Ok(path) => {
            let program = std::path::PathBuf::from(&path);
            if program.is_file() {
                info!(%path, "legacy Rijndael-256 provider configured (stable score submission enabled)");
                Some(Arc::new(nagoya_legacy_crypto::Rijndael256Provider::new(
                    nagoya_legacy_crypto::ProviderConfig::new(program),
                )))
            } else {
                warn!(%path, "NAGOYA_RIJNDAEL_PROVIDER is not a file; stable score submission disabled");
                None
            }
        }
        Err(_) => {
            info!("NAGOYA_RIJNDAEL_PROVIDER unset: stable score submission disabled");
            None
        }
    };

    // The Bancho gateway gets the same shared services as Lazer plus the
    // beatmap/ranking services needed by the actual-client stable web
    // endpoints (osu-getbeatmapinfo, osu-osz2-getscores, and since v0.4.3
    // score submission).
    // v0.9.0: trusted reverse-proxy ranges for client IP extraction.
    let trusted_proxies = match std::env::var("NAGOYA_TRUSTED_PROXIES") {
        Ok(list) => nagoya_auth::TrustedProxies::parse(&list)
            .map_err(|e| anyhow::anyhow!("invalid NAGOYA_TRUSTED_PROXIES: {e}"))?,
        Err(_) => {
            info!("NAGOYA_TRUSTED_PROXIES unset: forwarding headers ignored (direct peer IP authoritative)");
            nagoya_auth::TrustedProxies::default()
        }
    };
    // v0.9.0: cookie Secure attribute (disable for local HTTP dev).
    let cookie_secure = match std::env::var("NAGOYA_COOKIE_SECURE") {
        Ok(value) => value != "false" && value != "0",
        Err(_) => true,
    };

    let mut bancho_state = BanchoGatewayState::new(
        accounts.clone(),
        sessions.clone(),
        presence.clone(),
        bancho_config,
    )
    .with_social(social.clone())
    .with_multiplayer(multiplayer.clone())
    .with_beatmaps(beatmap_provider.clone())
    .with_ranking(ranking_service.clone())
    .with_scores(score_service.clone())
    .with_trusted_proxies(trusted_proxies.clone());
    if let Some(replays) = &replay_service {
        bancho_state = bancho_state.with_replays(replays.clone());
    }
    if let Some(crypto) = &legacy_crypto {
        bancho_state = bancho_state.with_legacy_crypto(crypto.clone());
    }
    if let Some(sets) = &beatmap_sets {
        bancho_state = bancho_state.with_beatmap_sets(sets.clone());
    }
    match std::env::var("NAGOYA_AVATARS_DIR") {
        Ok(dir) => {
            info!(%dir, "serving operator-provided avatars from local directory");
            bancho_state = bancho_state.with_avatars_dir(std::path::PathBuf::from(dir));
        }
        Err(_) => {
            info!("NAGOYA_AVATARS_DIR unset: avatar requests answer honest 404");
        }
    }
    let bancho_state = Arc::new(bancho_state);

    // SignalR hubs (v0.4.0): the metadata hub presence contracts.
    // The shutdown watch is flipped when the server stops so live
    // hub connections deliver their shutdown event and close.
    let metadata_registry = Arc::new(
        nagoya_lazer_gateway::signalr::MetadataRegistry::new().with_presence(presence.clone()),
    );
    let signalr_state = nagoya_lazer_gateway::SignalrState::new(metadata_registry.clone());
    let signalr_shutdown = signalr_state.shutdown.clone();

    // Bridge shared presence transitions into the Lazer metadata hub
    // (v0.4.3): stable sessions are represented to Lazer presence
    // watchers/friends, while Lazer sessions continue to be driven by
    // metadata hub UpdateStatus/UpdateActivity calls. Bounded task,
    // stopped by the same shutdown signal as the live hub connections.
    let presence_bridge = presence.clone();
    let metadata_presence = metadata_registry;
    let mut presence_events = presence.subscribe();
    let mut bridge_shutdown = signalr_shutdown.subscribe();
    tokio::spawn(async move {
        loop {
            tokio::select! {
                changed = bridge_shutdown.changed() => {
                    if changed.is_err() || *bridge_shutdown.borrow() {
                        break;
                    }
                }
                received = presence_events.recv() => match received {
                    Ok(event) => {
                        metadata_presence.on_presence_event(&event, &presence_bridge);
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                        // Resynchronize watchers from the authoritative
                        // online snapshot after a lagged receiver.
                        for snapshot in presence_bridge.online_users() {
                            metadata_presence.on_presence_event(
                                &nagoya_core::PresenceEvent::PresenceUpdated(snapshot.user_id),
                                &presence_bridge,
                            );
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
        }
    });

    // Periodic maintenance (v0.4.1): purge expired sessions and score
    // tokens. A single bounded task; correctness never depends on it
    // (expiry is enforced at read time) — it bounds storage growth.
    // Aborted when the server stops.
    let maintenance_interval =
        Duration::from_secs(env_u64("NAGOYA_MAINTENANCE_INTERVAL_SECS", 300, 1)?);
    let maintenance_sessions = sessions.clone();
    let maintenance_tokens = storage.score_token_repository();
    let maintenance_multiplayer = multiplayer.clone();
    let maintenance_media = media_service.clone();
    let maintenance = tokio::spawn(async move {
        let mut interval = tokio::time::interval(maintenance_interval);
        loop {
            interval.tick().await;
            if let Some(media) = &maintenance_media {
                match media.cleanup_orphans(nagoya_domain::Timestamp::now()).await {
                    Ok(n) if n > 0 => info!(deleted = n, "cleaned up orphaned media"),
                    Ok(_) => {}
                    Err(err) => warn!(%err, "media orphan cleanup failed"),
                }
            }
            match maintenance_sessions.purge_expired().await {
                Ok(n) if n > 0 => info!(purged = n, "purged expired sessions"),
                Ok(_) => {}
                Err(err) => warn!(%err, "session purge failed"),
            }
            match maintenance_tokens
                .expire_tokens(nagoya_domain::Timestamp::now())
                .await
            {
                Ok(n) if n > 0 => info!(expired = n, "expired score tokens"),
                Ok(_) => {}
                Err(err) => warn!(%err, "token expiry failed"),
            }
            // Multiplayer (v0.6.0): begin plays whose countdown
            // elapsed, then run room cleanup (grace expiry, max age,
            // pending result retries).
            let now = nagoya_domain::Timestamp::now();
            match maintenance_multiplayer.tick_countdowns(now).await {
                Ok(n) if n > 0 => info!(begun = n, "multiplayer matches began"),
                Ok(_) => {}
                Err(err) => warn!(%err, "multiplayer countdown tick failed"),
            }
            match maintenance_multiplayer.cleanup(now).await {
                Ok(report)
                    if report.closed_rooms > 0
                        || report.removed_disconnected > 0
                        || report.flushed_results > 0 =>
                {
                    info!(
                        closed = report.closed_rooms,
                        removed = report.removed_disconnected,
                        flushed = report.flushed_results,
                        "multiplayer cleanup"
                    )
                }
                Ok(_) => {}
                Err(err) => warn!(%err, "multiplayer cleanup failed"),
            }
        }
    });

    // Multiplayer countdown sweeper (v0.7.0): the general maintenance
    // interval (default 300 s) is far too coarse to drive match
    // countdowns, so a dedicated fast tick begins plays whose
    // countdown elapsed. Hub-spawned per-countdown timers are the
    // primary driver; this task is the fallback sweeper (e.g. after a
    // timer task was lost). Bounded, aborted at shutdown.
    let multiplayer_tick_interval =
        Duration::from_secs(env_u64("NAGOYA_MULTIPLAYER_TICK_SECS", 1, 1)?);
    let tick_multiplayer = multiplayer.clone();
    let multiplayer_tick = tokio::spawn(async move {
        let mut interval = tokio::time::interval(multiplayer_tick_interval);
        loop {
            interval.tick().await;
            let now = nagoya_domain::Timestamp::now();
            match tick_multiplayer.tick_countdowns(now).await {
                Ok(n) if n > 0 => info!(begun = n, "multiplayer matches began (tick)"),
                Ok(_) => {}
                Err(err) => warn!(%err, "multiplayer countdown tick failed"),
            }
        }
    });

    // Ranking history snapshots (v0.10.0): configurable cadence; the
    // first tick records the current ranking immediately (collection
    // begins at deployment; earlier periods are never fabricated).
    let rank_history_interval =
        Duration::from_secs(env_u64("NAGOYA_RANK_HISTORY_INTERVAL_SECS", 3600, 60)?);
    let snapshot_history = rank_history_service.clone();
    let rank_history_task = tokio::spawn(async move {
        let mut interval = tokio::time::interval(rank_history_interval);
        loop {
            interval.tick().await;
            match snapshot_history
                .snapshot(nagoya_domain::Timestamp::now())
                .await
            {
                Ok(n) if n > 0 => info!(points = n, "recorded ranking history snapshot"),
                Ok(_) => {}
                Err(err) => warn!(%err, "ranking history snapshot failed"),
            }
        }
    });

    // Graceful shutdown signal (v0.8.0), created before the gateway
    // state so browser realtime connections (v0.11.0) can observe it.
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);

    let lazer_state = {
        let state = LazerGatewayState::new(accounts, sessions, presence, session_ttl);
        let state = match std::env::var("NAGOYA_OAUTH_CLIENTS_FILE") {
            Ok(path) => {
                let registry = ClientRegistry::load_file(std::path::Path::new(&path))
                    .map_err(|e| anyhow::anyhow!("invalid OAuth client registry: {e}"))?;
                info!(%path, "OAuth client registry loaded (enforcing mode)");
                state.with_client_registry(registry)
            }
            Err(_) => {
                warn!(
                    "NAGOYA_OAUTH_CLIENTS_FILE unset: OAuth client validation is NOT enforced \
                     (open development mode; not suitable for production)"
                );
                state
            }
        };
        let state = state
            .with_score_services(ScoreServices {
                scores: score_service.clone(),
                beatmaps: beatmap_provider.clone(),
                tokens: storage.score_token_repository(),
                token_ttl: Duration::from_secs(env_u64("NAGOYA_SCORE_TOKEN_TTL_SECS", 3600, 60)?),
            })
            .with_beatmaps(beatmap_provider)
            .with_social(social)
            .with_multiplayer(multiplayer)
            .with_preferences(preferences);
        let state = state.with_signalr(Arc::new(signalr_state));
        let state = state.with_ranking(ranking_service);
        let state = state.with_rank_history(rank_history_service.clone());
        let state = state.with_news(news_service);
        let state = match &media_service {
            Some(media) => state.with_media(media.clone()),
            None => state,
        };
        let state = match &replay_service {
            Some(replays) => state.with_replays(replays.clone()),
            None => state,
        };
        let state = match &favourite_service {
            Some(favourites) => state.with_favourites(favourites.clone()),
            None => state,
        };
        let state = match beatmap_sets {
            Some(sets) => state.with_beatmap_sets(sets),
            None => state,
        };
        // Public URL of the notifications WebSocket advertised to lazer
        // clients as `notification_endpoint` (their realtime chat
        // socket). Unset = field omitted from the bundle.
        let state = match std::env::var("NAGOYA_NOTIFICATIONS_WS_URL") {
            Ok(url) => state.with_notifications_ws_url(url),
            Err(_) => state,
        };
        // v0.8.0: status endpoint storage label + registration toggle.
        let state = state.with_storage_kind(match &storage {
            Storage::Memory(_) => "memory",
            Storage::Postgres(_) => "postgresql",
        });
        let state = match std::env::var("NAGOYA_REGISTRATION_ENABLED") {
            Ok(value) => state.with_registration_enabled(value != "false" && value != "0"),
            Err(_) => state,
        };
        // v0.9.0: trusted proxies + cookie Secure attribute.
        let state = state
            .with_trusted_proxies(trusted_proxies.clone())
            .with_cookie_secure(cookie_secure);
        // v0.11.0: browser realtime socket — Origin allowlist
        // (NAGOYA_WEB_ORIGINS, comma-separated; unset = same-host
        // origins only) + the graceful-shutdown signal.
        let state = match std::env::var("NAGOYA_WEB_ORIGINS") {
            Ok(raw) => {
                let origins: Vec<String> = raw
                    .split(',')
                    .map(str::trim)
                    .filter(|entry| !entry.is_empty())
                    .map(str::to_owned)
                    .collect();
                if origins.is_empty() {
                    warn!("NAGOYA_WEB_ORIGINS set but empty: ignoring (same-host origins only)");
                    state
                } else {
                    state.with_realtime_origins(origins)
                }
            }
            Err(_) => state,
        };
        state.with_realtime_shutdown(shutdown_rx.clone())
    };

    let app = axum::Router::new()
        .merge(bancho_router(bancho_state))
        .merge(lazer_router(Arc::new(lazer_state)))
        .merge(operational_router(storage));
    let listener = tokio::net::TcpListener::bind(args.bind).await?;
    info!(%args.bind, "nagoya server listening (bancho + lazer gateways)");

    // Graceful shutdown with a bounded drain (v0.8.0): after the
    // signal, in-flight requests and hub connections get
    // NAGOYA_SHUTDOWN_GRACE_SECS (default 10) to finish; the process
    // then exits instead of hanging indefinitely on a stuck
    // connection (previously the drain was unbounded).
    let shutdown_grace = Duration::from_secs(env_u64("NAGOYA_SHUTDOWN_GRACE_SECS", 10, 1)?);
    tokio::spawn(async move {
        shutdown_signal().await;
        let _ = shutdown_tx.send(true);
    });

    let hub_shutdown = signalr_shutdown.clone();
    let mut drain_rx = shutdown_rx.clone();
    let serve = axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async move {
        let mut rx = shutdown_rx;
        while !*rx.borrow() {
            if rx.changed().await.is_err() {
                break;
            }
        }
        // Notify live SignalR hub connections so they deliver their
        // shutdown event before the process exits.
        let _ = hub_shutdown.send(true);
    });
    let serve = std::future::IntoFuture::into_future(serve);
    tokio::pin!(serve);

    let drain_timer = async move {
        while !*drain_rx.borrow() {
            if drain_rx.changed().await.is_err() {
                return;
            }
        }
        tokio::time::sleep(shutdown_grace).await;
    };

    tokio::select! {
        result = &mut serve => {
            result?;
        }
        _ = drain_timer => {
            warn!(
                grace_secs = shutdown_grace.as_secs(),
                "shutdown grace period elapsed with connections still open; exiting"
            );
        }
    }
    maintenance.abort();
    multiplayer_tick.abort();
    rank_history_task.abort();
    info!("nagoya server stopped");
    Ok(())
}

/// Publish a news post (v0.8.0). Authorization: the acting moderator
/// must hold the moderator privilege (enforced by `admin_context`, the
/// same check as the other administrative commands). The post is
/// served by `GET /api/v2/news` and the web platform.
async fn admin_publish_news(args: PublishNewsArgs) -> anyhow::Result<()> {
    let (storage, _social, moderator) = admin_context(&args.admin).await?;
    let author = match &args.author {
        Some(name) => admin_target(&storage, name).await?,
        None => moderator,
    };
    let slug = args
        .slug
        .unwrap_or_else(|| nagoya_core::slugify(&args.title));
    let news = nagoya_core::NewsService::new(storage.news_repository(), storage.user_repository());
    let post = news
        .publish(nagoya_core::NewNewsPost {
            slug,
            title: args.title,
            body: args.body,
            author_id: author.id,
            published_at: nagoya_domain::Timestamp::now(),
        })
        .await
        .map_err(|e| anyhow::anyhow!("news publishing failed: {e}"))?;
    println!(
        "published news post #{} (slug {}) by {}: {}",
        post.id, post.slug, author.username, post.title
    );
    Ok(())
}

/// List published news posts, newest first (v0.8.0). Public data; no
/// moderator privilege required.
async fn admin_list_news(args: ListNewsArgs) -> anyhow::Result<()> {
    let storage = connect_storage(args.database_url.as_deref()).await?;
    let news = nagoya_core::NewsService::new(storage.news_repository(), storage.user_repository());
    let posts = news
        .list_visible(None, 64, None)
        .await
        .map_err(|e| anyhow::anyhow!("news listing failed: {e}"))?;
    for post in posts {
        println!(
            "news #{} [{}] by user {}: {} (published unix {})",
            post.id,
            post.slug,
            post.author_id,
            post.title,
            post.published_at.unix()
        );
    }
    Ok(())
}

/// Rebuild ranking statistics from the stored scores.
///
/// Operator-trust command (runs on the server host with direct storage
/// access, like the other administrative commands); it changes no
/// scores, only the derived player_statistics rows, and each bucket is
/// replaced in one transaction.
async fn admin_recalculate_rankings(args: RecalculateRankingsArgs) -> anyhow::Result<()> {
    let ruleset = match args.ruleset.as_deref() {
        Some(raw) => Some(
            nagoya_domain::Ruleset::from_lazer_short_name(raw).ok_or_else(|| {
                anyhow::anyhow!("invalid ruleset '{raw}' (expected osu|taiko|fruits|mania)")
            })?,
        ),
        None => None,
    };
    let category = match args.category.as_deref() {
        Some(raw) => Some(nagoya_domain::RankingCategory::parse(raw).ok_or_else(|| {
            anyhow::anyhow!("invalid category '{raw}' (expected vanilla|relax|autopilot)")
        })?),
        None => None,
    };
    let partition =
        match args.partition.as_deref() {
            Some(raw) => Some(nagoya_domain::RankingPartition::parse(raw).ok_or_else(|| {
                anyhow::anyhow!("invalid partition '{raw}' (expected stable|lazer)")
            })?),
            None => None,
        };

    let storage = connect_storage(args.database_url.as_deref()).await?;
    let ranking = nagoya_core::RankingService::new(storage.score_repository());

    let rulesets: Vec<nagoya_domain::Ruleset> = match ruleset {
        Some(r) => vec![r],
        None => nagoya_domain::Ruleset::ALL.to_vec(),
    };
    let categories: Vec<nagoya_domain::RankingCategory> = match category {
        Some(c) => vec![c],
        None => nagoya_domain::RankingCategory::ALL.to_vec(),
    };
    let partitions: Vec<nagoya_domain::RankingPartition> = match partition {
        Some(p) => vec![p],
        None => nagoya_domain::RankingPartition::ALL.to_vec(),
    };

    let mut recalculated = 0u64;
    for ruleset in rulesets {
        for category in categories.iter().copied() {
            if !category.supports(ruleset) {
                continue;
            }
            for partition in partitions.iter().copied() {
                let report = ranking
                    .recalculate_bucket(ruleset, category, partition)
                    .await
                    .map_err(|e| anyhow::anyhow!("recalculation failed: {e}"))?;
                println!(
                    "recalculated {} / {} / {}: {} player row(s)",
                    report.ruleset.lazer_short_name(),
                    report.category.as_str(),
                    report.partition.as_str(),
                    report.users
                );
                recalculated += 1;
            }
        }
    }
    println!("recalculated {recalculated} bucket(s)");
    Ok(())
}

/// Operational endpoints (v0.8.0): liveness and readiness probes for
/// container orchestrators and reverse proxies. Plain-text responses
/// keep the server's dependency surface minimal; the JSON status
/// document for humans and the web platform is served by the lazer
/// gateway at `GET /api/v2/status`.
///
/// - `GET /health` — liveness: the process is up and serving HTTP.
///   Always 200 while the server runs.
/// - `GET /ready` — readiness: the storage backend answers a real
///   ping. 200 when ready, 503 when the database is unreachable (the
///   process stays alive so orchestrators can observe the transition).
fn operational_router(storage: Storage) -> axum::Router {
    async fn health() -> &'static str {
        "ok\n"
    }

    async fn ready(
        axum::extract::State(storage): axum::extract::State<Arc<Storage>>,
    ) -> axum::response::Response {
        if storage.ping().await {
            (axum::http::StatusCode::OK, "ready\n").into_response()
        } else {
            (
                axum::http::StatusCode::SERVICE_UNAVAILABLE,
                "not ready: storage unreachable\n",
            )
                .into_response()
        }
    }

    axum::Router::new()
        .route("/health", axum::routing::get(health))
        .route("/ready", axum::routing::get(ready))
        .with_state(Arc::new(storage))
}

async fn shutdown_signal() {
    let ctrl_c = async {
        tokio::signal::ctrl_c()
            .await
            .expect("failed to install Ctrl+C handler");
    };

    #[cfg(unix)]
    let terminate = async {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("failed to install SIGTERM handler")
            .recv()
            .await;
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => info!("Ctrl+C received, shutting down"),
        () = terminate => info!("SIGTERM received, shutting down"),
    }
}
