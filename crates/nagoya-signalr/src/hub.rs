//! Transport-independent hub connection driver.
//!
//! [`run_connection`] drives one authenticated hub connection through
//! its lifecycle — handshake, message loop, keepalive, timeout,
//! shutdown — against an abstract [`Transport`]. Gateways adapt their
//! concrete transport (the lazer gateway uses axum WebSockets) and
//! implement [`Hub`] for their domain contracts; this crate never sees
//! sockets, users or presence (ADR-0001 crate boundaries).
//!
//! Keepalive mirrors the ASP.NET Core SignalR defaults used by
//! osu-server-spectator @ `69129dd`: ping every 15 s, disconnect peers
//! silent for over 30 s (both configurable via [`HubConfig`]).
//! Outbound server-to-client messages travel through a bounded
//! drop-oldest queue ([`OutboundQueue`]) so a slow consumer can never
//! grow memory without bound (project requirements §17).

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use thiserror::Error;
use tokio::sync::Notify;
use tracing::{debug, warn};

use crate::framing::{self, FrameDecoder};
use crate::msgpack::{DecodeLimits, Value};
use crate::protocol::{
    handshake_error, handshake_success, CompletionResult, HandshakeRequest, HubMessage,
    ProtocolError, HANDSHAKE_SEPARATOR, MAX_HANDSHAKE_BYTES,
};

/// Connection driver failures.
#[derive(Debug, Error)]
pub enum HubError {
    #[error("transport error: {0}")]
    Transport(String),
    #[error("peer timed out (no message for {0:?})")]
    Timeout(Duration),
    #[error("protocol error: {0}")]
    Protocol(#[from] ProtocolError),
    #[error("framing error: {0}")]
    Framing(#[from] framing::FramingError),
    #[error("connection closed")]
    Closed,
    #[error("outbound queue is full and the message was dropped")]
    OutboundFull,
}

/// Configuration for [`run_connection`].
#[derive(Debug, Clone)]
pub struct HubConfig {
    /// MessagePack decode bounds for inbound messages.
    pub decode_limits: DecodeLimits,
    /// Maximum encoded size of an outbound message.
    pub max_send_bytes: usize,
    /// Keepalive ping interval.
    pub keepalive_interval: Duration,
    /// Disconnect a peer that sends nothing for this long.
    pub client_timeout: Duration,
    /// Bound of the outbound queue (messages, not bytes).
    pub outbound_capacity: usize,
}

impl Default for HubConfig {
    fn default() -> Self {
        Self {
            decode_limits: DecodeLimits::default(),
            max_send_bytes: 32 * 1024,
            keepalive_interval: Duration::from_secs(15),
            client_timeout: Duration::from_secs(30),
            outbound_capacity: 256,
        }
    }
}

/// A binary-message transport (one WebSocket connection, one
/// long-polling session, …). Messages are byte streams: a single
/// transport message may carry one or several VarInt-framed hub
/// messages.
#[async_trait]
pub trait Transport: Send {
    /// Send raw bytes as one transport message.
    async fn send(&mut self, bytes: &[u8]) -> Result<(), HubError>;
    /// Receive the next transport message; `Ok(None)` means the peer
    /// closed the transport.
    async fn recv(&mut self) -> Result<Option<Vec<u8>>, HubError>;
}

/// A client method invocation delivered to [`Hub::invoke`].
#[derive(Debug, Clone)]
pub struct Invocation {
    /// Present when the client expects a completion.
    pub invocation_id: Option<String>,
    /// The hub method name.
    pub target: String,
    /// The method arguments.
    pub arguments: Vec<Value>,
}

/// Per-connection context handed to [`Hub`] callbacks. Carries the
/// connection identity and the bounded outbound queue used for
/// server-to-client messages. Cloneable so a hub registry can hold a
/// handle to every live connection for broadcasts.
#[derive(Clone, Debug)]
pub struct ConnectionContext {
    /// The connection id (from the negotiate token).
    pub connection_id: String,
    outbound: Arc<OutboundQueue>,
    config: HubConfig,
}

impl ConnectionContext {
    /// Queue a server-to-client hub message (encoded immediately).
    ///
    /// Returns [`HubError::OutboundFull`] when the message was dropped
    /// because the bounded queue reached capacity (the oldest queued
    /// message is dropped first; drops are counted).
    pub fn send_message(&self, message: &HubMessage) -> Result<(), HubError> {
        let payload = message.encode(self.config.max_send_bytes)?;
        let mut frame = Vec::with_capacity(payload.len() + 10);
        framing::frame(&payload, &mut frame);
        self.outbound.push(frame)
    }

    /// Queue a non-blocking server-to-client invocation (an event).
    pub fn send_invocation(&self, target: &str, arguments: Vec<Value>) -> Result<(), HubError> {
        self.send_message(&HubMessage::Invocation {
            invocation_id: None,
            target: target.to_owned(),
            arguments,
        })
    }

    /// The number of messages dropped for this connection so far.
    pub fn dropped_messages(&self) -> u64 {
        self.outbound.dropped()
    }
}

/// The hub contract: domain logic per connection, transport-agnostic.
#[async_trait]
pub trait Hub: Send + Sync {
    /// Called once after the handshake succeeds, before any
    /// invocation is dispatched.
    async fn on_connected(&self, ctx: &ConnectionContext) -> Result<(), HubError>;

    /// Dispatch one client invocation; the returned result becomes the
    /// completion message (when the client supplied an invocation id).
    async fn invoke(&self, ctx: &ConnectionContext, invocation: &Invocation) -> CompletionResult;

    /// Called when the transport ends for any reason (after the close
    /// message, if any, was sent).
    async fn on_disconnected(&self, ctx: &ConnectionContext);

    /// Called when the server begins shutting down, before the close
    /// message is sent. Hubs use this to deliver their shutdown
    /// event (e.g. the metadata hub's `ServerShuttingDown`).
    async fn on_shutdown(&self, _ctx: &ConnectionContext) {}
}

/// A bounded drop-oldest outbound queue with drop counting.
#[derive(Debug)]
pub struct OutboundQueue {
    inner: Mutex<VecDeque<Vec<u8>>>,
    capacity: usize,
    dropped: AtomicU64,
    notify: Notify,
}

impl OutboundQueue {
    fn new(capacity: usize) -> Self {
        Self {
            inner: Mutex::new(VecDeque::new()),
            capacity: capacity.max(1),
            dropped: AtomicU64::new(0),
            notify: Notify::new(),
        }
    }

    fn push(&self, frame: Vec<u8>) -> Result<(), HubError> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if inner.len() >= self.capacity {
            inner.pop_front();
            self.dropped.fetch_add(1, Ordering::Relaxed);
        }
        inner.push_back(frame);
        drop(inner);
        self.notify.notify_one();
        Ok(())
    }

    fn pop(&self) -> Option<Vec<u8>> {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .pop_front()
    }

    fn dropped(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }
}

/// Run one hub connection to completion.
///
/// `shutdown` resolves when the server is going down: the hub's
/// [`Hub::on_shutdown`] hook runs, a close message is sent, and the
/// connection ends cleanly.
pub async fn run_connection<T, H>(
    mut transport: T,
    hub: H,
    connection_id: String,
    config: HubConfig,
    mut shutdown: tokio::sync::watch::Receiver<bool>,
) -> Result<(), HubError>
where
    T: Transport,
    H: Hub,
{
    // --- Handshake ---------------------------------------------------
    // The first transport message carries the JSON handshake request
    // terminated by 0x1E.
    let first = transport.recv().await?.ok_or(HubError::Closed)?;
    if first.len() > MAX_HANDSHAKE_BYTES {
        transport
            .send(&handshake_error("handshake request too large"))
            .await?;
        return Err(HubError::Closed);
    }
    let Some(separator) = first.iter().position(|&b| b == HANDSHAKE_SEPARATOR) else {
        transport
            .send(&handshake_error("handshake request is not terminated"))
            .await?;
        return Err(HubError::Closed);
    };
    let request = match HandshakeRequest::parse(&first[..separator]) {
        Ok(request) => request,
        Err(err) => {
            debug!(%err, "handshake rejected");
            transport.send(&handshake_error(&err.to_string())).await?;
            return Err(HubError::Closed);
        }
    };
    debug!(
        protocol = %request.protocol,
        version = request.version,
        "hub handshake accepted"
    );
    transport.send(&handshake_success()).await?;

    // --- Message loop -------------------------------------------------
    let outbound = Arc::new(OutboundQueue::new(config.outbound_capacity));
    let ctx = ConnectionContext {
        connection_id: connection_id.clone(),
        outbound: outbound.clone(),
        config: config.clone(),
    };

    hub.on_connected(&ctx).await?;

    let result = message_loop(
        &mut transport,
        &hub,
        &ctx,
        &outbound,
        &config,
        &mut shutdown,
    )
    .await;

    hub.on_disconnected(&ctx).await;
    if outbound.dropped() > 0 {
        warn!(
            connection_id = %connection_id,
            dropped = outbound.dropped(),
            "outbound hub messages were dropped (slow consumer)"
        );
    }
    result
}

async fn message_loop<T, H>(
    transport: &mut T,
    hub: &H,
    ctx: &ConnectionContext,
    outbound: &Arc<OutboundQueue>,
    config: &HubConfig,
    shutdown: &mut tokio::sync::watch::Receiver<bool>,
) -> Result<(), HubError>
where
    T: Transport,
    H: Hub,
{
    let mut decoder = FrameDecoder::new();
    let mut ping = tokio::time::interval(config.keepalive_interval);
    ping.tick().await; // the first tick is immediate; consume it
    let mut last_received = Instant::now();
    let mut timeout_check = tokio::time::interval(Duration::from_secs(5));

    // Flush anything queued during on_connected before entering the
    // loop, so events always precede later completions.
    while let Some(frame) = outbound.pop() {
        transport.send(&frame).await?;
    }

    loop {
        tokio::select! {
            inbound = transport.recv() => {
                let Some(bytes) = inbound? else {
                    return Err(HubError::Closed);
                };
                last_received = Instant::now();
                let frames = decoder.push(&bytes, config.decode_limits.max_message_bytes)?;
                for frame in frames {
                    if let Some(done) = dispatch(frame, hub, ctx, transport, config).await? {
                        return Ok(done);
                    }
                }
            }
            _ = outbound.notify.notified() => {
            // Drain whatever is queued; sends happen below.
            }
            _ = ping.tick() => {
                send_frame(transport, &HubMessage::Ping, config).await?;
            }
            _ = timeout_check.tick() => {
                if last_received.elapsed() > config.client_timeout {
                    return Err(HubError::Timeout(config.client_timeout));
                }
            }
            changed = shutdown.changed() => {
                if changed.is_ok() && *shutdown.borrow() {
                    hub.on_shutdown(ctx).await;
                    while let Some(frame) = outbound.pop() {
                        let _ = transport.send(&frame).await;
                    }
                    let _ = send_frame(transport, &HubMessage::Close { error: None }, config).await;
                    return Ok(());
                }
            }
        }

        // Flush outbound queue after every select wakeup. Completions
        // are queued (not sent directly) so every outbound message
        // keeps its causal order.
        while let Some(frame) = outbound.pop() {
            transport.send(&frame).await?;
        }
    }
}

/// Dispatch one framed hub message. Returns `Ok(Some(()))` when the
/// connection should end cleanly (client close message).
async fn dispatch<T, H>(
    frame: Vec<u8>,
    hub: &H,
    ctx: &ConnectionContext,
    transport: &mut T,
    config: &HubConfig,
) -> Result<Option<()>, HubError>
where
    T: Transport,
    H: Hub,
{
    let message = match HubMessage::parse(&frame, &config.decode_limits) {
        Ok(message) => message,
        Err(err) => {
            debug!(%err, "closing connection on malformed hub message");
            let _ = send_frame(
                transport,
                &HubMessage::Close {
                    error: Some("malformed hub message".to_owned()),
                },
                config,
            )
            .await;
            return Err(HubError::Protocol(err));
        }
    };

    match message {
        HubMessage::Invocation {
            invocation_id,
            target,
            arguments,
        } => {
            let invocation = Invocation {
                invocation_id: invocation_id.clone(),
                target,
                arguments,
            };
            let result = hub.invoke(ctx, &invocation).await;
            if let Some(id) = invocation_id {
                ctx.send_message(&HubMessage::Completion {
                    invocation_id: id,
                    result,
                })?;
            }
        }
        HubMessage::Ping => {
            // Keepalive: activity already recorded by the caller.
        }
        HubMessage::Close { error } => {
            debug!(?error, "client closed the hub connection");
            return Ok(Some(()));
        }
        HubMessage::StreamInvocation {
            invocation_id,
            target,
            ..
        } => {
            // No hub in the pinned contracts uses client streaming;
            // fail explicitly rather than silently ignoring.
            if let Some(id) = invocation_id {
                ctx.send_message(&HubMessage::Completion {
                    invocation_id: id,
                    result: CompletionResult::Error(format!(
                        "streaming invocation '{target}' is not supported"
                    )),
                })?;
            }
        }
        HubMessage::CancelInvocation { .. }
        | HubMessage::StreamItem { .. }
        | HubMessage::Completion { .. } => {
            // The server sends no blocking invocations or streams, so
            // none of these can reference a live operation.
            debug!("ignoring unsolicited hub message");
        }
    }
    Ok(None)
}

async fn send_frame<T: Transport>(
    transport: &mut T,
    message: &HubMessage,
    config: &HubConfig,
) -> Result<(), HubError> {
    let payload = message.encode(config.max_send_bytes)?;
    let mut frame = Vec::with_capacity(payload.len() + 10);
    framing::frame(&payload, &mut frame);
    transport.send(&frame).await
}

/// A test outbox capturing the frames a [`ConnectionContext`] queues.
#[doc(hidden)]
#[derive(Debug, Clone)]
pub struct TestOutbox {
    queue: Arc<OutboundQueue>,
}

impl TestOutbox {
    /// Drain all queued frames (oldest first).
    pub fn drain(&self) -> Vec<Vec<u8>> {
        let mut frames = Vec::new();
        while let Some(frame) = self.queue.pop() {
            frames.push(frame);
        }
        frames
    }
}

/// Test helper: build a [`ConnectionContext`] whose outbound frames
/// are captured by the returned [`TestOutbox`] instead of a transport.
#[doc(hidden)]
pub fn test_context(connection_id: &str, config: HubConfig) -> (ConnectionContext, TestOutbox) {
    let outbound = Arc::new(OutboundQueue::new(config.outbound_capacity));
    let ctx = ConnectionContext {
        connection_id: connection_id.to_owned(),
        outbound: outbound.clone(),
        config,
    };
    (ctx, TestOutbox { queue: outbound })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex as StdMutex;

    /// A scripted in-memory transport for driver tests.
    struct ScriptedTransport {
        inbound: StdMutex<VecDeque<Vec<u8>>>,
        sent: Arc<StdMutex<Vec<Vec<u8>>>>,
    }

    impl ScriptedTransport {
        fn new(inbound: Vec<Vec<u8>>, sent: Arc<StdMutex<Vec<Vec<u8>>>>) -> Self {
            Self {
                inbound: StdMutex::new(inbound.into_iter().collect()),
                sent,
            }
        }
    }

    #[async_trait]
    impl Transport for ScriptedTransport {
        async fn send(&mut self, bytes: &[u8]) -> Result<(), HubError> {
            self.sent.lock().unwrap().push(bytes.to_vec());
            Ok(())
        }

        async fn recv(&mut self) -> Result<Option<Vec<u8>>, HubError> {
            Ok(self.inbound.lock().unwrap().pop_front())
        }
    }

    struct RecordingHub {
        invocations: Arc<StdMutex<Vec<String>>>,
        connected: Arc<StdMutex<bool>>,
        disconnected: Arc<StdMutex<bool>>,
    }

    #[async_trait]
    impl Hub for RecordingHub {
        async fn on_connected(&self, _ctx: &ConnectionContext) -> Result<(), HubError> {
            *self.connected.lock().unwrap() = true;
            Ok(())
        }

        async fn invoke(
            &self,
            _ctx: &ConnectionContext,
            invocation: &Invocation,
        ) -> CompletionResult {
            self.invocations
                .lock()
                .unwrap()
                .push(invocation.target.clone());
            match invocation.target.as_str() {
                "Echo" => CompletionResult::Value(invocation.arguments[0].clone()),
                "Fail" => CompletionResult::Error("expected failure".to_owned()),
                _ => CompletionResult::Void,
            }
        }

        async fn on_disconnected(&self, _ctx: &ConnectionContext) {
            *self.disconnected.lock().unwrap() = true;
        }
    }

    fn frame_message(message: &HubMessage) -> Vec<u8> {
        let payload = message.encode(4096).unwrap();
        let mut frame = Vec::new();
        framing::frame(&payload, &mut frame);
        frame
    }

    #[allow(clippy::type_complexity)]
    fn harness(
        inbound_messages: Vec<Vec<u8>>,
    ) -> (
        ScriptedTransport,
        RecordingHub,
        Arc<StdMutex<Vec<Vec<u8>>>>,
        Arc<StdMutex<Vec<String>>>,
        Arc<StdMutex<bool>>,
        Arc<StdMutex<bool>>,
    ) {
        let sent = Arc::new(StdMutex::new(Vec::new()));
        let transport = ScriptedTransport::new(inbound_messages, sent.clone());
        let invocations = Arc::new(StdMutex::new(Vec::new()));
        let connected = Arc::new(StdMutex::new(false));
        let disconnected = Arc::new(StdMutex::new(false));
        let hub = RecordingHub {
            invocations: invocations.clone(),
            connected: connected.clone(),
            disconnected: disconnected.clone(),
        };
        (transport, hub, sent, invocations, connected, disconnected)
    }

    fn shutdown_rx() -> tokio::sync::watch::Receiver<bool> {
        let (tx, rx) = tokio::sync::watch::channel(false);
        std::mem::forget(tx);
        rx
    }

    #[tokio::test]
    async fn full_lifecycle_handshake_invocation_completion_close() {
        let mut inbound = vec![b"{\"protocol\":\"messagepack\",\"version\":1}\x1e".to_vec()];
        inbound.push(frame_message(&HubMessage::Invocation {
            invocation_id: Some("1".to_owned()),
            target: "Echo".to_owned(),
            arguments: vec![Value::Str("hi".to_owned())],
        }));
        inbound.push(frame_message(&HubMessage::Invocation {
            invocation_id: Some("2".to_owned()),
            target: "Fail".to_owned(),
            arguments: vec![],
        }));
        inbound.push(frame_message(&HubMessage::Close { error: None }));

        let (transport, hub, sent, invocations, connected, disconnected) = harness(inbound);
        run_connection(
            transport,
            hub,
            "conn-1".to_owned(),
            HubConfig::default(),
            shutdown_rx(),
        )
        .await
        .unwrap();

        assert!(*connected.lock().unwrap());
        assert!(*disconnected.lock().unwrap());
        assert_eq!(
            invocations.lock().unwrap().as_slice(),
            &["Echo".to_owned(), "Fail".to_owned()]
        );

        let sent = sent.lock().unwrap();
        // handshake response
        assert_eq!(sent[0], b"{}\x1e");
        // completion for Echo: value "hi"
        let completion = HubMessage::parse(&sent[1][1..], &DecodeLimits::default()).unwrap();
        assert_eq!(
            completion,
            HubMessage::Completion {
                invocation_id: "1".to_owned(),
                result: CompletionResult::Value(Value::Str("hi".to_owned())),
            }
        );
        // completion for Fail: error
        let completion = HubMessage::parse(&sent[2][1..], &DecodeLimits::default()).unwrap();
        assert_eq!(
            completion,
            HubMessage::Completion {
                invocation_id: "2".to_owned(),
                result: CompletionResult::Error("expected failure".to_owned()),
            }
        );
    }

    #[tokio::test]
    async fn rejects_unsupported_handshake_protocol() {
        let inbound = vec![b"{\"protocol\":\"json\",\"version\":1}\x1e".to_vec()];
        let (transport, hub, sent, _, _, disconnected) = harness(inbound);
        let result = run_connection(
            transport,
            hub,
            "conn-2".to_owned(),
            HubConfig::default(),
            shutdown_rx(),
        )
        .await;
        assert!(result.is_err());
        assert!(!*disconnected.lock().unwrap());
        let sent = sent.lock().unwrap();
        assert!(std::str::from_utf8(&sent[0]).unwrap().contains("error"));
    }

    #[tokio::test]
    async fn server_invocations_flow_through_the_bounded_queue() {
        let mut inbound = vec![b"{\"protocol\":\"messagepack\",\"version\":1}\x1e".to_vec()];
        // One invocation whose hub implementation pushes an event.
        inbound.push(frame_message(&HubMessage::Invocation {
            invocation_id: Some("9".to_owned()),
            target: "Echo".to_owned(),
            arguments: vec![Value::Int(1)],
        }));
        inbound.push(frame_message(&HubMessage::Close { error: None }));

        struct PushingHub;
        #[async_trait]
        impl Hub for PushingHub {
            async fn on_connected(&self, ctx: &ConnectionContext) -> Result<(), HubError> {
                ctx.send_invocation("UserPresenceUpdated", vec![Value::Int(4), Value::Nil])
            }
            async fn invoke(
                &self,
                _ctx: &ConnectionContext,
                _invocation: &Invocation,
            ) -> CompletionResult {
                CompletionResult::Void
            }
            async fn on_disconnected(&self, _ctx: &ConnectionContext) {}
        }

        let sent = Arc::new(StdMutex::new(Vec::new()));
        let transport = ScriptedTransport::new(inbound, sent.clone());
        run_connection(
            transport,
            PushingHub,
            "conn-3".to_owned(),
            HubConfig::default(),
            shutdown_rx(),
        )
        .await
        .unwrap();

        let sent = sent.lock().unwrap();
        // handshake, then the queued event, then the completion.
        let event = HubMessage::parse(&sent[1][1..], &DecodeLimits::default()).unwrap();
        assert_eq!(
            event,
            HubMessage::Invocation {
                invocation_id: None,
                target: "UserPresenceUpdated".to_owned(),
                arguments: vec![Value::Int(4), Value::Nil],
            }
        );
    }

    #[tokio::test]
    async fn malformed_message_closes_the_connection() {
        let mut inbound = vec![b"{\"protocol\":\"messagepack\",\"version\":1}\x1e".to_vec()];
        // A framed payload that is not a valid hub message.
        let mut bad = Vec::new();
        framing::frame(&[0xc0], &mut bad); // nil is not an array
        inbound.push(bad);

        let (transport, hub, sent, _, _, disconnected) = harness(inbound);
        let result = run_connection(
            transport,
            hub,
            "conn-4".to_owned(),
            HubConfig::default(),
            shutdown_rx(),
        )
        .await;
        assert!(matches!(result, Err(HubError::Protocol(_))));
        assert!(*disconnected.lock().unwrap());
        // A close message was sent before terminating.
        let sent = sent.lock().unwrap();
        let close = HubMessage::parse(&sent[1][1..], &DecodeLimits::default()).unwrap();
        assert!(matches!(close, HubMessage::Close { .. }));
    }
}
