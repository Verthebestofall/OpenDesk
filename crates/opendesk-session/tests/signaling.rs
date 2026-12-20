//! The real signaling server, in process: code → approval → WebRTC → control message.

use opendesk_core::{session::Control, support_code::Code};
use opendesk_session::{
    peer::{IceConfig, PeerEvent},
    signaling::{join, HostSignal, SignalError},
};
use std::{net::SocketAddr, time::Duration};

async fn server() -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(opendesk_signaling::serve(listener, Default::default()));
    format!("ws://{addr}/ws")
}

#[tokio::test(flavor = "multi_thread")]
async fn code_approval_and_direct_connection() {
    let url = server().await;
    let code = Code::generate();
    let ice = IceConfig::default();
    let mut host = HostSignal::register(&url, &code).await.unwrap();
    let (u2, c2, i2) = (url.clone(), code.clone(), ice.clone());
    let viewer = tokio::spawn(async move { join(&u2, &c2, &i2, || {}).await });
    host.wait_for_request().await.unwrap();
    let pending = host.decide(true, &ice).await.unwrap().expect("approved");
    let mut host_peer = pending.connected().await.unwrap();
    let viewer_peer = viewer.await.unwrap().unwrap();
    viewer_peer
        .send_control(&Control::RequestKeyframe)
        .await
        .unwrap();
    let got = tokio::time::timeout(Duration::from_secs(5), host_peer.events.recv())
        .await
        .unwrap();
    assert!(matches!(
        got,
        Some(PeerEvent::Control(Control::RequestKeyframe))
    ));
}

#[tokio::test(flavor = "multi_thread")]
async fn declined_and_unknown_codes() {
    let url = server().await;
    let code = Code::generate();
    let ice = IceConfig::default();
    let mut host = HostSignal::register(&url, &code).await.unwrap();
    let (u2, c2, i2) = (url.clone(), code.clone(), ice.clone());
    let viewer = tokio::spawn(async move { join(&u2, &c2, &i2, || {}).await });
    host.wait_for_request().await.unwrap();
    assert!(host.decide(false, &ice).await.unwrap().is_none());
    assert!(matches!(viewer.await.unwrap(), Err(SignalError::Rejected)));

    let other = Code::generate();
    assert!(matches!(
        join(&url, &other, &ice, || {}).await,
        Err(SignalError::UnknownCode)
    ));
}

#[tokio::test]
async fn unreachable_server_is_a_clear_error() {
    let addr: SocketAddr = "127.0.0.1:9".parse().unwrap();
    let r = HostSignal::register(&format!("ws://{addr}/ws"), &Code::generate()).await;
    assert!(matches!(r, Err(SignalError::Unreachable { .. })));
}

/// The unattended path as the app runs it: the host listens on its access code and
/// approves at the server, both sides have stable identities, the viewer checks the
/// host's identity before sending the PIN, and the PIN exchange decides.
#[tokio::test(flavor = "multi_thread")]
async fn unattended_access_code_with_pinned_identities() {
    use opendesk_core::{
        pin,
        ratelimit::{AttemptLimiter, LimiterConfig},
        unattended::{access_code, authorize, TrustedDevice, UnattendedPolicy},
    };
    use opendesk_session::{
        auth::{host_auth, viewer_auth},
        peer::generate_identity,
    };
    let url = server().await;
    let host_ice = IceConfig {
        identity_pem: Some(generate_identity().unwrap()),
        ..Default::default()
    };
    let viewer_ice = IceConfig {
        identity_pem: Some(generate_identity().unwrap()),
        ..Default::default()
    };
    let code = access_code("0123456789abcdef0123456789abcdef");
    let hash = pin::hash("482913").unwrap();
    let mut limiter = AttemptLimiter::new(LimiterConfig::default());

    // Twice: once to learn fingerprints (the "support code" session), once unattended.
    let mut host_fp_seen_by_viewer = String::new();
    let mut viewer_fp_seen_by_host = String::new();
    for round in 0..2 {
        let mut host = HostSignal::register(&url, &code).await.unwrap();
        let (u2, c2, i2) = (url.clone(), code.clone(), viewer_ice.clone());
        let viewer = tokio::spawn(async move { join(&u2, &c2, &i2, || {}).await });
        host.wait_for_request().await.unwrap();
        let mut host_peer = host
            .decide(true, &host_ice)
            .await
            .unwrap()
            .unwrap()
            .connected()
            .await
            .unwrap();
        let mut viewer_peer = viewer.await.unwrap().unwrap();
        if round == 0 {
            host_fp_seen_by_viewer = viewer_peer.remote_fingerprint().to_string();
            viewer_fp_seen_by_host = host_peer.remote_fingerprint().to_string();
            assert!(host_fp_seen_by_viewer.starts_with("sha-256 "));
            continue;
        }
        // Identities are stable across connections.
        assert_eq!(viewer_peer.remote_fingerprint(), host_fp_seen_by_viewer);
        assert_eq!(host_peer.remote_fingerprint(), viewer_fp_seen_by_host);
        let trusted = vec![TrustedDevice {
            name: "Laptop".into(),
            fingerprint: viewer_fp_seen_by_host.to_ascii_lowercase(),
            added_ms: 0,
        }];
        let policy = UnattendedPolicy {
            enabled: true,
            pin_hash: Some(&hash),
            trusted: &trusted,
        };
        let v = tokio::spawn(async move { viewer_auth(&mut viewer_peer, "482913").await });
        let h = host_auth(&mut host_peer, |fp, p| {
            authorize(&policy, fp, p, &mut limiter, std::time::Instant::now())
                .map_err(|e| e.to_string())
        })
        .await;
        assert_eq!(h, Ok(()));
        assert_eq!(v.await.unwrap(), Ok(()));
    }
}
