//! The host side of a live session.
//!
//! Threads, chosen for latency:
//! * capture thread: grabs the newest screen image into a one-slot mailbox. An older
//!   image that was never encoded is simply replaced, so nothing queues up.
//! * encode thread: waits until the network has room, takes the newest image, encodes
//!   it and sends it. If the video channel still holds unsent data, it skips encoding
//!   instead of adding to the queue.
//! * input thread: applies viewer input to the OS (unless view-only).
//! * an async task routes control messages.

use crate::{
    input::Injector,
    peer::{Peer, PeerEvent, PeerSender},
};
use opendesk_core::{
    session::{Control, InputEvent, Monitor, SESSION_VERSION},
    video::packetize,
};
use opendesk_media::{
    capture::{self, Capturer, MonitorInfo},
    codec::{EncoderSettings, H264Encoder},
    Frame,
};
use std::{
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        Arc, Condvar, Mutex,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::sync::mpsc;

/// Above this many unsent bytes on the video channel the host waits instead of encoding.
const MAX_BACKLOG: usize = 256 * 1024;
pub const MIN_BITRATE_KBPS: u32 = 500;
pub const MAX_BITRATE_KBPS: u32 = 50_000;

pub type CapturerFactory = Arc<dyn Fn(u32) -> Result<Box<dyn Capturer>, String> + Send + Sync>;

pub fn os_capturer() -> CapturerFactory {
    Arc::new(|id| capture::open(id).map_err(|e| e.to_string()))
}

#[derive(Clone)]
pub struct HostOptions {
    pub host_name: String,
    pub monitor: u32,
    pub view_only: bool,
    pub encoder: EncoderSettings,
    pub monitors: Vec<MonitorInfo>,
    /// Sent to the viewer in `HostInfo` (unattended access on).
    pub access_code: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum HostEvent {
    ViewerHello {
        name: String,
    },
    Stats {
        fps: f32,
        bitrate_kbps: u32,
        encode_ms: f32,
        capture_ms: f32,
        rtt_ms: Option<f32>,
    },
    Clipboard {
        text: String,
    },
    Ended {
        reason: String,
    },
}

/// Control over a running host session.
#[derive(Clone)]
pub struct HostHandle {
    stop: Arc<AtomicBool>,
    view_only: Arc<AtomicBool>,
    sender: PeerSender,
}

impl HostHandle {
    pub fn set_view_only(&self, on: bool) {
        self.view_only.store(on, Ordering::SeqCst);
    }
    pub fn view_only(&self) -> bool {
        self.view_only.load(Ordering::SeqCst)
    }
    pub async fn send_clipboard(&self, text: String) {
        let _ = self.sender.send_control(&Control::Clipboard { text }).await;
    }
    /// Ends the session. The viewer is told why.
    pub async fn stop(&self, reason: &str) {
        let _ = self
            .sender
            .send_control(&Control::Bye {
                reason: reason.into(),
            })
            .await;
        self.stop.store(true, Ordering::SeqCst);
    }
}

#[derive(Default)]
struct Mailbox {
    frame: Mutex<Option<Frame>>,
    ready: Condvar,
}

#[derive(Default)]
struct Shared {
    stop: AtomicBool,
    keyframe: AtomicBool,
    monitor: AtomicU32,
    /// What the viewer asked for (or the default).
    target_kbps: AtomicU32,
    /// What the encoder currently uses: lowered when the network backs up, raised
    /// back toward the target while it's clear.
    bitrate_kbps: AtomicU32,
    /// Times the encoder had to wait for the network since the last tick.
    congested: AtomicU32,
    max_fps: AtomicU32,
    /// Counters reset each second by the stats task.
    frames: AtomicU32,
    bytes: AtomicU32,
    encode_us: AtomicU32,
    capture_us: AtomicU32,
    captures: AtomicU32,
    capture_error: Mutex<Option<String>>,
}

fn now_us() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_micros() as u64)
        .unwrap_or(0)
}

/// Runs a session until either side ends it. Returns immediately with a handle.
pub fn start(
    peer: Peer,
    opts: HostOptions,
    injector: Box<dyn Injector>,
    capturers: CapturerFactory,
    events: mpsc::UnboundedSender<HostEvent>,
) -> HostHandle {
    let shared = Arc::new(Shared::default());
    shared.monitor.store(opts.monitor, Ordering::SeqCst);
    shared
        .bitrate_kbps
        .store(opts.encoder.bitrate_bps / 1000, Ordering::SeqCst);
    shared
        .target_kbps
        .store(opts.encoder.bitrate_bps / 1000, Ordering::SeqCst);
    shared
        .max_fps
        .store(opts.encoder.max_fps as u32, Ordering::SeqCst);
    shared.keyframe.store(true, Ordering::SeqCst);
    let view_only = Arc::new(AtomicBool::new(opts.view_only));
    let stop = Arc::new(AtomicBool::new(false));
    let handle = HostHandle {
        stop: stop.clone(),
        view_only: view_only.clone(),
        sender: peer.sender(),
    };
    let mailbox = Arc::new(Mailbox::default());
    let rt = tokio::runtime::Handle::current();

    // Capture thread.
    {
        let (shared, mailbox, capturers) = (shared.clone(), mailbox.clone(), capturers.clone());
        std::thread::Builder::new()
            .name("opendesk-capture".into())
            .spawn(move || capture_loop(&shared, &mailbox, &capturers))
            .expect("spawn capture thread");
    }
    // Encode + send thread.
    {
        let (shared, mailbox, sender, rt) =
            (shared.clone(), mailbox.clone(), peer.sender(), rt.clone());
        std::thread::Builder::new()
            .name("opendesk-encode".into())
            .spawn(move || encode_loop(&shared, &mailbox, &sender, &rt))
            .expect("spawn encode thread");
    }
    // Input thread.
    let (input_tx, input_rx) = std::sync::mpsc::channel::<(MonitorInfo, InputEvent)>();
    std::thread::Builder::new()
        .name("opendesk-input".into())
        .spawn(move || {
            let mut injector = injector;
            for (m, ev) in input_rx {
                let _ = injector.apply(&m, &ev);
            }
        })
        .expect("spawn input thread");

    tokio::spawn(control_loop(
        peer, opts, shared, mailbox, view_only, stop, input_tx, events,
    ));
    handle
}

fn capture_loop(shared: &Shared, mailbox: &Mailbox, capturers: &CapturerFactory) {
    let mut current: Option<(u32, Box<dyn Capturer>)> = None;
    while !shared.stop.load(Ordering::SeqCst) {
        let want = shared.monitor.load(Ordering::SeqCst);
        if current.as_ref().map(|(id, _)| *id) != Some(want) {
            current = match capturers(want) {
                Ok(c) => Some((want, c)),
                Err(e) => {
                    *shared.capture_error.lock().unwrap() = Some(e);
                    std::thread::sleep(Duration::from_millis(500));
                    continue;
                }
            };
            shared.keyframe.store(true, Ordering::SeqCst);
        }
        let fps = shared.max_fps.load(Ordering::SeqCst).clamp(1, 240);
        let interval = Duration::from_micros(1_000_000 / fps as u64);
        let (_, cap) = current.as_mut().unwrap();
        let t = Instant::now();
        match cap.next_frame(interval) {
            Ok(Some(frame)) => {
                shared
                    .capture_us
                    .fetch_add(t.elapsed().as_micros() as u32, Ordering::Relaxed);
                shared.captures.fetch_add(1, Ordering::Relaxed);
                *mailbox.frame.lock().unwrap() = Some(frame);
                mailbox.ready.notify_one();
            }
            Ok(None) => {}
            Err(opendesk_media::capture::CaptureError::AccessLost) => current = None,
            Err(e) => {
                *shared.capture_error.lock().unwrap() = Some(e.to_string());
                current = None;
                std::thread::sleep(Duration::from_millis(200));
            }
        }
    }
    mailbox.ready.notify_all();
}

fn encode_loop(
    shared: &Shared,
    mailbox: &Mailbox,
    sender: &PeerSender,
    rt: &tokio::runtime::Handle,
) {
    let mut enc: Option<H264Encoder> = None;
    let mut last: Option<Frame> = None;
    let mut frame_id: u32 = 0;
    while !shared.stop.load(Ordering::SeqCst) {
        // Don't encode into a full pipe: wait for the network to drain.
        if rt.block_on(sender.video_backlog()) > MAX_BACKLOG {
            shared.congested.fetch_add(1, Ordering::Relaxed);
            std::thread::sleep(Duration::from_millis(2));
            continue;
        }
        // The capture thread paces frames; the encoder takes whatever is newest.
        let fps = shared.max_fps.load(Ordering::SeqCst).clamp(1, 240);
        let want_key = shared.keyframe.load(Ordering::SeqCst);
        let frame = {
            let mut slot = mailbox.frame.lock().unwrap();
            if slot.is_none() && !(want_key && last.is_some()) {
                slot = mailbox
                    .ready
                    .wait_timeout(slot, Duration::from_millis(100))
                    .unwrap()
                    .0;
            }
            slot.take()
        };
        let frame = match (frame, want_key) {
            (Some(f), _) => f,
            // Keyframe wanted but the screen is static: re-encode the last image.
            (None, true) => match &last {
                Some(f) => Frame {
                    captured_at: Instant::now(),
                    ..f.clone()
                },
                None => continue,
            },
            (None, false) => continue,
        };
        let kbps = shared.bitrate_kbps.load(Ordering::SeqCst);
        let encoder = match &mut enc {
            Some(e) if e.settings().max_fps == fps as f32 => e,
            slot => match H264Encoder::new(EncoderSettings {
                bitrate_bps: kbps * 1000,
                max_fps: fps as f32,
            }) {
                Ok(e) => slot.insert(e),
                Err(e) => {
                    *shared.capture_error.lock().unwrap() = Some(e.to_string());
                    std::thread::sleep(Duration::from_millis(500));
                    continue;
                }
            },
        };
        let _ = encoder.set_bitrate(kbps * 1000);
        if shared.keyframe.swap(false, Ordering::SeqCst) {
            encoder.request_keyframe();
        }
        last = Some(frame.clone());
        let ts = now_us() - frame.captured_at.elapsed().as_micros() as u64;
        let out = match encoder.encode(frame) {
            Ok(o) => o,
            Err(e) => {
                *shared.capture_error.lock().unwrap() = Some(e.to_string());
                enc = None;
                continue;
            }
        };
        if out.data.is_empty() {
            continue; // rate control skipped this frame
        }
        shared
            .encode_us
            .fetch_add(out.encode_time.as_micros() as u32, Ordering::Relaxed);
        shared.frames.fetch_add(1, Ordering::Relaxed);
        shared
            .bytes
            .fetch_add(out.data.len() as u32, Ordering::Relaxed);
        for chunk in packetize(frame_id, out.keyframe, ts, &out.data) {
            if rt.block_on(sender.send_video(&chunk)).is_err() {
                shared.stop.store(true, Ordering::SeqCst);
                return;
            }
        }
        frame_id = frame_id.wrapping_add(1);
    }
}

/// Congestion control, once a second: back off 25% when the encoder had to wait for
/// the network, otherwise recover 10% toward the target.
fn adapt_bitrate(shared: &Shared) {
    let target = shared.target_kbps.load(Ordering::SeqCst);
    let cur = shared.bitrate_kbps.load(Ordering::SeqCst);
    let next = if shared.congested.swap(0, Ordering::Relaxed) > 0 {
        (cur * 3 / 4).max(MIN_BITRATE_KBPS)
    } else {
        (cur + cur / 10 + 1).min(target)
    };
    shared.bitrate_kbps.store(next, Ordering::SeqCst);
}

#[allow(clippy::too_many_arguments)]
async fn control_loop(
    mut peer: Peer,
    opts: HostOptions,
    shared: Arc<Shared>,
    mailbox: Arc<Mailbox>,
    view_only: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    input_tx: std::sync::mpsc::Sender<(MonitorInfo, InputEvent)>,
    events: mpsc::UnboundedSender<HostEvent>,
) {
    let monitor_of = |id: u32| opts.monitors.iter().find(|m| m.id == id).cloned();
    let host_info = |active: u32, view_only: bool| Control::HostInfo {
        host_name: opts.host_name.clone(),
        monitors: opts
            .monitors
            .iter()
            .map(|m| Monitor {
                id: m.id,
                name: m.name.clone(),
                width: m.width,
                height: m.height,
                primary: m.primary,
            })
            .collect(),
        active_monitor: active,
        view_only,
        access_code: opts.access_code.clone(),
    };
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    let mut rtt_ms: Option<f32> = None;
    let mut sent_view_only = view_only.load(Ordering::SeqCst);
    let reason = loop {
        if stop.load(Ordering::SeqCst) {
            break "Session ended on this computer".to_string();
        }
        tokio::select! {
            ev = peer.events.recv() => match ev {
                None | Some(PeerEvent::Closed) => break "The other computer disconnected".into(),
                Some(PeerEvent::Video(_)) => {}
                Some(PeerEvent::Control(c)) => match c {
                    Control::Hello { version, viewer_name } => {
                        if version != SESSION_VERSION {
                            let _ = peer.send_control(&Control::Bye { reason: "Incompatible app versions. Update both computers.".into() }).await;
                            break "Viewer runs an incompatible version".into();
                        }
                        let _ = events.send(HostEvent::ViewerHello { name: viewer_name });
                        let _ = peer.send_control(&host_info(shared.monitor.load(Ordering::SeqCst), view_only.load(Ordering::SeqCst))).await;
                    }
                    Control::Input { event } => {
                        if !view_only.load(Ordering::SeqCst) && event.is_valid() {
                            if let Some(m) = monitor_of(shared.monitor.load(Ordering::SeqCst)) {
                                let _ = input_tx.send((m, event));
                            }
                        }
                    }
                    Control::RequestKeyframe => shared.keyframe.store(true, Ordering::SeqCst),
                    Control::SelectMonitor { id } => {
                        if monitor_of(id).is_some() {
                            shared.monitor.store(id, Ordering::SeqCst);
                            let _ = peer.send_control(&host_info(id, view_only.load(Ordering::SeqCst))).await;
                        }
                    }
                    Control::Quality { bitrate_kbps, max_fps } => {
                        let k = bitrate_kbps.clamp(MIN_BITRATE_KBPS, MAX_BITRATE_KBPS);
                        shared.target_kbps.store(k, Ordering::SeqCst);
                        shared.bitrate_kbps.store(k, Ordering::SeqCst);
                        shared.max_fps.store(max_fps.clamp(5, 120), Ordering::SeqCst);
                    }
                    Control::Ping { t } => { let _ = peer.send_control(&Control::Pong { t }).await; }
                    Control::Pong { t } => rtt_ms = Some((now_us().saturating_sub(t)) as f32 / 1000.0),
                    Control::Clipboard { text } => { let _ = events.send(HostEvent::Clipboard { text }); }
                    Control::Bye { reason } => break format!("The viewer ended the session: {reason}"),
                    Control::HostInfo { .. }
                    | Control::Stats { .. }
                    | Control::Auth { .. }
                    | Control::AuthResult { .. } => {}
                },
            },
            _ = tick.tick() => {
                adapt_bitrate(&shared);
                let _ = peer.send_control(&Control::Ping { t: now_us() }).await;
                let frames = shared.frames.swap(0, Ordering::Relaxed);
                let bytes = shared.bytes.swap(0, Ordering::Relaxed);
                let enc_us = shared.encode_us.swap(0, Ordering::Relaxed);
                let cap_us = shared.capture_us.swap(0, Ordering::Relaxed);
                let caps = shared.captures.swap(0, Ordering::Relaxed);
                let encode_ms = if frames > 0 { enc_us as f32 / frames as f32 / 1000.0 } else { 0.0 };
                let capture_ms = if caps > 0 { cap_us as f32 / caps as f32 / 1000.0 } else { 0.0 };
                let (w, h) = monitor_of(shared.monitor.load(Ordering::SeqCst)).map(|m| (m.width, m.height)).unwrap_or((0, 0));
                let _ = peer.send_control(&Control::Stats {
                    fps: frames as f32, bitrate_kbps: bytes * 8 / 1000, encode_ms, capture_ms, width: w, height: h,
                }).await;
                let _ = events.send(HostEvent::Stats { fps: frames as f32, bitrate_kbps: bytes * 8 / 1000, encode_ms, capture_ms, rtt_ms });
                let vo = view_only.load(Ordering::SeqCst);
                if vo != sent_view_only {
                    sent_view_only = vo;
                    let _ = peer.send_control(&host_info(shared.monitor.load(Ordering::SeqCst), vo)).await;
                }
            }
        }
    };
    shared.stop.store(true, Ordering::SeqCst);
    mailbox.ready.notify_all();
    let _ = input_tx.send((
        monitor_of(shared.monitor.load(Ordering::SeqCst))
            .unwrap_or_else(|| opts.monitors[0].clone()),
        InputEvent::ReleaseAll,
    ));
    peer.close().await;
    let _ = events.send(HostEvent::Ended { reason });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn congestion_backs_off_then_recovers_to_target() {
        let s = Shared::default();
        s.target_kbps.store(8000, Ordering::SeqCst);
        s.bitrate_kbps.store(8000, Ordering::SeqCst);
        s.congested.store(3, Ordering::SeqCst);
        adapt_bitrate(&s);
        assert_eq!(s.bitrate_kbps.load(Ordering::SeqCst), 6000);
        for _ in 0..10 {
            s.congested.store(1, Ordering::SeqCst);
            adapt_bitrate(&s);
        }
        assert_eq!(s.bitrate_kbps.load(Ordering::SeqCst), MIN_BITRATE_KBPS);
        for _ in 0..60 {
            adapt_bitrate(&s);
        }
        assert_eq!(s.bitrate_kbps.load(Ordering::SeqCst), 8000);
    }
}
