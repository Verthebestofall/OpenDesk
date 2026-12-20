use opendesk_signaling::{serve, Config};
use std::net::SocketAddr;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();

    let bind: SocketAddr = std::env::var("OPENDESK_BIND")
        .unwrap_or_else(|_| "0.0.0.0:8080".into())
        .parse()
        .expect("OPENDESK_BIND must be host:port");

    let listener = tokio::net::TcpListener::bind(bind).await.expect("bind");
    tracing::info!(
        "OpenDesk signaling listening on {}",
        listener.local_addr().unwrap()
    );
    serve(listener, Config::default()).await;
}
