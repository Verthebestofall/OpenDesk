//! The viewer side of a live session: reassembles video, recovers from loss with
//! keyframe requests, measures round-trip time and sends input.

use crate::peer::{Peer, PeerEvent, PeerSender};
use opendesk_core::{
    session::{Control, InputEvent, Monitor, SESSION_VERSION},
    video::Reassembler,
};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::mpsc;

#[derive(Debug, Clone, PartialEq)]
pub enum ViewerEvent {
    HostInfo {
        host_name: String,
        monitors: Vec<Monitor>,
        active_monitor: u32,
        view_only: bool,
        access_code: Option<String>,
    },
    /// A complete H.264 access unit, ready for the decoder.
    Frame {
        data: Vec<u8>,
        keyframe: bool,
        frame_id: u32,
        host_timestamp_us: u64,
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
    Clipboard {
        text: String,
    },
    Ended {
        reason: String,
    },
}

#[derive(Clone)]
pub struct ViewerHandle {
    sender: PeerSender,
}

impl ViewerHandle {
    pub async fn send_input(&self, event: InputEvent) {
        let _ = self.sender.send_control(&Control::Input { event }).await;
    }
    pub async fn select_monitor(&self, id: u32) {
        let _ = self
            .sender
            .send_control(&Control::SelectMonitor { id })
            .await;
    }
    pub async fn set_quality(&self, bitrate_kbps: u32, max_fps: u32) {
        let _ = self
            .sender
            .send_control(&Control::Quality {
                bitrate_kbps,
                max_fps,
            })
            .await;
    }
    pub async fn send_clipboard(&self, text: String) {
        let _ = self.sender.send_control(&Control::Clipboard { text }).await;
    }
    pub async fn request_keyframe(&self) {
        let _ = self.sender.send_control(&Control::RequestKeyframe).await;
    }
    pub async fn disconnect(&self) {
        let _ = self
            .sender
            .send_control(&Control::Bye {
                reason: "Viewer disconnected".into(),
            })
            .await;
    }
}

fn now_us() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_micros() as u64)
        .unwrap_or(0)
}

pub fn start(
    peer: Peer,
    viewer_name: String,
    events: mpsc::UnboundedSender<ViewerEvent>,
) -> ViewerHandle {
    let handle = ViewerHandle {
        sender: peer.sender(),
    };
    tokio::spawn(run(peer, viewer_name, events));
    handle
}

async fn run(mut peer: Peer, viewer_name: String, events: mpsc::UnboundedSender<ViewerEvent>) {
    let _ = peer
        .send_control(&Control::Hello {
            version: SESSION_VERSION,
            viewer_name,
        })
        .await;
    let mut reasm = Reassembler::new();
    let mut last_key_request = Instant::now() - Duration::from_secs(1);
    let mut rtt_ms = None;
    let mut ping = tokio::time::interval(Duration::from_secs(1));
    let reason = loop {
        tokio::select! {
            ev = peer.events.recv() => match ev {
                None | Some(PeerEvent::Closed) => break "Connection lost".to_string(),
                Some(PeerEvent::Video(chunk)) => {
                    let out = reasm.push(&chunk);
                    let lost = out.need_keyframe
                        || (reasm.waiting_for_keyframe()
                            && last_key_request.elapsed() > Duration::from_millis(500));
                    if lost && last_key_request.elapsed() > Duration::from_millis(100) {
                        last_key_request = Instant::now();
                        let _ = peer.send_control(&Control::RequestKeyframe).await;
                    }
                    if let Some(f) = out.frame {
                        if events.send(ViewerEvent::Frame {
                            data: f.data, keyframe: f.keyframe, frame_id: f.frame_id, host_timestamp_us: f.timestamp_us,
                        }).is_err() { break "Viewer closed".into(); }
                    }
                }
                Some(PeerEvent::Control(c)) => match c {
                    Control::HostInfo { host_name, monitors, active_monitor, view_only, access_code } => {
                        let _ = events.send(ViewerEvent::HostInfo { host_name, monitors, active_monitor, view_only, access_code });
                    }
                    Control::Stats { fps, bitrate_kbps, encode_ms, capture_ms, width, height } => {
                        let _ = events.send(ViewerEvent::Stats {
                            fps, bitrate_kbps, encode_ms, capture_ms, width, height, rtt_ms, frames_dropped: reasm.frames_dropped,
                        });
                    }
                    Control::Ping { t } => { let _ = peer.send_control(&Control::Pong { t }).await; }
                    Control::Pong { t } => rtt_ms = Some(now_us().saturating_sub(t) as f32 / 1000.0),
                    Control::Clipboard { text } => { let _ = events.send(ViewerEvent::Clipboard { text }); }
                    Control::Bye { reason } => break reason,
                    _ => {}
                },
            },
            _ = ping.tick() => { let _ = peer.send_control(&Control::Ping { t: now_us() }).await; }
        }
    };
    peer.close().await;
    let _ = events.send(ViewerEvent::Ended { reason });
}
