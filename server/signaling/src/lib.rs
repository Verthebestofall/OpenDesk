//! OpenDesk Remote signaling server.
//!
//! Introduces a host and a client that share a support code, relays the
//! host's approval decision, and forwards opaque WebRTC signaling payloads
//! between them. It never sees screen contents or input: those travel over
//! the peers' end-to-end encrypted WebRTC connection.

use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        ConnectInfo, State,
    },
    response::IntoResponse,
    routing::get,
    Router,
};
use futures_util::{SinkExt, StreamExt};
use opendesk_core::{
    protocol::{ClientMessage, ErrorCode, ServerMessage, MAX_MESSAGE_BYTES, PROTOCOL_VERSION},
    ratelimit::{AttemptLimiter, LimiterConfig},
    support_code::Code,
};
use std::{
    collections::HashMap,
    net::{IpAddr, SocketAddr},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use tokio::sync::mpsc;

#[derive(Debug, Clone)]
pub struct Config {
    /// How long a hosted code waits for a client before it expires.
    pub code_ttl: Duration,
    /// Brute-force limits for failed joins, per IP address.
    pub join_limits: LimiterConfig,
    /// How often expired sessions and stale limiter entries are swept.
    pub sweep_interval: Duration,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            code_ttl: opendesk_core::support_code::DEFAULT_TTL,
            join_limits: LimiterConfig::default(),
            sweep_interval: Duration::from_secs(30),
        }
    }
}

type Tx = mpsc::UnboundedSender<ServerMessage>;
type ConnId = u64;

struct Session {
    host: (ConnId, Tx),
    client: Option<(ConnId, Tx)>,
    paired: bool,
    expires_at: Instant,
}

struct Inner {
    sessions: HashMap<Code, Session>,
    limiter: AttemptLimiter<IpAddr>,
}

#[derive(Clone)]
pub struct AppState {
    cfg: Arc<Config>,
    inner: Arc<Mutex<Inner>>,
    next_id: Arc<AtomicU64>,
}

impl AppState {
    pub fn new(cfg: Config) -> Self {
        AppState {
            inner: Arc::new(Mutex::new(Inner {
                sessions: HashMap::new(),
                limiter: AttemptLimiter::new(cfg.join_limits),
            })),
            cfg: Arc::new(cfg),
            next_id: Arc::new(AtomicU64::new(1)),
        }
    }

    /// Number of live sessions (for tests and metrics).
    pub fn session_count(&self) -> usize {
        self.inner.lock().unwrap().sessions.len()
    }

    fn sweep(&self) {
        let now = Instant::now();
        let mut inner = self.inner.lock().unwrap();
        inner.sessions.retain(|_, s| {
            let keep = s.paired || s.expires_at > now;
            if !keep {
                let _ = s.host.1.send(ServerMessage::Error {
                    code: ErrorCode::UnknownCode,
                    message: "support code expired".into(),
                });
                if let Some((_, c)) = &s.client {
                    let _ = c.send(ServerMessage::PeerLeft);
                }
            }
            keep
        });
        inner.limiter.prune(now);
    }
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/healthz", get(|| async { "ok" }))
        .route("/ws", get(ws_handler))
        .with_state(state)
}

/// Serves until the listener fails. Spawns the expiry sweeper.
pub async fn serve(listener: tokio::net::TcpListener, cfg: Config) {
    let state = AppState::new(cfg);
    let sweeper = state.clone();
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(sweeper.cfg.sweep_interval);
        loop {
            tick.tick().await;
            sweeper.sweep();
        }
    });
    axum::serve(
        listener,
        router(state).into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await
    .expect("server error");
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    State(state): State<AppState>,
) -> impl IntoResponse {
    ws.max_message_size(MAX_MESSAGE_BYTES)
        .max_frame_size(MAX_MESSAGE_BYTES)
        .on_upgrade(move |socket| handle_socket(socket, addr.ip(), state))
}

#[derive(Clone)]
enum Role {
    None,
    Host(Code),
    Client(Code),
}

async fn handle_socket(socket: WebSocket, ip: IpAddr, state: AppState) {
    let id = state.next_id.fetch_add(1, Ordering::Relaxed);
    let (mut sink, mut stream) = socket.split();
    let (tx, mut rx) = mpsc::unbounded_channel::<ServerMessage>();

    let writer = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            let text = serde_json::to_string(&msg).expect("serializable");
            if sink.send(Message::Text(text.into())).await.is_err() {
                break;
            }
        }
    });

    let mut role = Role::None;
    while let Some(Ok(msg)) = stream.next().await {
        let text = match msg {
            Message::Text(t) => t,
            Message::Close(_) => break,
            _ => continue,
        };
        match serde_json::from_str::<ClientMessage>(text.as_str()) {
            Ok(m) => handle_message(&state, id, ip, &tx, &mut role, m),
            Err(e) => send_err(&tx, ErrorCode::BadMessage, &e.to_string()),
        }
    }

    leave(&state, id, &mut role);
    drop(tx);
    let _ = writer.await;
}

fn send_err(tx: &Tx, code: ErrorCode, message: &str) {
    let _ = tx.send(ServerMessage::Error {
        code,
        message: message.into(),
    });
}

fn handle_message(
    state: &AppState,
    id: ConnId,
    ip: IpAddr,
    tx: &Tx,
    role: &mut Role,
    msg: ClientMessage,
) {
    let now = Instant::now();
    match msg {
        ClientMessage::Host { version, code } => {
            if version != PROTOCOL_VERSION {
                return send_err(
                    tx,
                    ErrorCode::UnsupportedVersion,
                    "unsupported protocol version",
                );
            }
            if !matches!(role, Role::None) {
                return send_err(tx, ErrorCode::BadMessage, "already in a session");
            }
            let mut inner = state.inner.lock().unwrap();
            if inner.sessions.contains_key(&code) {
                return send_err(tx, ErrorCode::CodeInUse, "code already in use");
            }
            inner.sessions.insert(
                code.clone(),
                Session {
                    host: (id, tx.clone()),
                    client: None,
                    paired: false,
                    expires_at: now + state.cfg.code_ttl,
                },
            );
            *role = Role::Host(code);
            let _ = tx.send(ServerMessage::Hosting {
                expires_in_secs: state.cfg.code_ttl.as_secs(),
            });
        }

        ClientMessage::Join { version, code } => {
            if version != PROTOCOL_VERSION {
                return send_err(
                    tx,
                    ErrorCode::UnsupportedVersion,
                    "unsupported protocol version",
                );
            }
            if !matches!(role, Role::None) {
                return send_err(tx, ErrorCode::BadMessage, "already in a session");
            }
            let mut inner = state.inner.lock().unwrap();
            if let Err(wait) = inner.limiter.check(&ip, now) {
                return send_err(
                    tx,
                    ErrorCode::RateLimited,
                    &format!(
                        "too many failed attempts; retry in {}s",
                        wait.as_secs().max(1)
                    ),
                );
            }
            let valid = inner
                .sessions
                .get(&code)
                .is_some_and(|s| s.expires_at > now || s.paired);
            if !valid {
                inner.limiter.record_failure(&ip, now);
                return send_err(tx, ErrorCode::UnknownCode, "unknown or expired code");
            }
            let session = inner.sessions.get_mut(&code).expect("checked");
            if session.client.is_some() {
                return send_err(tx, ErrorCode::SessionFull, "session already has a client");
            }
            session.client = Some((id, tx.clone()));
            let _ = session.host.1.send(ServerMessage::JoinRequest);
            let _ = tx.send(ServerMessage::AwaitingApproval);
            *role = Role::Client(code);
        }

        ClientMessage::Decision { approved } => {
            let Role::Host(code) = role.clone() else {
                return send_err(tx, ErrorCode::BadMessage, "only the host decides");
            };
            let mut inner = state.inner.lock().unwrap();
            let Some(session) = inner.sessions.get_mut(&code) else {
                return;
            };
            let Some((_, client_tx)) = session.client.clone() else {
                return send_err(tx, ErrorCode::BadMessage, "no pending request");
            };
            if session.paired {
                return send_err(tx, ErrorCode::BadMessage, "already paired");
            }
            if approved {
                session.paired = true;
                let _ = client_tx.send(ServerMessage::Paired);
                let _ = tx.send(ServerMessage::Paired);
                // The code worked; the client's IP has proven nothing bad.
            } else {
                session.client = None;
                let _ = client_tx.send(ServerMessage::Rejected);
            }
        }

        ClientMessage::Signal { payload } => {
            let code = match role {
                Role::Host(c) | Role::Client(c) => c.clone(),
                Role::None => return send_err(tx, ErrorCode::NotPaired, "not in a session"),
            };
            let inner = state.inner.lock().unwrap();
            let Some(session) = inner.sessions.get(&code) else {
                return send_err(tx, ErrorCode::NotPaired, "session ended");
            };
            if !session.paired {
                return send_err(tx, ErrorCode::NotPaired, "host has not approved yet");
            }
            let peer = if session.host.0 == id {
                session.client.as_ref().map(|c| &c.1)
            } else {
                Some(&session.host.1)
            };
            if let Some(p) = peer {
                let _ = p.send(ServerMessage::Signal { payload });
            }
        }

        ClientMessage::Leave => leave(state, id, role),
    }
}

fn leave(state: &AppState, id: ConnId, role: &mut Role) {
    let mut inner = state.inner.lock().unwrap();
    match std::mem::replace(role, Role::None) {
        Role::None => {}
        Role::Host(code) => {
            if let Some(s) = inner.sessions.remove(&code) {
                if let Some((_, c)) = s.client {
                    let _ = c.send(ServerMessage::PeerLeft);
                }
            }
        }
        Role::Client(code) => {
            let remove = match inner.sessions.get_mut(&code) {
                Some(s) if s.client.as_ref().is_some_and(|c| c.0 == id) => {
                    let _ = s.host.1.send(ServerMessage::PeerLeft);
                    s.client = None;
                    // Single use: once a session was paired, the code is spent.
                    s.paired
                }
                _ => false,
            };
            if remove {
                inner.sessions.remove(&code);
            }
        }
    }
}
