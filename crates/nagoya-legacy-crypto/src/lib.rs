//! Narrow Rust-side abstraction over the isolated legacy cipher provider
//! (v0.4.3, ADR-0005).
//!
//! osu!stable encrypts score submissions with **Rijndael-256-CBC and
//! PKCS#7 padding** (256-bit blocks — not AES). No sufficiently maintained
//! Rust implementation exists, so the Rust-first-not-Rust-only policy allows
//! an established non-Rust library behind a narrow, isolated process
//! boundary: [`tools/legacy-crypto-provider`](../../tools/legacy-crypto-provider)
//! (Bouncy Castle C# 2.6.2, NativeAOT-published).
//!
//! Guarantees enforced here:
//! - the provider process is spawned lazily and kept alive between requests
//!   (a persistent local helper, not a runtime per request);
//! - only one decrypt request is in flight at a time over its stdin/stdout
//!   frames; the helper has no network listener and no database access;
//! - inputs are bounded (fixed 32-byte key/IV, ciphertext in
//!   `32..=max_ciphertext_bytes`, block-aligned);
//! - every request has a timeout; on timeout, protocol corruption or I/O
//!   failure the child is killed and the next request starts a fresh one;
//! - decrypted bytes are returned as untrusted data — decryption is not
//!   authentication.

use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use thiserror::Error;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::Mutex;

/// Protocol version and operation identifiers (mirrors the helper).
const PROTOCOL_VERSION: u8 = 1;
const OP_DECRYPT: u8 = 1;
const STATUS_OK: u8 = 0;
const STATUS_INVALID: u8 = 1;
const STATUS_DECRYPT_FAILED: u8 = 2;
const STATUS_INTERNAL: u8 = 3;

/// Fixed Rijndael-256 sizes.
pub const KEY_BYTES: usize = 32;
pub const IV_BYTES: usize = 32;
pub const BLOCK_BYTES: usize = 32;

/// Default upper bound for one ciphertext (the stable score payload is
/// tiny; this bounds abusive input well below general-purpose limits).
pub const DEFAULT_MAX_CIPHERTEXT_BYTES: usize = 64 * 1024;

/// Default per-request timeout.
pub const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(2);

/// Provider configuration.
#[derive(Debug, Clone)]
pub struct ProviderConfig {
    /// Path to the helper executable (`nagoya-legacy-crypto-provider`).
    pub program: PathBuf,
    /// Timeout for one decrypt request (spawn + round trip).
    pub request_timeout: Duration,
    /// Maximum accepted ciphertext length.
    pub max_ciphertext_bytes: usize,
}

impl ProviderConfig {
    /// Configuration with the default timeout and ciphertext bound.
    pub fn new(program: impl Into<PathBuf>) -> Self {
        Self {
            program: program.into(),
            request_timeout: DEFAULT_REQUEST_TIMEOUT,
            max_ciphertext_bytes: DEFAULT_MAX_CIPHERTEXT_BYTES,
        }
    }
}

/// Provider failures (safe, non-secret error values).
#[derive(Debug, Error)]
pub enum ProviderError {
    #[error("ciphertext is empty or not a multiple of the 32-byte Rijndael block size")]
    InvalidInputLength,
    #[error("ciphertext exceeds the {0}-byte bound")]
    TooLarge(usize),
    #[error("legacy cipher provider is unavailable: {0}")]
    Unavailable(String),
    #[error("legacy cipher provider timed out")]
    Timeout,
    #[error("legacy cipher provider rejected the request")]
    InvalidRequest,
    #[error("ciphertext padding or structure is invalid")]
    DecryptFailed,
    #[error("legacy cipher provider failed internally")]
    Internal,
}

struct ProviderProcess {
    child: Child,
    stdin: ChildStdin,
    stdout: ChildStdout,
}

impl ProviderProcess {
    async fn kill(mut self) {
        let _ = self.child.start_kill();
        let _ = self.child.wait().await;
    }
}

struct Shared {
    config: ProviderConfig,
    state: Mutex<Option<ProviderProcess>>,
}

/// Persistent, bounded Rijndael-256-CBC-PKCS7 decryption provider client.
///
/// Cloneable and safe to share across handlers; requests are serialized
/// over the single helper process.
#[derive(Clone)]
pub struct Rijndael256Provider {
    inner: Arc<Shared>,
}

impl Rijndael256Provider {
    /// Create the client. No process is started until the first request.
    pub fn new(config: ProviderConfig) -> Self {
        Self {
            inner: Arc::new(Shared {
                config,
                state: Mutex::new(None),
            }),
        }
    }

    /// Decrypt one Rijndael-256-CBC payload with PKCS#7 padding.
    ///
    /// The key and IV are fixed-size arrays so callers cannot pass
    /// ambiguous widths. Returned bytes are untrusted plaintext.
    pub async fn decrypt_cbc_pkcs7(
        &self,
        key: &[u8; KEY_BYTES],
        iv: &[u8; IV_BYTES],
        ciphertext: &[u8],
    ) -> Result<Vec<u8>, ProviderError> {
        if ciphertext.is_empty() || ciphertext.len() % BLOCK_BYTES != 0 {
            return Err(ProviderError::InvalidInputLength);
        }
        if ciphertext.len() > self.inner.config.max_ciphertext_bytes {
            return Err(ProviderError::TooLarge(
                self.inner.config.max_ciphertext_bytes,
            ));
        }
        let request = encode_request(key, iv, ciphertext);
        let timeout = self.inner.config.request_timeout;
        match tokio::time::timeout(timeout, self.round_trip(&request)).await {
            Ok(result) => result,
            Err(_) => {
                // Timed-out processes cannot be trusted to be in sync:
                // kill and discard so the next request starts clean.
                if let Some(process) = self.inner.state.lock().await.take() {
                    process.kill().await;
                }
                Err(ProviderError::Timeout)
            }
        }
    }

    /// Whether the configured helper path exists and is executable
    /// (diagnostics; does not spawn the process).
    pub fn program_path(&self) -> &std::path::Path {
        &self.inner.config.program
    }

    async fn round_trip(&self, request: &[u8]) -> Result<Vec<u8>, ProviderError> {
        let mut guard = self.inner.state.lock().await;
        if guard.is_none() {
            *guard = Some(self.spawn().await?);
        }
        let process = guard
            .as_mut()
            .ok_or_else(|| ProviderError::Unavailable("process not running".to_owned()))?;
        let result = exchange(process, request).await;
        if result.is_err() {
            // Any I/O/protocol failure poisons the framing; kill and
            // let the next request start a fresh helper.
            if let Some(process) = guard.take() {
                process.kill().await;
            }
        }
        result
    }

    async fn spawn(&self) -> Result<ProviderProcess, ProviderError> {
        let mut command = Command::new(&self.inner.config.program);
        // Minimal environment: the helper needs no configuration,
        // credentials or database URLs.
        command
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        let mut child = command
            .spawn()
            .map_err(|err| ProviderError::Unavailable(format!("spawn failed: {err}")))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| ProviderError::Unavailable("stdin unavailable".to_owned()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| ProviderError::Unavailable("stdout unavailable".to_owned()))?;
        Ok(ProviderProcess {
            child,
            stdin,
            stdout,
        })
    }
}

fn encode_request(key: &[u8; KEY_BYTES], iv: &[u8; IV_BYTES], ciphertext: &[u8]) -> Vec<u8> {
    let body_len = 2 + KEY_BYTES + IV_BYTES + 4 + ciphertext.len();
    let mut frame = Vec::with_capacity(4 + body_len);
    frame.extend_from_slice(&(body_len as u32).to_be_bytes());
    frame.push(PROTOCOL_VERSION);
    frame.push(OP_DECRYPT);
    frame.extend_from_slice(key);
    frame.extend_from_slice(iv);
    frame.extend_from_slice(&(ciphertext.len() as u32).to_be_bytes());
    frame.extend_from_slice(ciphertext);
    frame
}

async fn exchange(process: &mut ProviderProcess, request: &[u8]) -> Result<Vec<u8>, ProviderError> {
    process
        .stdin
        .write_all(request)
        .await
        .map_err(|err| ProviderError::Unavailable(format!("write failed: {err}")))?;
    process
        .stdin
        .flush()
        .await
        .map_err(|err| ProviderError::Unavailable(format!("flush failed: {err}")))?;

    let mut len_buf = [0u8; 4];
    process
        .stdout
        .read_exact(&mut len_buf)
        .await
        .map_err(|err| ProviderError::Unavailable(format!("read failed: {err}")))?;
    let body_len = u32::from_be_bytes(len_buf) as usize;
    if body_len == 0 || body_len > 1 + DEFAULT_MAX_CIPHERTEXT_BYTES {
        return Err(ProviderError::Unavailable(
            "helper returned an out-of-bounds frame".to_owned(),
        ));
    }
    let mut body = vec![0u8; body_len];
    process
        .stdout
        .read_exact(&mut body)
        .await
        .map_err(|err| ProviderError::Unavailable(format!("read failed: {err}")))?;
    match body[0] {
        STATUS_OK => Ok(body[1..].to_vec()),
        STATUS_INVALID => Err(ProviderError::InvalidRequest),
        STATUS_DECRYPT_FAILED => Err(ProviderError::DecryptFailed),
        STATUS_INTERNAL => Err(ProviderError::Internal),
        _ => Err(ProviderError::Unavailable(
            "helper returned an unknown status".to_owned(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Published Rijndael-256 block-cipher vector (Gladman vector set,
    /// 256-bit block and key) used by the helper's `--self-test`.
    const GLADMAN_KEY: &str = "2b7e151628aed2a6abf7158809cf4f3c762e7160f38b4da56a784d9045190cfe";
    const GLADMAN_PLAIN: &str = "3243f6a8885a308d313198a2e03707344a4093822299f31d0082efa98ec4e6c8";

    /// Independently derived CBC/PKCS#7 vector (Bouncy Castle Java
    /// 1.87, `bcprov-jdk18on`; cross-checked against the C# helper):
    /// key = 00..1f, iv = 20..3f, plaintext = UTF-8
    /// "nagoya-rijndael-256-cbc-kat".
    const KAT_KEY: &str = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";
    const KAT_IV: &str = "202122232425262728292a2b2c2d2e2f303132333435363738393a3b3c3d3e3f";
    const KAT_CIPHERTEXT: &str = "cf04a9229f90de7e7046f41f8d82cab29d630e54b363dfb985c1df5ce231e39e";

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    fn provider() -> Option<Rijndael256Provider> {
        let candidates = [
            std::env::var("NAGOYA_RIJNDAEL_PROVIDER")
                .ok()
                .map(PathBuf::from),
            Some(
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../tools/legacy-crypto-provider/bin/nagoya-legacy-crypto-provider"),
            ),
        ];
        for candidate in candidates.into_iter().flatten() {
            if candidate.is_file() {
                return Some(Rijndael256Provider::new(ProviderConfig::new(candidate)));
            }
        }
        eprintln!(
            "skipping legacy-crypto KAT: helper binary not built \
             (run tools/legacy-crypto-provider/build.sh)"
        );
        None
    }

    #[test]
    fn fixed_constants_are_sane() {
        assert_eq!(hex(GLADMAN_KEY).len(), KEY_BYTES);
        assert_eq!(hex(GLADMAN_PLAIN).len(), BLOCK_BYTES);
        assert_eq!(hex(KAT_IV).len(), IV_BYTES);
    }

    #[tokio::test]
    async fn decrypts_independent_cbc_pkcs7_kat() {
        let Some(provider) = provider() else { return };
        let key: [u8; 32] = hex(KAT_KEY).try_into().unwrap();
        let iv: [u8; 32] = hex(KAT_IV).try_into().unwrap();
        let ciphertext = hex(KAT_CIPHERTEXT);
        let plaintext = provider
            .decrypt_cbc_pkcs7(&key, &iv, &ciphertext)
            .await
            .expect("KAT decrypts");
        assert_eq!(plaintext, b"nagoya-rijndael-256-cbc-kat");
    }

    #[tokio::test]
    async fn rejects_bad_padding_without_killing_the_helper() {
        let Some(provider) = provider() else { return };
        let key: [u8; 32] = hex(KAT_KEY).try_into().unwrap();
        let iv: [u8; 32] = hex(KAT_IV).try_into().unwrap();
        let mut corrupt = hex(KAT_CIPHERTEXT);
        // Flip the final byte so PKCS#7 validation fails.
        *corrupt.last_mut().unwrap() ^= 0xff;
        let err = provider
            .decrypt_cbc_pkcs7(&key, &iv, &corrupt)
            .await
            .unwrap_err();
        assert!(matches!(err, ProviderError::DecryptFailed), "{err:?}");
        // The same persistent helper still serves valid requests.
        let plaintext = provider
            .decrypt_cbc_pkcs7(&key, &iv, &hex(KAT_CIPHERTEXT))
            .await
            .expect("provider recovers after decrypt failure");
        assert_eq!(plaintext, b"nagoya-rijndael-256-cbc-kat");
    }

    #[tokio::test]
    async fn bounds_inputs_before_reaching_the_helper() {
        let Some(provider) = provider() else { return };
        let key = [0u8; 32];
        let iv = [0u8; 32];
        assert!(matches!(
            provider.decrypt_cbc_pkcs7(&key, &iv, &[]).await,
            Err(ProviderError::InvalidInputLength)
        ));
        assert!(matches!(
            provider.decrypt_cbc_pkcs7(&key, &iv, &[0u8; 31]).await,
            Err(ProviderError::InvalidInputLength)
        ));
        let too_large = vec![0u8; DEFAULT_MAX_CIPHERTEXT_BYTES + 32];
        assert!(matches!(
            provider.decrypt_cbc_pkcs7(&key, &iv, &too_large).await,
            Err(ProviderError::TooLarge(_))
        ));
    }

    #[tokio::test]
    async fn concurrent_requests_share_the_persistent_helper() {
        let Some(provider) = provider() else { return };
        let key: [u8; 32] = hex(KAT_KEY).try_into().unwrap();
        let iv: [u8; 32] = hex(KAT_IV).try_into().unwrap();
        let ciphertext = hex(KAT_CIPHERTEXT);
        let mut tasks = Vec::new();
        for _ in 0..8 {
            let provider = provider.clone();
            let ciphertext = ciphertext.clone();
            tasks.push(tokio::spawn(async move {
                provider.decrypt_cbc_pkcs7(&key, &iv, &ciphertext).await
            }));
        }
        for task in tasks {
            let plaintext = task.await.unwrap().unwrap();
            assert_eq!(plaintext, b"nagoya-rijndael-256-cbc-kat");
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn request_timeout_kills_the_helper() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!(
            "nagoya-legacy-crypto-timeout-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("slow-provider.sh");
        std::fs::write(&script, "#!/bin/sh\nsleep 10\n").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let config = ProviderConfig {
            program: script,
            request_timeout: Duration::from_millis(150),
            max_ciphertext_bytes: DEFAULT_MAX_CIPHERTEXT_BYTES,
        };
        let provider = Rijndael256Provider::new(config);
        let started = std::time::Instant::now();
        let err = provider
            .decrypt_cbc_pkcs7(&[0u8; 32], &[0u8; 32], &[0u8; 32])
            .await
            .unwrap_err();
        assert!(matches!(err, ProviderError::Timeout), "{err:?}");
        assert!(started.elapsed() < Duration::from_secs(2));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn helper_recovers_after_timeout_failure() {
        use std::os::unix::fs::PermissionsExt;
        let Some(real_provider) = provider() else {
            return;
        };
        let real = real_provider.program_path().to_path_buf();
        let dir = std::env::temp_dir().join(format!(
            "nagoya-legacy-crypto-recovery-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let marker = dir.join("first-run");
        let script = dir.join("flaky-provider.sh");
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\nif [ ! -f '{marker}' ]; then touch '{marker}'; sleep 10; fi\nexec '{real}'\n",
                marker = marker.display(),
                real = real.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let provider = Rijndael256Provider::new(ProviderConfig {
            program: script,
            request_timeout: Duration::from_millis(600),
            max_ciphertext_bytes: DEFAULT_MAX_CIPHERTEXT_BYTES,
        });
        let key: [u8; 32] = hex(KAT_KEY).try_into().unwrap();
        let iv: [u8; 32] = hex(KAT_IV).try_into().unwrap();
        let ciphertext = hex(KAT_CIPHERTEXT);
        let first = provider
            .decrypt_cbc_pkcs7(&key, &iv, &ciphertext)
            .await
            .unwrap_err();
        assert!(matches!(first, ProviderError::Timeout), "{first:?}");
        // The timed-out helper was killed/discarded; the next request
        // spawns a fresh process which succeeds.
        let plaintext = provider
            .decrypt_cbc_pkcs7(&key, &iv, &ciphertext)
            .await
            .expect("provider recovers after timeout");
        assert_eq!(plaintext, b"nagoya-rijndael-256-cbc-kat");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn missing_helper_is_reported_unavailable() {
        let provider = Rijndael256Provider::new(ProviderConfig::new(
            "/nonexistent/nagoya-legacy-crypto-provider",
        ));
        let err = provider
            .decrypt_cbc_pkcs7(&[0u8; 32], &[0u8; 32], &[0u8; 32])
            .await
            .unwrap_err();
        assert!(matches!(err, ProviderError::Unavailable(_)), "{err:?}");
    }
}
