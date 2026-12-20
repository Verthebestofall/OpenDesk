//! Tauri commands for live sessions: sharing this screen (host) and viewing another
//! computer (viewer). The heavy lifting is in the `opendesk-session` crate.

use opendesk_core::{session::InputEvent, support_code::Code};
use opendesk_media::{capture, codec::EncoderSettings};
use opendesk_session::{
    host::{self, HostEvent, HostHandle, HostOptions},
    input::OsInjector,
    peer::{IceConfig, IceServer},
    signaling::{self, HostSignal},
    viewer::{self, ViewerEvent, ViewerHandle},
};
use serde::Serialize;
use std::{net::UdpSocket, sync::Arc};
use tauri::{
    ipc::{Channel, InvokeResponseBody},
    AppHandle, Emitter, State,
};
use tokio::sync::{mpsc, oneshot, Mutex};

/// Port of the connection server built into the app (used on a local network).
pub const BUILTIN_PORT: u16 = 47800;

#[derive(Default)]
pub struct Remote {
    host: Mutex<Option<HostState>>,
    viewer: Mutex<Option<ViewerHandle>>,
    builtin_server: Mutex<bool>,
}

enum HostState {
    /// Code registered, waiting for someone to enter it.
    Waiting {
        cancel: oneshot::Sender<()>,
    },
    /// Someone entered the code; the user must approve or decline.
    Asking {
        decide: oneshot::Sender<(bool, bool)>,
    },
    Live(HostHandle),
}

type CmdResult<T> = Result<T, String>;

pub fn ice_config(stun: &str) -> IceConfig {
    let urls: Vec<String> = stun
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| s.starts_with("stun:") || s.starts_with("turn:") || s.starts_with("turns:"))
        .collect();
    if urls.is_empty() {
        return IceConfig::default();
    }
    IceConfig {
        servers: vec![IceServer {
            urls,
            username: String::new(),
            credential: String::new(),
        }],
    }
}

/// This computer's address on the local network (no packets are sent: connecting a UDP
/// socket only selects the outgoing interface).
pub fn lan_ip() -> Option<String> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?;
    Some(s.local_addr().ok()?.ip().to_string())
}

/// Starts the built-in connection server once, on all interfaces.
async fn ensure_builtin_server(remote: &Remote) -> CmdResult<()> {
    let mut started = remote.builtin_server.lock().await;
    if *started {
        return Ok(());
    }
    let listener = tokio::net::TcpListener::bind(("0.0.0.0", BUILTIN_PORT))
        .await
        .map_err(|e| {
            format!("could not start the built-in connection server on port {BUILTIN_PORT}: {e}")
        })?;
    tokio::spawn(opendesk_signaling::serve(listener, Default::default()));
    *started = true;
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorDto {
    id: u32,
    name: String,
    width: u32,
    height: u32,
    primary: bool,
}

#[tauri::command]
pub fn list_monitors() -> CmdResult<Vec<MonitorDto>> {
    Ok(capture::monitors()
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|m| MonitorDto {
            id: m.id,
            name: m.name,
            width: m.width,
            height: m.height,
            primary: m.primary,
        })
        .collect())
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum HostUiEvent {
    Waiting {
        lan_ip: Option<String>,
        builtin: bool,
    },
    Request,
    Connected {
        viewer_name: String,
        view_only: bool,
        verification: String,
    },
    Stats {
        fps: f32,
        bitrate_kbps: u32,
        encode_ms: f32,
        capture_ms: f32,
        rtt_ms: Option<f32>,
    },
    Ended {
        reason: String,
    },
}

fn emit_host(app: &AppHandle, ev: HostUiEvent) {
    let _ = app.emit("host", ev);
}

/// Registers the current support code and waits (in the background) for a viewer.
#[tauri::command]
pub async fn host_start(
    app: AppHandle,
    remote: State<'_, Arc<Remote>>,
    code: String,
    signaling_url: String,
    stun: String,
    host_name: String,
    sync_clipboard: bool,
) -> CmdResult<()> {
    let code = Code::parse(&code).map_err(|e| e.to_string())?;
    let builtin = signaling_url.trim().is_empty();
    let url = if builtin {
        ensure_builtin_server(&remote).await?;
        format!("ws://127.0.0.1:{BUILTIN_PORT}/ws")
    } else {
        signaling_url
    };
    let mut slot = remote.host.lock().await;
    if matches!(*slot, Some(HostState::Live(_))) {
        return Err("a session is already running".into());
    }
    let mut sig = HostSignal::register(&url, &code)
        .await
        .map_err(|e| e.to_string())?;
    let (cancel_tx, cancel_rx) = oneshot::channel();
    *slot = Some(HostState::Waiting { cancel: cancel_tx });
    drop(slot);
    emit_host(
        &app,
        HostUiEvent::Waiting {
            lan_ip: lan_ip(),
            builtin,
        },
    );
    let remote = remote.inner().clone();
    let ice = ice_config(&stun);
    tokio::spawn(async move {
        let fail = |app: &AppHandle, reason: String| emit_host(app, HostUiEvent::Ended { reason });
        tokio::select! {
            r = sig.wait_for_request() => {
                if let Err(e) = r { *remote.host.lock().await = None; return fail(&app, e.to_string()); }
            }
            _ = cancel_rx => { sig.cancel().await; return; }
        }
        let (dtx, drx) = oneshot::channel();
        *remote.host.lock().await = Some(HostState::Asking { decide: dtx });
        emit_host(&app, HostUiEvent::Request);
        let (approved, allow_control) = drx.await.unwrap_or((false, false));
        let pending = match sig.decide(approved, &ice).await {
            Ok(Some(p)) => p,
            Ok(None) => {
                *remote.host.lock().await = None;
                return fail(&app, "You declined the request".into());
            }
            Err(e) => {
                *remote.host.lock().await = None;
                return fail(&app, e.to_string());
            }
        };
        let peer = match pending.connected().await {
            Ok(p) => p,
            Err(e) => {
                *remote.host.lock().await = None;
                return fail(&app, e.to_string());
            }
        };
        let verification = peer.verification_code().to_string();
        let monitors = capture::monitors().unwrap_or_default();
        let Some(first) = monitors.first().map(|m| m.id) else {
            *remote.host.lock().await = None;
            return fail(&app, "no screen to share".into());
        };
        let injector: Box<dyn opendesk_session::input::Injector> = match OsInjector::new() {
            Ok(i) => Box::new(i),
            Err(e) => {
                *remote.host.lock().await = None;
                return fail(&app, format!("cannot control input: {e}"));
            }
        };
        let (etx, mut erx) = mpsc::unbounded_channel();
        let handle = host::start(
            peer,
            HostOptions {
                host_name,
                monitor: first,
                view_only: !allow_control,
                encoder: EncoderSettings::default(),
                monitors,
            },
            injector,
            host::os_capturer(),
            etx,
        );
        *remote.host.lock().await = Some(HostState::Live(handle.clone()));
        let clip = sync_clipboard.then(|| {
            let h = handle.clone();
            let rt = tokio::runtime::Handle::current();
            ClipboardSync::start(move |text| {
                let h = h.clone();
                rt.spawn(async move { h.send_clipboard(text).await });
            })
        });
        while let Some(ev) = erx.recv().await {
            match ev {
                HostEvent::ViewerHello { name } => emit_host(
                    &app,
                    HostUiEvent::Connected {
                        viewer_name: name,
                        view_only: !allow_control,
                        verification: verification.clone(),
                    },
                ),
                HostEvent::Stats {
                    fps,
                    bitrate_kbps,
                    encode_ms,
                    capture_ms,
                    rtt_ms,
                } => emit_host(
                    &app,
                    HostUiEvent::Stats {
                        fps,
                        bitrate_kbps,
                        encode_ms,
                        capture_ms,
                        rtt_ms,
                    },
                ),
                HostEvent::Clipboard { text } => {
                    if let Some(c) = &clip { c.receive(text) }
                }
                HostEvent::Ended { reason } => {
                    *remote.host.lock().await = None;
                    emit_host(&app, HostUiEvent::Ended { reason });
                    break;
                }
            }
        }
    });
    Ok(())
}

#[tauri::command]
pub async fn host_decide(
    remote: State<'_, Arc<Remote>>,
    approved: bool,
    allow_control: bool,
) -> CmdResult<()> {
    let mut slot = remote.host.lock().await;
    match slot.take() {
        Some(HostState::Asking { decide }) => {
            let _ = decide.send((approved, allow_control));
            Ok(())
        }
        other => {
            *slot = other;
            Err("no connection request is waiting".into())
        }
    }
}

#[tauri::command]
pub async fn host_set_view_only(remote: State<'_, Arc<Remote>>, view_only: bool) -> CmdResult<()> {
    match &*remote.host.lock().await {
        Some(HostState::Live(h)) => {
            h.set_view_only(view_only);
            Ok(())
        }
        _ => Err("no session is running".into()),
    }
}

/// Stops waiting, declines, or ends the live session, whichever applies.
#[tauri::command]
pub async fn host_stop(remote: State<'_, Arc<Remote>>) -> CmdResult<()> {
    let state = remote.host.lock().await.take();
    match state {
        Some(HostState::Waiting { cancel }) => {
            let _ = cancel.send(());
        }
        Some(HostState::Asking { decide }) => {
            let _ = decide.send((false, false));
        }
        Some(HostState::Live(h)) => h.stop("The other person ended the session").await,
        None => {}
    }
    Ok(())
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ViewerUiEvent {
    Waiting,
    Connected { verification: String },
    HostInfo {
        host_name: String,
        monitors: Vec<opendesk_core::session::Monitor>,
        active_monitor: u32,
        view_only: bool,
    },
    Stats {
        fps: f32,
        bitrate_kbps: u32,
        encode_ms: f32,
        capture_ms: f32,
        width: u32,
        height: u32,
        rtt_ms: Option<f32>,
        frames_dropped: u64,
    },
    Ended {
        reason: String,
    },
}

/// Connects to another computer. Frames arrive on `frames` as raw bytes:
/// `[flags u8][host timestamp µs, u64 BE][H.264 access unit]`, flags bit 0 = keyframe.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn viewer_connect(
    remote: State<'_, Arc<Remote>>,
    code: String,
    address: String,
    signaling_url: String,
    stun: String,
    viewer_name: String,
    sync_clipboard: bool,
    events: Channel<ViewerUiEvent>,
    frames: Channel<InvokeResponseBody>,
) -> CmdResult<()> {
    let code = Code::parse(&code).map_err(|e| e.to_string())?;
    let address = address.trim();
    let url = if !address.is_empty() {
        // A computer on this network running the built-in server.
        if address.contains("://") {
            address.to_string()
        } else {
            format!("ws://{address}:{BUILTIN_PORT}/ws")
        }
    } else if signaling_url.trim().is_empty() {
        return Err("Enter the other computer's address (shown under its code)".into());
    } else {
        signaling_url
    };
    let ice = ice_config(&stun);
    let ev = events.clone();
    let peer = signaling::join(&url, &code, &ice, move || {
        let _ = ev.send(ViewerUiEvent::Waiting);
    })
    .await
    .map_err(|e| e.to_string())?;
    let _ = events.send(ViewerUiEvent::Connected { verification: peer.verification_code().to_string() });
    let (tx, mut rx) = mpsc::unbounded_channel();
    let handle = viewer::start(peer, viewer_name, tx);
    *remote.viewer.lock().await = Some(handle.clone());
    let clip = sync_clipboard.then(|| {
        let rt = tokio::runtime::Handle::current();
        ClipboardSync::start(move |text| {
            let h = handle.clone();
            rt.spawn(async move { h.send_clipboard(text).await });
        })
    });
    let remote = remote.inner().clone();
    tokio::spawn(async move {
        while let Some(ev) = rx.recv().await {
            match ev {
                ViewerEvent::Frame {
                    data,
                    keyframe,
                    host_timestamp_us,
                    ..
                } => {
                    let mut buf = Vec::with_capacity(data.len() + 9);
                    buf.push(keyframe as u8);
                    buf.extend_from_slice(&host_timestamp_us.to_be_bytes());
                    buf.extend_from_slice(&data);
                    if frames.send(InvokeResponseBody::Raw(buf)).is_err() {
                        break;
                    }
                }
                ViewerEvent::HostInfo {
                    host_name,
                    monitors,
                    active_monitor,
                    view_only,
                } => {
                    let _ = events.send(ViewerUiEvent::HostInfo {
                        host_name,
                        monitors,
                        active_monitor,
                        view_only,
                    });
                }
                ViewerEvent::Stats {
                    fps,
                    bitrate_kbps,
                    encode_ms,
                    capture_ms,
                    width,
                    height,
                    rtt_ms,
                    frames_dropped,
                } => {
                    let _ = events.send(ViewerUiEvent::Stats {
                        fps,
                        bitrate_kbps,
                        encode_ms,
                        capture_ms,
                        width,
                        height,
                        rtt_ms,
                        frames_dropped,
                    });
                }
                ViewerEvent::Clipboard { text } => {
                    if let Some(c) = &clip { c.receive(text) }
                }
                ViewerEvent::Ended { reason } => {
                    let _ = events.send(ViewerUiEvent::Ended { reason });
                    break;
                }
            }
        }
        *remote.viewer.lock().await = None;
    });
    Ok(())
}

async fn viewer(remote: &Remote) -> CmdResult<ViewerHandle> {
    remote
        .viewer
        .lock()
        .await
        .clone()
        .ok_or_else(|| "not connected".into())
}

#[tauri::command]
pub async fn viewer_input(remote: State<'_, Arc<Remote>>, event: InputEvent) -> CmdResult<()> {
    viewer(&remote).await?.send_input(event).await;
    Ok(())
}

#[tauri::command]
pub async fn viewer_select_monitor(remote: State<'_, Arc<Remote>>, id: u32) -> CmdResult<()> {
    viewer(&remote).await?.select_monitor(id).await;
    Ok(())
}

#[tauri::command]
pub async fn viewer_quality(
    remote: State<'_, Arc<Remote>>,
    bitrate_kbps: u32,
    max_fps: u32,
) -> CmdResult<()> {
    viewer(&remote)
        .await?
        .set_quality(bitrate_kbps, max_fps)
        .await;
    Ok(())
}

#[tauri::command]
pub async fn viewer_request_keyframe(remote: State<'_, Arc<Remote>>) -> CmdResult<()> {
    viewer(&remote).await?.request_keyframe().await;
    Ok(())
}

#[tauri::command]
pub async fn viewer_disconnect(remote: State<'_, Arc<Remote>>) -> CmdResult<()> {
    if let Some(v) = remote.viewer.lock().await.take() {
        v.disconnect().await;
    }
    Ok(())
}

/// Two-way clipboard text sync for a live session, on its own thread (clipboard APIs
/// are not Send on every platform). Polls twice a second; text we just received is not
/// echoed back.
pub struct ClipboardSync {
    incoming: std::sync::mpsc::Sender<String>,
}

impl ClipboardSync {
    pub fn start(outgoing: impl Fn(String) + Send + 'static) -> ClipboardSync {
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        std::thread::Builder::new()
            .name("opendesk-clipboard".into())
            .spawn(move || {
                let Ok(mut cb) = arboard::Clipboard::new() else { return };
                let mut last = cb.get_text().unwrap_or_default();
                loop {
                    match rx.recv_timeout(std::time::Duration::from_millis(500)) {
                        Ok(text) => {
                            if cb.set_text(text.clone()).is_ok() {
                                last = text;
                            }
                        }
                        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                            if let Ok(now) = cb.get_text() {
                                if now != last && now.len() <= opendesk_core::session::MAX_CLIPBOARD_BYTES {
                                    last = now.clone();
                                    outgoing(now);
                                }
                            }
                        }
                    }
                }
            })
            .ok();
        ClipboardSync { incoming: tx }
    }

    pub fn receive(&self, text: String) {
        if text.len() <= opendesk_core::session::MAX_CLIPBOARD_BYTES {
            let _ = self.incoming.send(text);
        }
    }
}
