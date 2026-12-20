//! The WebRTC connection between host and viewer: one DTLS-encrypted peer-to-peer
//! link (direct, or through a TURN relay) with two SCTP data channels.
//!
//! * `control`: reliable and ordered. Input, keyframe requests, stats, clipboard.
//! * `video`: unordered with no retransmissions. A late video chunk is worthless, so
//!   it is never resent; the reassembler drops the frame and asks for a keyframe.
//!
//! The viewer makes the offer and creates both channels; the host answers.

use bytes::BytesMut;
use opendesk_core::session::Control;
use serde::{Deserialize, Serialize};
use std::{sync::Arc, time::Duration};
use tokio::sync::{mpsc, oneshot, Mutex};
use webrtc::{
    data_channel::{DataChannel, DataChannelEvent, RTCDataChannelInit},
    peer_connection::{
        PeerConnection, PeerConnectionBuilder, PeerConnectionEventHandler, RTCConfigurationBuilder,
        RTCIceGatheringState, RTCIceServer, RTCPeerConnectionState, RTCSessionDescription,
    },
};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
const GATHER_TIMEOUT: Duration = Duration::from_secs(5);
/// How long a dropped network path may take to come back before the session ends.
const RECONNECT_GRACE: Duration = Duration::from_secs(8);

#[derive(Debug, thiserror::Error)]
pub enum PeerError {
    #[error("WebRTC: {0}")]
    Rtc(String),
    #[error("timed out connecting to the other computer")]
    Timeout,
    #[error("the connection closed")]
    Closed,
}

fn rtc(e: impl std::fmt::Display) -> PeerError {
    PeerError::Rtc(e.to_string())
}

/// STUN/TURN servers. TURN is only used when no direct path exists.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct IceConfig {
    pub servers: Vec<IceServer>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct IceServer {
    pub urls: Vec<String>,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub credential: String,
}

/// What travels through the signaling server: a complete SDP (ICE candidates included,
/// because we wait for gathering to finish). Opaque to the server.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignalPayload {
    pub sdp: RTCSessionDescription,
}

pub enum PeerEvent {
    Control(Control),
    Video(BytesMut),
    Closed,
}

struct Handler {
    gathered: Mutex<Option<oneshot::Sender<()>>>,
    channels: mpsc::UnboundedSender<Arc<dyn DataChannel>>,
    state: mpsc::UnboundedSender<RTCPeerConnectionState>,
}

#[async_trait::async_trait]
impl PeerConnectionEventHandler for Handler {
    async fn on_ice_gathering_state_change(&self, s: RTCIceGatheringState) {
        if s == RTCIceGatheringState::Complete {
            if let Some(tx) = self.gathered.lock().await.take() {
                let _ = tx.send(());
            }
        }
    }
    async fn on_connection_state_change(&self, s: RTCPeerConnectionState) {
        let _ = self.state.send(s);
    }
    async fn on_data_channel(&self, dc: Arc<dyn DataChannel>) {
        let _ = self.channels.send(dc);
    }
}

struct Setup {
    pc: Arc<dyn PeerConnection>,
    gathered: oneshot::Receiver<()>,
    channels: mpsc::UnboundedReceiver<Arc<dyn DataChannel>>,
    state: mpsc::UnboundedReceiver<RTCPeerConnectionState>,
}

async fn build(ice: &IceConfig) -> Result<Setup, PeerError> {
    let (gtx, grx) = oneshot::channel();
    let (ctx, crx) = mpsc::unbounded_channel();
    let (stx, srx) = mpsc::unbounded_channel();
    let config = RTCConfigurationBuilder::new()
        .with_ice_servers(
            ice.servers
                .iter()
                .map(|s| RTCIceServer {
                    urls: s.urls.clone(),
                    username: s.username.clone(),
                    credential: s.credential.clone(),
                })
                .collect(),
        )
        .build();
    let pc = PeerConnectionBuilder::new()
        .with_configuration(config)
        .with_handler(Arc::new(Handler {
            gathered: Mutex::new(Some(gtx)),
            channels: ctx,
            state: stx,
        }))
        .with_udp_addrs(vec!["0.0.0.0:0".to_string()])
        .build()
        .await
        .map_err(rtc)?;
    Ok(Setup {
        pc: Arc::new(pc),
        gathered: grx,
        channels: crx,
        state: srx,
    })
}

async fn local_sdp(setup: &mut Setup) -> Result<RTCSessionDescription, PeerError> {
    let _ = tokio::time::timeout(GATHER_TIMEOUT, &mut setup.gathered).await;
    setup.pc.local_description().await.ok_or(PeerError::Closed)
}

/// A short code both people can compare to detect a man-in-the-middle. It is derived
/// from the DTLS certificate fingerprints of both ends (SHA-256 over the sorted
/// `a=fingerprint` lines of both SDPs), so a relay or signaling server that swapped in
/// its own keys would make the two screens show different numbers.
pub fn verification_code(sdp_a: &str, sdp_b: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut fps: Vec<&str> = sdp_a
        .lines()
        .chain(sdp_b.lines())
        .map(str::trim)
        .filter(|l| l.starts_with("a=fingerprint:"))
        .collect();
    fps.sort_unstable();
    fps.dedup();
    let digest = Sha256::digest(fps.join("\n").as_bytes());
    let n = u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]]) % 1_000_000;
    format!("{:03} {:03}", n / 1000, n % 1000)
}

/// An open session link.
pub struct Peer {
    pc: Arc<dyn PeerConnection>,
    verification: String,
    control: Arc<dyn DataChannel>,
    video: Arc<dyn DataChannel>,
    pub events: mpsc::UnboundedReceiver<PeerEvent>,
}

/// Viewer side, step 1: make the offer.
pub struct PendingOffer {
    setup: Setup,
    control: Arc<dyn DataChannel>,
    video: Arc<dyn DataChannel>,
}

impl PendingOffer {
    pub async fn new(ice: &IceConfig) -> Result<(PendingOffer, SignalPayload), PeerError> {
        let mut setup = build(ice).await?;
        let control = setup
            .pc
            .create_data_channel("control", None)
            .await
            .map_err(rtc)?;
        let video = setup
            .pc
            .create_data_channel(
                "video",
                Some(RTCDataChannelInit {
                    ordered: false,
                    max_retransmits: Some(0),
                    ..Default::default()
                }),
            )
            .await
            .map_err(rtc)?;
        let offer = setup.pc.create_offer(None).await.map_err(rtc)?;
        setup.pc.set_local_description(offer).await.map_err(rtc)?;
        let sdp = local_sdp(&mut setup).await?;
        Ok((
            PendingOffer {
                setup,
                control,
                video,
            },
            SignalPayload { sdp },
        ))
    }

    /// Step 2: apply the host's answer and wait for both channels to open.
    pub async fn accept(self, answer: SignalPayload) -> Result<Peer, PeerError> {
        let PendingOffer {
            setup,
            control,
            video,
        } = self;
        setup
            .pc
            .set_remote_description(answer.sdp)
            .await
            .map_err(rtc)?;
        tokio::time::timeout(CONNECT_TIMEOUT, Peer::start(setup, control, video))
            .await
            .map_err(|_| PeerError::Timeout)?
    }
}

impl Peer {
    /// Host side: answer the viewer's offer and wait for its channels.
    pub async fn answer(
        ice: &IceConfig,
        offer: SignalPayload,
    ) -> Result<(PendingAnswer, SignalPayload), PeerError> {
        let mut setup = build(ice).await?;
        setup
            .pc
            .set_remote_description(offer.sdp)
            .await
            .map_err(rtc)?;
        let answer = setup.pc.create_answer(None).await.map_err(rtc)?;
        setup.pc.set_local_description(answer).await.map_err(rtc)?;
        let sdp = local_sdp(&mut setup).await?;
        Ok((PendingAnswer { setup }, SignalPayload { sdp }))
    }

    async fn start(
        setup: Setup,
        control: Arc<dyn DataChannel>,
        video: Arc<dyn DataChannel>,
    ) -> Result<Peer, PeerError> {
        let Setup { pc, mut state, .. } = setup;
        let local = pc.local_description().await.map(|d| d.sdp).unwrap_or_default();
        let remote = pc.remote_description().await.map(|d| d.sdp).unwrap_or_default();
        let verification = verification_code(&local, &remote);
        let (tx, rx) = mpsc::unbounded_channel();
        let (open_tx, mut open_rx) = mpsc::unbounded_channel();
        spawn_reader(control.clone(), true, tx.clone(), open_tx.clone());
        spawn_reader(video.clone(), false, tx.clone(), open_tx);
        let mut open = 0;
        while open < 2 {
            tokio::select! {
                Some(()) = open_rx.recv() => open += 1,
                Some(s) = state.recv() => {
                    if matches!(s, RTCPeerConnectionState::Failed | RTCPeerConnectionState::Closed) {
                        return Err(PeerError::Closed);
                    }
                }
                else => return Err(PeerError::Closed),
            }
        }
        // Report a dropped connection as a Closed event. A brief "disconnected" (Wi-Fi
        // blip, roaming) often recovers on its own, so give it a grace period first.
        tokio::spawn(async move {
            let mut deadline: Option<tokio::time::Instant> = None;
            loop {
                let next = match deadline {
                    Some(d) => match tokio::time::timeout_at(d, state.recv()).await {
                        Ok(s) => s,
                        Err(_) => break, // did not recover in time
                    },
                    None => state.recv().await,
                };
                match next {
                    None => break,
                    Some(RTCPeerConnectionState::Disconnected) => {
                        deadline.get_or_insert(tokio::time::Instant::now() + RECONNECT_GRACE);
                    }
                    Some(RTCPeerConnectionState::Connected) => deadline = None,
                    Some(RTCPeerConnectionState::Failed | RTCPeerConnectionState::Closed) => break,
                    Some(_) => {}
                }
            }
            let _ = tx.send(PeerEvent::Closed);
        });
        Ok(Peer {
            pc,
            verification,
            control,
            video,
            events: rx,
        })
    }

    pub async fn send_control(&self, msg: &Control) -> Result<(), PeerError> {
        self.control
            .send(BytesMut::from(&msg.encode()[..]))
            .await
            .map_err(rtc)
    }

    pub async fn send_video(&self, chunk: &[u8]) -> Result<(), PeerError> {
        self.video.send(BytesMut::from(chunk)).await.map_err(rtc)
    }

    /// Bytes queued on the video channel but not yet sent. The host stops encoding new
    /// frames while this is high, so frames never pile up in a queue (that is latency).
    pub async fn video_backlog(&self) -> usize {
        self.video.outstanding_bytes().await.unwrap_or(0)
    }

    /// See [`verification_code`]. Identical on both ends of an untampered connection.
    pub fn verification_code(&self) -> &str {
        &self.verification
    }

    /// A handle that can send without owning the peer (for tasks).
    pub fn sender(&self) -> PeerSender {
        PeerSender {
            control: self.control.clone(),
            video: self.video.clone(),
        }
    }

    pub async fn close(&self) {
        let _ = self.pc.close().await;
    }
}

#[derive(Clone)]
pub struct PeerSender {
    control: Arc<dyn DataChannel>,
    video: Arc<dyn DataChannel>,
}

impl PeerSender {
    pub async fn send_control(&self, msg: &Control) -> Result<(), PeerError> {
        self.control
            .send(BytesMut::from(&msg.encode()[..]))
            .await
            .map_err(rtc)
    }
    pub async fn send_video(&self, chunk: &[u8]) -> Result<(), PeerError> {
        self.video.send(BytesMut::from(chunk)).await.map_err(rtc)
    }
    pub async fn video_backlog(&self) -> usize {
        self.video.outstanding_bytes().await.unwrap_or(0)
    }
}

pub struct PendingAnswer {
    setup: Setup,
}

impl PendingAnswer {
    pub async fn connected(mut self) -> Result<Peer, PeerError> {
        let fut = async {
            let (mut control, mut video) = (None, None);
            while control.is_none() || video.is_none() {
                let dc = self.setup.channels.recv().await.ok_or(PeerError::Closed)?;
                match dc.label().await.map_err(rtc)?.as_str() {
                    "control" => control = Some(dc),
                    "video" => video = Some(dc),
                    _ => {}
                }
            }
            Peer::start(self.setup, control.unwrap(), video.unwrap()).await
        };
        tokio::time::timeout(CONNECT_TIMEOUT, fut)
            .await
            .map_err(|_| PeerError::Timeout)?
    }
}

fn spawn_reader(
    dc: Arc<dyn DataChannel>,
    is_control: bool,
    tx: mpsc::UnboundedSender<PeerEvent>,
    opened: mpsc::UnboundedSender<()>,
) {
    tokio::spawn(async move {
        // A channel created by the remote side may already be open when we get it.
        if matches!(
            dc.ready_state().await,
            Ok(webrtc::data_channel::RTCDataChannelState::Open)
        ) {
            let _ = opened.send(());
        }
        while let Some(ev) = dc.poll().await {
            match ev {
                DataChannelEvent::OnOpen => {
                    let _ = opened.send(());
                }
                DataChannelEvent::OnMessage(msg) => {
                    let ev = if is_control {
                        match Control::decode(&msg.data) {
                            Some(c) => PeerEvent::Control(c),
                            None => continue,
                        }
                    } else {
                        PeerEvent::Video(msg.data)
                    };
                    if tx.send(ev).is_err() {
                        break;
                    }
                }
                DataChannelEvent::OnClose => {
                    let _ = tx.send(PeerEvent::Closed);
                    break;
                }
                _ => {}
            }
        }
    });
}
