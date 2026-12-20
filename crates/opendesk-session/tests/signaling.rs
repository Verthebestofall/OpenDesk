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
