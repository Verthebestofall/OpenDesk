//! End to end: host and viewer in one process over real WebRTC. The host captures an
//! animated test screen (or the real screen with OPENDESK_REAL_SCREEN=1), encodes,
//! sends; the viewer reassembles and decodes. Measures capture→decoded latency, which
//! is valid here because both sides share one clock.

use opendesk_core::session::{InputEvent, MouseButton};
use opendesk_media::{
    capture::{CaptureError, Capturer, MonitorInfo},
    codec::{EncoderSettings, H264Decoder},
    Frame,
};
use opendesk_session::{
    host::{self, CapturerFactory, HostEvent, HostOptions},
    input::Injector,
    peer::{IceConfig, Peer, PendingOffer},
    viewer::{self, ViewerEvent},
};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::sync::mpsc;

fn monitor(w: u32, h: u32) -> MonitorInfo {
    MonitorInfo {
        id: 0,
        name: "Test".into(),
        x: 0,
        y: 0,
        width: w,
        height: h,
        primary: true,
        scale_factor: 1.0,
    }
}

/// Moving bars, changing every frame, like a scrolling page.
struct Animated {
    info: MonitorInfo,
    n: u32,
    last: Option<Instant>,
}

impl Capturer for Animated {
    fn monitor(&self) -> &MonitorInfo {
        &self.info
    }
    fn next_frame(&mut self, interval: Duration) -> Result<Option<Frame>, CaptureError> {
        if let Some(l) = self.last {
            if l.elapsed() < interval {
                std::thread::sleep(interval - l.elapsed());
            }
        }
        self.last = Some(Instant::now());
        self.n += 1;
        let (w, h) = (self.info.width, self.info.height);
        let mut px = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let v = (((x + self.n * 8) / 32 + y / 32) % 2 * 200 + 30) as u8;
                let i = ((y * w + x) * 4) as usize;
                px[i..i + 4].copy_from_slice(&[v, (x % 256) as u8, (y % 256) as u8, 255]);
            }
        }
        Ok(Some(Frame::new(w, h, px)))
    }
}

#[derive(Clone, Default)]
struct Recorder(Arc<Mutex<Vec<InputEvent>>>);
impl Injector for Recorder {
    fn apply(&mut self, _: &MonitorInfo, ev: &InputEvent) -> Result<(), String> {
        self.0.lock().unwrap().push(ev.clone());
        Ok(())
    }
}

async fn connect() -> (Peer, Peer) {
    let ice = IceConfig::default();
    let (po, offer) = PendingOffer::new(&ice).await.unwrap();
    let (pa, answer) = Peer::answer(&ice, offer).await.unwrap();
    let (v, h) = tokio::join!(po.accept(answer), pa.connected());
    (v.unwrap(), h.unwrap())
}

fn now_us() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_micros() as u64
}

fn pct(v: &mut [f64], p: f64) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[((v.len() - 1) as f64 * p).round() as usize]
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn streams_video_and_applies_input_end_to_end() {
    let real = std::env::var_os("OPENDESK_REAL_SCREEN").is_some();
    let (mons, capturers): (Vec<MonitorInfo>, CapturerFactory) = if real {
        (
            opendesk_media::capture::monitors().unwrap(),
            host::os_capturer(),
        )
    } else {
        let m = monitor(1280, 720);
        let mm = m.clone();
        (
            vec![m],
            Arc::new(move |_| {
                Ok(Box::new(Animated {
                    info: mm.clone(),
                    n: 0,
                    last: None,
                }) as Box<dyn Capturer>)
            }),
        )
    };
    let (w, h) = (mons[0].width, mons[0].height);
    let (viewer_peer, host_peer) = connect().await;
    let recorder = Recorder::default();
    let (htx, mut hrx) = mpsc::unbounded_channel();
    let host = host::start(
        host_peer,
        HostOptions {
            host_name: "Host PC".into(),
            monitor: mons[0].id,
            view_only: false,
            encoder: EncoderSettings {
                bitrate_bps: 10_000_000,
                max_fps: 60.0,
            },
            monitors: mons.clone(),
            access_code: Some("123456789012".into()),
        },
        Box::new(recorder.clone()),
        capturers,
        htx,
    );
    let (vtx, mut vrx) = mpsc::unbounded_channel();
    let viewer = viewer::start(viewer_peer, "Viewer PC".into(), vtx);

    let mut decoder = H264Decoder::new().unwrap();
    let mut latencies = Vec::new();
    let mut got_info = false;
    let mut first_frame_keyframe = None;
    let start = Instant::now();
    while latencies.len() < 180 && start.elapsed() < Duration::from_secs(30) {
        match tokio::time::timeout(Duration::from_secs(5), vrx.recv())
            .await
            .expect("viewer events")
            .unwrap()
        {
            ViewerEvent::HostInfo {
                host_name,
                monitors,
                access_code,
                ..
            } => {
                assert_eq!(host_name, "Host PC");
                assert_eq!(access_code.as_deref(), Some("123456789012"));
                assert_eq!(monitors.len(), mons.len());
                got_info = true;
            }
            ViewerEvent::Frame {
                data,
                keyframe,
                host_timestamp_us,
                ..
            } => {
                first_frame_keyframe.get_or_insert(keyframe);
                let pic = decoder.decode(&data).expect("decodes").expect("a picture");
                assert_eq!((pic.width, pic.height), (w & !1, h & !1));
                latencies.push((now_us() - host_timestamp_us) as f64 / 1000.0);
            }
            ViewerEvent::Ended { reason } => panic!("ended early: {reason}"),
            _ => {}
        }
    }
    let secs = start.elapsed().as_secs_f64();
    assert!(got_info, "viewer received HostInfo");
    assert_eq!(
        first_frame_keyframe,
        Some(true),
        "stream starts with a keyframe"
    );
    let n = latencies.len();
    println!(
        "{}x{} {}: {} frames in {:.1}s ({:.0} fps), capture->decoded latency p50 {:.1} ms, p95 {:.1} ms, max {:.1} ms",
        w, h, if real { "real screen" } else { "animated test screen" }, n, secs, n as f64 / secs,
        pct(&mut latencies.clone(), 0.5), pct(&mut latencies.clone(), 0.95), pct(&mut latencies, 1.0)
    );
    assert!(n >= 100, "only {n} frames arrived");

    // Input travels to the host.
    viewer
        .send_input(InputEvent::MouseMove { x: 0.25, y: 0.75 })
        .await;
    viewer
        .send_input(InputEvent::MouseButton {
            button: MouseButton::Left,
            down: true,
        })
        .await;
    viewer
        .send_input(InputEvent::Key {
            code: "KeyA".into(),
            down: true,
        })
        .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    {
        let got = recorder.0.lock().unwrap();
        assert_eq!(got.len(), 3, "{got:?}");
        assert_eq!(got[0], InputEvent::MouseMove { x: 0.25, y: 0.75 });
    }
    // View-only: input is ignored.
    host.set_view_only(true);
    viewer
        .send_input(InputEvent::Key {
            code: "KeyB".into(),
            down: true,
        })
        .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(recorder.0.lock().unwrap().len(), 3);

    // Host ends: the viewer is told why, and held keys are released on the host.
    host.stop("Host pressed Disconnect").await;
    let reason = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if let Some(ViewerEvent::Ended { reason }) = vrx.recv().await {
                return reason;
            }
        }
    })
    .await
    .expect("viewer told about the end");
    assert_eq!(reason, "Host pressed Disconnect");
    let ended = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if let Some(HostEvent::Ended { .. }) = hrx.recv().await {
                return;
            }
        }
    })
    .await;
    assert!(ended.is_ok());
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(
        recorder.0.lock().unwrap().last(),
        Some(&InputEvent::ReleaseAll)
    );
}
