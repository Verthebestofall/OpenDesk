//! Real WebRTC between two peers in one process, over the machine's network interface.

use opendesk_core::session::Control;
use opendesk_session::peer::{IceConfig, Peer, PeerEvent, PendingOffer};
use std::time::{Duration, Instant};

async fn connect() -> (Peer, Peer) {
    let ice = IceConfig::default();
    let (pending_offer, offer) = PendingOffer::new(&ice).await.expect("offer");
    let (pending_answer, answer) = Peer::answer(&ice, offer).await.expect("answer");
    let (viewer, host) = tokio::join!(pending_offer.accept(answer), pending_answer.connected());
    (
        viewer.expect("viewer connects"),
        host.expect("host connects"),
    )
}

async fn next_control(p: &mut Peer) -> Control {
    loop {
        match tokio::time::timeout(Duration::from_secs(5), p.events.recv()).await {
            Ok(Some(PeerEvent::Control(c))) => return c,
            Ok(Some(_)) => continue,
            other => panic!("no control message: {}", other.is_ok()),
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn connects_and_exchanges_control_and_video() {
    let (mut viewer, mut host) = connect().await;
    assert_eq!(viewer.verification_code(), host.verification_code());
    assert_eq!(viewer.verification_code().len(), 7);
    viewer
        .send_control(&Control::RequestKeyframe)
        .await
        .unwrap();
    assert_eq!(next_control(&mut host).await, Control::RequestKeyframe);

    let chunk = vec![7u8; 16 * 1024];
    host.send_video(&chunk).await.unwrap();
    let got = loop {
        match tokio::time::timeout(Duration::from_secs(5), viewer.events.recv())
            .await
            .unwrap()
        {
            Some(PeerEvent::Video(b)) => break b,
            Some(_) => continue,
            None => panic!("closed"),
        }
    };
    assert_eq!(&got[..], &chunk[..]);

    // Round trip over the control channel, measured.
    let mut rtts = Vec::new();
    for i in 0..50 {
        let t = Instant::now();
        viewer.send_control(&Control::Ping { t: i }).await.unwrap();
        let Control::Ping { t: echoed } = next_control(&mut host).await else {
            panic!()
        };
        host.send_control(&Control::Pong { t: echoed })
            .await
            .unwrap();
        assert_eq!(next_control(&mut viewer).await, Control::Pong { t: i });
        rtts.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    rtts.sort_by(|a, b| a.partial_cmp(b).unwrap());
    println!(
        "control-channel RTT on this machine: p50 {:.2} ms, p95 {:.2} ms",
        rtts[25], rtts[47]
    );
    assert!(rtts[25] < 50.0);

    viewer.close().await;
    let closed = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            match host.events.recv().await {
                Some(PeerEvent::Closed) | None => return,
                _ => {}
            }
        }
    })
    .await;
    assert!(closed.is_ok(), "host notices the viewer leaving");
}

#[test]
fn verification_code_changes_when_a_key_is_swapped() {
    use opendesk_session::peer::verification_code;
    let a = "v=0\na=fingerprint:sha-256 AA:BB\n";
    let b = "v=0\na=fingerprint:sha-256 CC:DD\n";
    let mitm = "v=0\na=fingerprint:sha-256 EE:FF\n";
    assert_eq!(verification_code(a, b), verification_code(b, a));
    assert_ne!(verification_code(a, b), verification_code(a, mitm));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stored_identity_gives_a_stable_fingerprint() {
    use opendesk_session::peer::generate_identity;
    let pem = generate_identity().unwrap();
    let viewer_ice = IceConfig {
        identity_pem: Some(pem),
        ..Default::default()
    };
    let mut seen = Vec::new();
    for _ in 0..2 {
        let (po, offer) = PendingOffer::new(&viewer_ice).await.unwrap();
        let (pa, answer) = Peer::answer(&IceConfig::default(), offer).await.unwrap();
        let (v, h) = tokio::join!(po.accept(answer), pa.connected());
        let (v, h) = (v.unwrap(), h.unwrap());
        seen.push(h.remote_fingerprint().to_string());
        assert!(
            h.remote_fingerprint().starts_with("sha-256 "),
            "{}",
            h.remote_fingerprint()
        );
        v.close().await;
        h.close().await;
    }
    assert_eq!(seen[0], seen[1], "same device, same fingerprint");
}
