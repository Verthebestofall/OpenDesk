//! Tauri commands for live sessions: sharing this screen (host) and viewing another
//! computer (viewer). The heavy lifting is in the `opendesk-session` crate.

use crate::{
    history::{now_ms, Entry},
    settings::Settings,
    AppState,
};
use opendesk_core::{
    ratelimit::{AttemptLimiter, LimiterConfig},
    session::InputEvent,
    support_code::Code,
    unattended::{self, UnattendedPolicy},
};
use opendesk_media::{capture, codec::EncoderSettings};
use opendesk_session::{
    auth,
    host::{self, HostEvent, HostHandle, HostOptions},
    input::OsInjector,
    peer::{IceConfig, IceServer, Peer},
    signaling::{self, HostSignal},
    viewer::{self, ViewerEvent, ViewerHandle},
};
use serde::Serialize;
use std::{
    net::UdpSocket,
    sync::Arc,
    time::{Duration, Instant},
};
use tauri::{
    ipc::{Channel, InvokeResponseBody},
    AppHandle, Emitter, Manager, State,
};
use tokio::sync::{mpsc, oneshot, Mutex};

/// Port of the connection server built into the app (used on a local network).
pub const BUILTIN_PORT: u16 = 47800;

/// Unattended registrations are renewed before the server's 5-minute code lifetime.
const RENEW_EVERY: Duration = Duration::from_secs(240);

pub struct Remote {
    /// The support-code flow before it goes live.
    pending: Mutex<Option<Pending>>,
    /// The session sharing this screen, however it started. At most one.
    live: Mutex<Option<LiveHost>>,
    viewer: Mutex<Option<ViewerHandle>>,
    builtin_server: Mutex<bool>,
    /// This device's certificate (PEM): a stable fingerprint for trusted devices.
    identity: Option<String>,
    unattended_stop: Mutex<Option<oneshot::Sender<()>>>,
    unattended_status: std::sync::Mutex<UnattendedStatus>,
    /// Wrong-PIN lockout, per device fingerprint and globally.
    limiter: std::sync::Mutex<AttemptLimiter<String>>,
}

enum Pending {
    /// Code registered, waiting for someone to enter it.
    Waiting { cancel: oneshot::Sender<()> },
    /// Someone entered the code; the user must approve or decline.
    Asking {
        decide: oneshot::Sender<(bool, bool)>,
    },
}

#[derive(Clone)]
struct LiveHost {
    handle: HostHandle,
    fingerprint: String,
    viewer_name: Arc<std::sync::Mutex<String>>,
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnattendedStatus {
    pub listening: bool,
    pub error: Option<String>,
}

type CmdResult<T> = Result<T, String>;

impl Remote {
    pub fn new(identity: Option<String>) -> Self {
        Remote {
            pending: Mutex::new(None),
            live: Mutex::new(None),
            viewer: Mutex::new(None),
            builtin_server: Mutex::new(false),
            identity,
            unattended_stop: Mutex::new(None),
            unattended_status: Default::default(),
            limiter: std::sync::Mutex::new(AttemptLimiter::new(LimiterConfig::default())),
        }
    }

    pub fn ice_config(&self, stun: &str) -> IceConfig {
        let urls: Vec<String> = stun
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| s.starts_with("stun:") || s.starts_with("turn:") || s.starts_with("turns:"))
            .collect();
        let servers = if urls.is_empty() {
            Vec::new()
        } else {
            vec![IceServer {
                urls,
                username: String::new(),
                credential: String::new(),
            }]
        };
        IceConfig {
            servers,
            identity_pem: self.identity.clone(),
        }
    }

    /// Fingerprint and name of the viewer of the live session.
    pub async fn live_viewer(&self) -> Option<(String, String)> {
        let live = self.live.lock().await;
        live.as_ref()
            .map(|l| (l.fingerprint.clone(), l.viewer_name.lock().unwrap().clone()))
    }

    pub fn unattended_status(&self) -> UnattendedStatus {
        self.unattended_status.lock().unwrap().clone()
    }
}

fn app_settings(app: &AppHandle) -> Settings {
    app.state::<AppState>().settings.lock().unwrap().clone()
}

fn record(app: &AppHandle, e: Entry) {
    app.state::<AppState>().history.add(e);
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
        /// Started with a trusted device and PIN rather than a support code.
        unattended: bool,
        /// The viewer is already a trusted device.
        trusted: bool,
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

/// Brings the window forward: a session on this computer is never hidden.
fn show_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// Runs a connected host session until it ends: screen, input, clipboard, the red
/// sharing bar, and a history entry. Used by both support codes and unattended access.
async fn run_host_session(
    app: AppHandle,
    remote: Arc<Remote>,
    peer: Peer,
    allow_control: bool,
    unattended: bool,
) {
    let s = app_settings(&app);
    let fingerprint = peer.remote_fingerprint().to_ascii_lowercase();
    let verification = peer.verification_code().to_string();
    let trusted = s
        .trusted_devices
        .iter()
        .any(|t| t.fingerprint == fingerprint);
    let kind = if unattended { "unattended" } else { "support" };
    let fail = |reason: String| {
        record(
            &app,
            Entry {
                started_ms: now_ms(),
                duration_secs: 0,
                direction: "incoming".into(),
                kind: kind.into(),
                peer_name: String::new(),
                ended: reason.clone(),
            },
        );
        emit_host(&app, HostUiEvent::Ended { reason });
    };
    let monitors = capture::monitors().unwrap_or_default();
    let Some(first) = monitors
        .iter()
        .find(|m| m.primary)
        .or(monitors.first())
        .map(|m| m.id)
    else {
        peer.close().await;
        return fail("no screen to share".into());
    };
    let injector: Box<dyn opendesk_session::input::Injector> = match OsInjector::new() {
        Ok(i) => Box::new(i),
        Err(e) => {
            peer.close().await;
            return fail(format!("cannot control input: {e}"));
        }
    };
    let mut live = remote.live.lock().await;
    if live.is_some() {
        drop(live);
        peer.close().await;
        return fail("another session is already running".into());
    }
    let access_code = (s.unattended_enabled && s.pin_hash.is_some()).then(|| {
        unattended::access_code(s.device_id.as_str())
            .as_str()
            .to_string()
    });
    let (etx, mut erx) = mpsc::unbounded_channel();
    let handle = host::start(
        peer,
        HostOptions {
            host_name: s.device_name.clone(),
            monitor: first,
            view_only: !allow_control,
            encoder: EncoderSettings::default(),
            monitors,
            access_code,
        },
        injector,
        host::os_capturer(),
        etx,
    );
    let viewer_name = Arc::new(std::sync::Mutex::new(String::new()));
    *live = Some(LiveHost {
        handle: handle.clone(),
        fingerprint,
        viewer_name: viewer_name.clone(),
    });
    drop(live);
    show_window(&app);
    let clip = s.sync_clipboard.then(|| {
        let h = handle.clone();
        let rt = tokio::runtime::Handle::current();
        ClipboardSync::start(move |text| {
            let h = h.clone();
            rt.spawn(async move { h.send_clipboard(text).await });
        })
    });
    let started_ms = now_ms();
    let started = Instant::now();
    let mut ended = String::from("ended");
    while let Some(ev) = erx.recv().await {
        match ev {
            HostEvent::ViewerHello { name } => {
                *viewer_name.lock().unwrap() = name.clone();
                emit_host(
                    &app,
                    HostUiEvent::Connected {
                        viewer_name: name,
                        view_only: handle.view_only(),
                        verification: verification.clone(),
                        unattended,
                        trusted,
                    },
                )
            }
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
                if let Some(c) = &clip {
                    c.receive(text)
                }
            }
            HostEvent::Ended { reason } => {
                ended = reason;
                break;
            }
        }
    }
    *remote.live.lock().await = None;
    record(
        &app,
        Entry {
            started_ms,
            duration_secs: started.elapsed().as_secs(),
            direction: "incoming".into(),
            kind: kind.into(),
            peer_name: viewer_name.lock().unwrap().clone(),
            ended: ended.clone(),
        },
    );
    emit_host(&app, HostUiEvent::Ended { reason: ended });
}

/// Registers the current support code and waits (in the background) for a viewer.
#[tauri::command]
pub async fn host_start(
    app: AppHandle,
    remote: State<'_, Arc<Remote>>,
    code: String,
) -> CmdResult<()> {
    let code = Code::parse(&code).map_err(|e| e.to_string())?;
    let s = app_settings(&app);
    let builtin = s.signaling_url.trim().is_empty();
    let url = if builtin {
        ensure_builtin_server(&remote).await?;
        format!("ws://127.0.0.1:{BUILTIN_PORT}/ws")
    } else {
        s.signaling_url.clone()
    };
    if remote.live.lock().await.is_some() {
        return Err("a session is already running".into());
    }
    let mut slot = remote.pending.lock().await;
    if let Some(Pending::Waiting { cancel }) = slot.take() {
        let _ = cancel.send(());
    }
    let mut sig = HostSignal::register(&url, &code)
        .await
        .map_err(|e| e.to_string())?;
    let (cancel_tx, cancel_rx) = oneshot::channel();
    *slot = Some(Pending::Waiting { cancel: cancel_tx });
    drop(slot);
    emit_host(
        &app,
        HostUiEvent::Waiting {
            lan_ip: lan_ip(),
            builtin,
        },
    );
    let remote = remote.inner().clone();
    let ice = remote.ice_config(&s.ice_servers);
    tokio::spawn(async move {
        let fail = |app: &AppHandle, reason: String| emit_host(app, HostUiEvent::Ended { reason });
        tokio::select! {
            r = sig.wait_for_request() => {
                if let Err(e) = r { *remote.pending.lock().await = None; return fail(&app, e.to_string()); }
            }
            _ = cancel_rx => { sig.cancel().await; return; }
        }
        let (dtx, drx) = oneshot::channel();
        *remote.pending.lock().await = Some(Pending::Asking { decide: dtx });
        show_window(&app);
        emit_host(&app, HostUiEvent::Request);
        let (approved, allow_control) = drx.await.unwrap_or((false, false));
        *remote.pending.lock().await = None;
        let pending = match sig.decide(approved, &ice).await {
            Ok(Some(p)) => p,
            Ok(None) => return fail(&app, "You declined the request".into()),
            Err(e) => return fail(&app, e.to_string()),
        };
        match pending.connected().await {
            Ok(peer) => run_host_session(app, remote, peer, allow_control, false).await,
            Err(e) => fail(&app, e.to_string()),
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
    let mut slot = remote.pending.lock().await;
    match slot.take() {
        Some(Pending::Asking { decide }) => {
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
    match &*remote.live.lock().await {
        Some(l) => {
            l.handle.set_view_only(view_only);
            Ok(())
        }
        None => Err("no session is running".into()),
    }
}

/// Ends the live session if there is one, otherwise stops waiting or declines.
#[tauri::command]
pub async fn host_stop(remote: State<'_, Arc<Remote>>) -> CmdResult<()> {
    let live = remote.live.lock().await.clone();
    if let Some(l) = live {
        l.handle.stop("The other person ended the session").await;
        return Ok(());
    }
    match remote.pending.lock().await.take() {
        Some(Pending::Waiting { cancel }) => {
            let _ = cancel.send(());
        }
        Some(Pending::Asking { decide }) => {
            let _ = decide.send((false, false));
        }
        None => {}
    }
    Ok(())
}

fn set_unattended_status(remote: &Remote, app: &AppHandle, listening: bool, error: Option<String>) {
    let st = UnattendedStatus { listening, error };
    *remote.unattended_status.lock().unwrap() = st.clone();
    let _ = app.emit("unattended", st);
}

/// Starts, restarts or stops listening for unattended connections to match the
/// settings. Call after any setting it depends on changes.
pub async fn refresh_unattended(app: AppHandle) {
    let remote = app.state::<Arc<Remote>>().inner().clone();
    let s = app_settings(&app);
    let mut stop = remote.unattended_stop.lock().await;
    if let Some(tx) = stop.take() {
        let _ = tx.send(());
    }
    if !(s.unattended_enabled && s.pin_hash.is_some()) {
        set_unattended_status(&remote, &app, false, None);
        return;
    }
    let (tx, rx) = oneshot::channel();
    *stop = Some(tx);
    tokio::spawn(unattended_loop(app.clone(), remote.clone(), s, rx));
}

/// Sleeps, or returns true early if told to stop.
async fn wait_or_stop(stop: &mut oneshot::Receiver<()>, d: Duration) -> bool {
    tokio::select! {
        _ = tokio::time::sleep(d) => false,
        _ = stop => true,
    }
}

async fn unattended_loop(
    app: AppHandle,
    remote: Arc<Remote>,
    s: Settings,
    mut stop: oneshot::Receiver<()>,
) {
    let code = unattended::access_code(s.device_id.as_str());
    let builtin = s.signaling_url.trim().is_empty();
    let ice = remote.ice_config(&s.ice_servers);
    let mut retry = Duration::from_secs(1);
    loop {
        let registered = async {
            let url = if builtin {
                ensure_builtin_server(&remote).await?;
                format!("ws://127.0.0.1:{BUILTIN_PORT}/ws")
            } else {
                s.signaling_url.clone()
            };
            HostSignal::register(&url, &code)
                .await
                .map_err(|e| e.to_string())
        }
        .await;
        let mut sig = match registered {
            Ok(sig) => {
                retry = Duration::from_secs(1);
                set_unattended_status(&remote, &app, true, None);
                sig
            }
            Err(e) => {
                set_unattended_status(&remote, &app, false, Some(e));
                if wait_or_stop(&mut stop, retry).await {
                    return;
                }
                retry = (retry * 2).min(Duration::from_secs(60));
                continue;
            }
        };
        tokio::select! {
            r = sig.wait_for_request() => if r.is_err() { continue },
            _ = tokio::time::sleep(RENEW_EVERY) => { sig.cancel().await; continue; }
            _ = &mut stop => {
                sig.cancel().await;
                set_unattended_status(&remote, &app, false, None);
                return;
            }
        }
        let busy = remote.live.lock().await.is_some()
            || matches!(*remote.pending.lock().await, Some(Pending::Asking { .. }));
        if busy {
            let _ = sig.decide(false, &ice).await;
            continue;
        }
        // Connecting is not access: nothing is shared until the PIN and device check pass.
        let Ok(Some(pending)) = sig.decide(true, &ice).await else {
            continue;
        };
        let Ok(mut peer) = pending.connected().await else {
            continue;
        };
        let started_ms = now_ms();
        let check_app = app.clone();
        let check_remote = remote.clone();
        let result = auth::host_auth(&mut peer, move |fp, pin| {
            let s = app_settings(&check_app);
            let policy = UnattendedPolicy {
                enabled: s.unattended_enabled,
                pin_hash: s.pin_hash.as_deref(),
                trusted: &s.trusted_devices,
            };
            let mut limiter = check_remote.limiter.lock().unwrap();
            unattended::authorize(&policy, fp, pin, &mut limiter, Instant::now())
                .map_err(|e| e.to_string())
        })
        .await;
        match result {
            Ok(()) => {
                tokio::spawn(run_host_session(
                    app.clone(),
                    remote.clone(),
                    peer,
                    true,
                    true,
                ));
            }
            Err(e) => {
                let fp = peer.remote_fingerprint().to_ascii_lowercase();
                let name = app_settings(&app)
                    .trusted_devices
                    .iter()
                    .find(|t| t.fingerprint == fp)
                    .map(|t| t.name.clone())
                    .unwrap_or_else(|| "Unknown device".into());
                record(
                    &app,
                    Entry {
                        started_ms,
                        duration_secs: 0,
                        direction: "incoming".into(),
                        kind: "unattended".into(),
                        peer_name: name,
                        ended: format!("refused: {e}"),
                    },
                );
            }
        }
    }
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ViewerUiEvent {
    Waiting,
    Connected {
        verification: String,
        host_fingerprint: String,
    },
    HostInfo {
        host_name: String,
        monitors: Vec<opendesk_core::session::Monitor>,
        active_monitor: u32,
        view_only: bool,
        access_code: Option<String>,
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
///
/// With a `pin`, this is an unattended connection to a saved computer: the other side
/// must present `expect_fingerprint` before the PIN is sent.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn viewer_connect(
    app: AppHandle,
    remote: State<'_, Arc<Remote>>,
    code: String,
    address: String,
    pin: Option<String>,
    expect_fingerprint: Option<String>,
    events: Channel<ViewerUiEvent>,
    frames: Channel<InvokeResponseBody>,
) -> CmdResult<()> {
    let code = Code::parse(&code).map_err(|e| e.to_string())?;
    let s = app_settings(&app);
    let address = address.trim();
    let url = if !address.is_empty() {
        // A computer on this network running the built-in server.
        if address.contains("://") {
            address.to_string()
        } else {
            format!("ws://{address}:{BUILTIN_PORT}/ws")
        }
    } else if s.signaling_url.trim().is_empty() {
        return Err("Enter the other computer's address (shown under its code)".into());
    } else {
        s.signaling_url.clone()
    };
    if remote.viewer.lock().await.is_some() {
        return Err("you are already connected to a computer".into());
    }
    let ice = remote.ice_config(&s.ice_servers);
    let ev = events.clone();
    let mut peer = signaling::join(&url, &code, &ice, move || {
        let _ = ev.send(ViewerUiEvent::Waiting);
    })
    .await
    .map_err(|e| e.to_string())?;
    let host_fingerprint = peer.remote_fingerprint().to_ascii_lowercase();
    let pin = pin.unwrap_or_default();
    let unattended = !pin.is_empty();
    if unattended {
        let expected = expect_fingerprint.unwrap_or_default().to_ascii_lowercase();
        if expected.is_empty() || expected != host_fingerprint {
            peer.close().await;
            return Err("That isn't the computer you saved (its identity changed), so the PIN was not sent. Connect with a support code and save it again.".into());
        }
        auth::viewer_auth(&mut peer, &pin).await?;
    }
    let _ = events.send(ViewerUiEvent::Connected {
        verification: peer.verification_code().to_string(),
        host_fingerprint,
    });
    let (tx, mut rx) = mpsc::unbounded_channel();
    let handle = viewer::start(peer, s.device_name.clone(), tx);
    *remote.viewer.lock().await = Some(handle.clone());
    let clip = s.sync_clipboard.then(|| {
        let rt = tokio::runtime::Handle::current();
        let handle = handle.clone();
        ClipboardSync::start(move |text| {
            let h = handle.clone();
            rt.spawn(async move { h.send_clipboard(text).await });
        })
    });
    let remote = remote.inner().clone();
    tokio::spawn(async move {
        let started_ms = now_ms();
        let started = Instant::now();
        let mut host_name = String::new();
        let mut ended = String::from("ended");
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
                        ended = "window closed".into();
                        handle.disconnect().await;
                        break;
                    }
                }
                ViewerEvent::HostInfo {
                    host_name: name,
                    monitors,
                    active_monitor,
                    view_only,
                    access_code,
                } => {
                    host_name = name.clone();
                    let _ = events.send(ViewerUiEvent::HostInfo {
                        host_name: name,
                        monitors,
                        active_monitor,
                        view_only,
                        access_code,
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
                    if let Some(c) = &clip {
                        c.receive(text)
                    }
                }
                ViewerEvent::Ended { reason } => {
                    ended = reason.clone();
                    let _ = events.send(ViewerUiEvent::Ended { reason });
                    break;
                }
            }
        }
        *remote.viewer.lock().await = None;
        record(
            &app,
            Entry {
                started_ms,
                duration_secs: started.elapsed().as_secs(),
                direction: "outgoing".into(),
                kind: if unattended { "unattended" } else { "support" }.into(),
                peer_name: host_name,
                ended,
            },
        );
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
                let Ok(mut cb) = arboard::Clipboard::new() else {
                    return;
                };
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
                                if now != last
                                    && now.len() <= opendesk_core::session::MAX_CLIPBOARD_BYTES
                                {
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
