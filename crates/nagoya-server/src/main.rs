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

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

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
    router as lazer_router, ClientRegistry, LazerGatewayState, ScoreServices, ScoreTokenStore,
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

    fn social_repository(&self) -> Arc<dyn nagoya_social::SocialRepository> {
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
    }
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
            println!(
                "created user {} (id {}) with credential kind {}",
                user.username,
                user.id,
                user.credential_kind.as_str()
            );
            Ok(())
        }
        Err(err) => {
            error!(%err, "account creation failed");
            Err(anyhow::anyhow!("account creation failed: {err}"))
        }
    }
}

/// Build the beatmap metadata provider from the environment.
///
/// `NAGOYA_BEATMAP_PROVIDER=mock` (default) uses the deterministic mock
/// provider (development; no official metadata). `official` uses the
/// osu! API v2 with the operator's own OAuth client credentials and
/// requires the `official-api` cargo feature.
fn build_beatmap_provider(storage: &Storage) -> anyhow::Result<Arc<dyn BeatmapProvider>> {
    let ttl = Duration::from_secs(
        std::env::var("NAGOYA_BEATMAP_CACHE_TTL_SECS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(3600),
    );
    let cache = storage.beatmap_cache();
    match std::env::var("NAGOYA_BEATMAP_PROVIDER").as_deref() {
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
        _ => {
            warn!(
                "using the mock beatmap provider (development): no official beatmap metadata;                  score submission will reject unknown beatmaps"
            );
            let mock = MockProvider::new(Vec::new());
            Ok(Arc::new(CachingProvider::new(mock, cache, ttl)))
        }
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

async fn run(args: RunArgs) -> anyhow::Result<()> {
    let database_url = std::env::var("NAGOYA_DATABASE_URL").ok();
    let storage = connect_storage(database_url.as_deref()).await?;

    let session_ttl = Duration::from_secs(
        std::env::var("NAGOYA_SESSION_TTL_SECS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(86_400),
    );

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
        message_max_len: std::env::var("NAGOYA_CHAT_MESSAGE_MAX_LEN")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(nagoya_social::DEFAULT_MESSAGE_MAX_LEN),
        history_limit: std::env::var("NAGOYA_CHAT_HISTORY_LIMIT")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(nagoya_social::DEFAULT_HISTORY_LIMIT),
        ..SocialConfig::default()
    };
    let social = Arc::new(SocialService::new(
        storage.social_repository(),
        storage.user_repository(),
        Arc::new(MessageRouter::new()),
        social_config,
    ));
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

    let bancho_state = Arc::new(
        BanchoGatewayState::new(
            accounts.clone(),
            sessions.clone(),
            presence.clone(),
            bancho_config,
        )
        .with_social(social.clone()),
    );

    // Score lifecycle services shared by the gateways.
    let beatmap_provider = build_beatmap_provider(&storage)?;
    let file_provider = build_file_provider();
    let score_service = Arc::new(nagoya_core::ScoreService::new(
        storage.score_repository(),
        beatmap_provider.clone(),
        file_provider,
        PerformanceCalculator::new(),
    ));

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
        state
            .with_score_services(ScoreServices {
                scores: score_service,
                beatmaps: beatmap_provider,
                tokens: ScoreTokenStore::default(),
            })
            .with_social(social)
    };

    let app = axum::Router::new()
        .merge(bancho_router(bancho_state))
        .merge(lazer_router(Arc::new(lazer_state)));
    let listener = tokio::net::TcpListener::bind(args.bind).await?;
    info!(%args.bind, "nagoya server listening (bancho + lazer gateways)");

    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await?;
    info!("nagoya server stopped");
    Ok(())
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
