//! Client for the OpenDesk signaling server: introduces host and viewer by support
//! code, carries the host's approval, then relays the WebRTC offer and answer. After
//! that the peers talk directly and this connection is closed.

use crate::peer::{IceConfig, Peer, PeerError, PendingAnswer, PendingOffer, SignalPayload};
use futures_util::{SinkExt, StreamExt};
use opendesk_core::{
    protocol::{ClientMessage, ServerMessage, PROTOCOL_VERSION},
    support_code::Code,
};
use std::time::Duration;
use tokio::net::TcpStream;
use tokio_tungstenite::{connect_async, tungstenite::Message, MaybeTlsStream, WebSocketStream};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

#[derive(Debug, thiserror::Error)]
pub enum SignalError {
    #[error("could not reach the connection server at {url}: {reason}")]
    Unreachable { url: String, reason: String },
    #[error("that code doesn't exist or has expired")]
    UnknownCode,
    #[error("the other person declined the connection")]
    Rejected,
    #[error("too many wrong codes. Wait a few minutes and try again")]
    RateLimited,
    #[error("someone is already connected with that code")]
    SessionFull,
    #[error("the code expired")]
    Expired,
    #[error("the other computer left")]
    PeerLeft,
    #[error("connection server error: {0}")]
    Server(String),
    #[error(transparent)]
    Peer(#[from] PeerError),
}

struct Conn {
    ws: Ws,
}

impl Conn {
    async fn open(url: &str) -> Result<Conn, SignalError> {
        // wss:// uses rustls with the ring backend (the same crypto library WebRTC uses).
        // (ring lacks post-quantum key exchange, hence the deprecation; fine for signaling,
        // which carries no media and whose peers verify each other's keys end to end.)
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let fut = connect_async(url);
        let (ws, _) = tokio::time::timeout(Duration::from_secs(10), fut)
            .await
            .map_err(|_| SignalError::Unreachable {
                url: url.into(),
                reason: "timed out".into(),
            })?
            .map_err(|e| SignalError::Unreachable {
                url: url.into(),
                reason: e.to_string(),
            })?;
        Ok(Conn { ws })
    }

    async fn send(&mut self, m: &ClientMessage) -> Result<(), SignalError> {
        let text = serde_json::to_string(m).expect("serializes");
        self.ws
            .send(Message::Text(text.into()))
            .await
            .map_err(|e| SignalError::Server(e.to_string()))
    }

    async fn recv(&mut self) -> Result<ServerMessage, SignalError> {
        loop {
            match self.ws.next().await {
                None => return Err(SignalError::Server("connection closed".into())),
                Some(Err(e)) => return Err(SignalError::Server(e.to_string())),
                Some(Ok(Message::Text(t))) => {
                    let m: ServerMessage =
                        serde_json::from_str(&t).map_err(|e| SignalError::Server(e.to_string()))?;
                    return match m {
                        ServerMessage::Error { code, message } => Err(map_error(code, message)),
                        ServerMessage::PeerLeft => Err(SignalError::PeerLeft),
                        other => Ok(other),
                    };
                }
                Some(Ok(Message::Close(_))) => return Err(SignalError::Expired),
                Some(Ok(_)) => continue,
            }
        }
    }

    async fn signal(&mut self) -> Result<SignalPayload, SignalError> {
        loop {
            if let ServerMessage::Signal { payload } = self.recv().await? {
                return serde_json::from_value(payload)
                    .map_err(|e| SignalError::Server(e.to_string()));
            }
        }
    }

    async fn close(mut self) {
        let _ = self.send(&ClientMessage::Leave).await;
        let _ = self.ws.close(None).await;
    }
}

fn map_error(code: opendesk_core::protocol::ErrorCode, message: String) -> SignalError {
    use opendesk_core::protocol::ErrorCode as E;
    match code {
        E::UnknownCode => SignalError::UnknownCode,
        E::RateLimited => SignalError::RateLimited,
        E::SessionFull => SignalError::SessionFull,
        _ => SignalError::Server(message),
    }
}

/// Host side: a support code registered with the server, waiting for a viewer.
pub struct HostSignal {
    conn: Conn,
}

impl HostSignal {
    pub async fn register(url: &str, code: &Code) -> Result<HostSignal, SignalError> {
        let mut conn = Conn::open(url).await?;
        conn.send(&ClientMessage::Host {
            version: PROTOCOL_VERSION,
            code: code.clone(),
        })
        .await?;
        match conn.recv().await? {
            ServerMessage::Hosting { .. } => Ok(HostSignal { conn }),
            other => Err(SignalError::Server(format!("unexpected reply {other:?}"))),
        }
    }

    /// Waits until someone enters the code. The host must then call [`Self::decide`].
    pub async fn wait_for_request(&mut self) -> Result<(), SignalError> {
        loop {
            if let ServerMessage::JoinRequest = self.conn.recv().await? {
                return Ok(());
            }
        }
    }

    /// Approve or decline. On approval, completes the WebRTC handshake.
    pub async fn decide(
        mut self,
        approved: bool,
        ice: &IceConfig,
    ) -> Result<Option<PendingAnswer>, SignalError> {
        self.conn
            .send(&ClientMessage::Decision { approved })
            .await?;
        if !approved {
            self.conn.close().await;
            return Ok(None);
        }
        loop {
            if let ServerMessage::Paired = self.conn.recv().await? {
                break;
            }
        }
        let offer = self.conn.signal().await?;
        let (pending, answer) = Peer::answer(ice, offer).await?;
        let payload = serde_json::to_value(&answer).expect("serializes");
        self.conn.send(&ClientMessage::Signal { payload }).await?;
        // The server's job is done; the session runs peer-to-peer from here.
        self.conn.close().await;
        Ok(Some(pending))
    }

    pub async fn cancel(self) {
        self.conn.close().await;
    }
}

/// Viewer side: enter a code, wait for the host to approve, connect.
pub async fn join(
    url: &str,
    code: &Code,
    ice: &IceConfig,
    on_waiting: impl FnOnce(),
) -> Result<Peer, SignalError> {
    let mut conn = Conn::open(url).await?;
    conn.send(&ClientMessage::Join {
        version: PROTOCOL_VERSION,
        code: code.clone(),
    })
    .await?;
    loop {
        match conn.recv().await? {
            ServerMessage::AwaitingApproval => break,
            ServerMessage::Rejected => return Err(SignalError::Rejected),
            _ => {}
        }
    }
    on_waiting();
    loop {
        match conn.recv().await? {
            ServerMessage::Paired => break,
            ServerMessage::Rejected => return Err(SignalError::Rejected),
            _ => {}
        }
    }
    let (pending, offer) = PendingOffer::new(ice).await?;
    conn.send(&ClientMessage::Signal {
        payload: serde_json::to_value(&offer).expect("serializes"),
    })
    .await?;
    let answer = conn.signal().await?;
    conn.close().await;
    Ok(pending.accept(answer).await?)
}
