//! axum WebSocket adapter for the [`nagoya_signalr`] transport port.

use async_trait::async_trait;
use axum::extract::ws::{Message, WebSocket};
use nagoya_signalr::hub::{HubError, Transport};

/// A [`Transport`] over one axum WebSocket.
///
/// Both text and binary socket messages are surfaced as bytes: the
/// SignalR handshake is JSON and some client versions send it as a
/// text frame, while hub protocol messages are binary. Socket-level
/// ping/pong frames are handled by the underlying tungstenite
/// connection and skipped here.
pub struct AxumTransport {
    socket: WebSocket,
}

impl AxumTransport {
    /// Wrap an upgraded axum WebSocket.
    pub fn new(socket: WebSocket) -> Self {
        Self { socket }
    }
}

#[async_trait]
impl Transport for AxumTransport {
    async fn send(&mut self, bytes: &[u8]) -> Result<(), HubError> {
        self.socket
            .send(Message::Binary(bytes.to_vec().into()))
            .await
            .map_err(|err| HubError::Transport(err.to_string()))
    }

    async fn recv(&mut self) -> Result<Option<Vec<u8>>, HubError> {
        loop {
            match self.socket.recv().await {
                Some(Ok(Message::Binary(bytes))) => return Ok(Some(bytes.to_vec())),
                Some(Ok(Message::Text(text))) => {
                    return Ok(Some(text.as_str().as_bytes().to_vec()))
                }
                Some(Ok(Message::Close(_))) | None => return Ok(None),
                Some(Ok(Message::Ping(_))) | Some(Ok(Message::Pong(_))) => continue,
                Some(Err(err)) => return Err(HubError::Transport(err.to_string())),
            }
        }
    }
}
