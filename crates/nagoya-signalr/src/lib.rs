//! # nagoya-signalr
//!
//! SignalR server infrastructure for the osu!lazer realtime hubs
//! (milestone v0.4.0). Lazer's hub clients speak the SignalR
//! MessagePack hub protocol over WebSockets (primary evidence:
//! ppy/osu @ `88a1332` `HubClientConnector.cs` registers
//! `AddMessagePackProtocol` only; ppy/osu-server-spectator @ `69129dd`
//! `Startup.cs` maps the hubs). This crate implements the server side:
//!
//! - [`negotiate`]: the `POST /signalr/{hub}/negotiate` connection-token
//!   flow (bounded, expiring token store).
//! - [`msgpack`]: a bounded MessagePack value codec — the wire format of
//!   the MessagePack hub protocol. Extension types are rejected (the hubs
//!   never use them); every collection, string and nesting depth is
//!   bounded (project requirements §17).
//! - [`framing`]: the VarInt length-prefixed binary message framing.
//! - [`protocol`]: hub protocol messages (invocation, completion, ping,
//!   close) and the JSON handshake.
//! - [`hub`]: a transport-independent connection driver — hub logic
//!   ([`hub::Hub`]) never sees sockets; gateways adapt their transport
//!   (WebSocket, long polling) to [`hub::Transport`].
//!
//! Keepalive mirrors the ASP.NET Core SignalR defaults: the server sends
//! ping messages every 15 s and disconnects peers silent for longer than
//! 30 s (both configurable via [`hub::HubConfig`]).
//!
//! The crate is domain-agnostic: user identity, presence semantics and
//! hub method contracts live in the gateways (e.g. the lazer gateway's
//! metadata hub), not here (ADR-0001 crate boundaries).

pub mod framing;
pub mod hub;
pub mod msgpack;
pub mod negotiate;
pub mod protocol;

pub use hub::{Hub, HubConfig, HubError, Transport};
pub use msgpack::Value;
pub use protocol::{CompletionResult, HubMessage};
