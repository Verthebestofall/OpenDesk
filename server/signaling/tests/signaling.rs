use futures_util::{SinkExt, StreamExt};
use opendesk_core::ratelimit::LimiterConfig;
use opendesk_signaling::{router, AppState, Config};
use serde_json::{json, Value};
use std::{net::SocketAddr, time::Duration};
use tokio::net::TcpStream;
use tokio_tungstenite::{connect_async, tungstenite::Message, MaybeTlsStream, WebSocketStream};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

async fn start(cfg: Config) -> (SocketAddr, AppState) {
    let state = AppState::new(cfg);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = router(state.clone()).into_make_service_with_connect_info::<SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (addr, state)
}

async fn connect(addr: SocketAddr) -> Ws {
    connect_async(format!("ws://{addr}/ws")).await.unwrap().0
}

async fn send(ws: &mut Ws, v: Value) {
    ws.send(Message::Text(v.to_string().into())).await.unwrap();
}

async fn recv(ws: &mut Ws) -> Value {
    let msg = tokio::time::timeout(Duration::from_secs(5), ws.next())
        .await
        .expect("timed out waiting for message")
        .unwrap()
        .unwrap();
    serde_json::from_str(msg.to_text().unwrap()).unwrap()
}

const CODE: &str = "482910375521";

#[tokio::test]
async fn full_happy_path_with_signal_forwarding() {
    let (addr, state) = start(Config::default()).await;
    let mut host = connect(addr).await;
    let mut client = connect(addr).await;

    send(&mut host, json!({"type":"host","version":1,"code":CODE})).await;
    assert_eq!(recv(&mut host).await["type"], "hosting");

    send(&mut client, json!({"type":"join","version":1,"code":CODE})).await;
    assert_eq!(recv(&mut client).await["type"], "awaiting_approval");
    assert_eq!(recv(&mut host).await["type"], "join_request");

    // Signals before approval are refused.
    send(
        &mut client,
        json!({"type":"signal","payload":{"sdp":"early"}}),
    )
    .await;
    assert_eq!(recv(&mut client).await["code"], "not_paired");

    send(&mut host, json!({"type":"decision","approved":true})).await;
    assert_eq!(recv(&mut host).await["type"], "paired");
    assert_eq!(recv(&mut client).await["type"], "paired");

    send(
        &mut client,
        json!({"type":"signal","payload":{"sdp":"offer"}}),
    )
    .await;
    let fwd = recv(&mut host).await;
    assert_eq!(fwd, json!({"type":"signal","payload":{"sdp":"offer"}}));

    send(
        &mut host,
        json!({"type":"signal","payload":{"sdp":"answer"}}),
    )
    .await;
    assert_eq!(recv(&mut client).await["payload"]["sdp"], "answer");

    // Client leaves: host is told, and the single-use code is spent.
    client.close(None).await.unwrap();
    assert_eq!(recv(&mut host).await["type"], "peer_left");
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(state.session_count(), 0);
}

#[tokio::test]
async fn host_can_reject() {
    let (addr, _) = start(Config::default()).await;
    let mut host = connect(addr).await;
    let mut client = connect(addr).await;
    send(&mut host, json!({"type":"host","version":1,"code":CODE})).await;
    recv(&mut host).await;
    send(&mut client, json!({"type":"join","version":1,"code":CODE})).await;
    recv(&mut client).await;
    recv(&mut host).await;
    send(&mut host, json!({"type":"decision","approved":false})).await;
    assert_eq!(recv(&mut client).await["type"], "rejected");
}

#[tokio::test]
async fn second_client_is_refused() {
    let (addr, _) = start(Config::default()).await;
    let mut host = connect(addr).await;
    let mut a = connect(addr).await;
    let mut b = connect(addr).await;
    send(&mut host, json!({"type":"host","version":1,"code":CODE})).await;
    recv(&mut host).await;
    send(&mut a, json!({"type":"join","version":1,"code":CODE})).await;
    recv(&mut a).await;
    send(&mut b, json!({"type":"join","version":1,"code":CODE})).await;
    assert_eq!(recv(&mut b).await["code"], "session_full");
}

#[tokio::test]
async fn duplicate_host_code_is_refused() {
    let (addr, _) = start(Config::default()).await;
    let mut h1 = connect(addr).await;
    let mut h2 = connect(addr).await;
    send(&mut h1, json!({"type":"host","version":1,"code":CODE})).await;
    recv(&mut h1).await;
    send(&mut h2, json!({"type":"host","version":1,"code":CODE})).await;
    assert_eq!(recv(&mut h2).await["code"], "code_in_use");
}

#[tokio::test]
async fn guessing_codes_gets_rate_limited() {
    let cfg = Config {
        join_limits: LimiterConfig {
            free_attempts: 3,
            ..LimiterConfig::default()
        },
        ..Config::default()
    };
    let (addr, _) = start(cfg).await;
    for i in 0..3 {
        let mut c = connect(addr).await;
        send(
            &mut c,
            json!({"type":"join","version":1,"code":format!("00000000000{i}")}),
        )
        .await;
        assert_eq!(recv(&mut c).await["code"], "unknown_code");
    }
    // 4th failure triggers lockout; 5th attempt is refused outright.
    let mut c = connect(addr).await;
    send(
        &mut c,
        json!({"type":"join","version":1,"code":"000000000009"}),
    )
    .await;
    assert_eq!(recv(&mut c).await["code"], "unknown_code");
    let mut c = connect(addr).await;
    send(
        &mut c,
        json!({"type":"join","version":1,"code":"000000000008"}),
    )
    .await;
    assert_eq!(recv(&mut c).await["code"], "rate_limited");
}

#[tokio::test]
async fn expired_code_cannot_be_joined() {
    let cfg = Config {
        code_ttl: Duration::from_millis(100),
        ..Config::default()
    };
    let (addr, _) = start(cfg).await;
    let mut host = connect(addr).await;
    send(&mut host, json!({"type":"host","version":1,"code":CODE})).await;
    recv(&mut host).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    let mut c = connect(addr).await;
    send(&mut c, json!({"type":"join","version":1,"code":CODE})).await;
    assert_eq!(recv(&mut c).await["code"], "unknown_code");
}

#[tokio::test]
async fn bad_messages_and_versions() {
    let (addr, _) = start(Config::default()).await;
    let mut c = connect(addr).await;
    c.send(Message::Text("not json".into())).await.unwrap();
    assert_eq!(recv(&mut c).await["code"], "bad_message");
    send(&mut c, json!({"type":"host","version":99,"code":CODE})).await;
    assert_eq!(recv(&mut c).await["code"], "unsupported_version");
    send(&mut c, json!({"type":"join","version":1,"code":"12"})).await;
    assert_eq!(recv(&mut c).await["code"], "bad_message");
}

#[tokio::test]
async fn host_disconnect_notifies_client() {
    let (addr, state) = start(Config::default()).await;
    let mut host = connect(addr).await;
    let mut client = connect(addr).await;
    send(&mut host, json!({"type":"host","version":1,"code":CODE})).await;
    recv(&mut host).await;
    send(&mut client, json!({"type":"join","version":1,"code":CODE})).await;
    recv(&mut client).await;
    host.close(None).await.unwrap();
    assert_eq!(recv(&mut client).await["type"], "peer_left");
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(state.session_count(), 0);
}
