//! The PIN exchange that opens an unattended session, run over the encrypted control
//! channel before any video flows or any input is accepted.

use crate::peer::{Peer, PeerEvent};
use opendesk_core::session::Control;
use std::time::Duration;

const AUTH_TIMEOUT: Duration = Duration::from_secs(15);

/// Host side. `check(fingerprint, pin)` decides; the viewer is told the outcome, and on
/// failure the connection is closed.
pub async fn host_auth(
    peer: &mut Peer,
    check: impl FnOnce(&str, &str) -> Result<(), String>,
) -> Result<(), String> {
    let pin = tokio::time::timeout(AUTH_TIMEOUT, async {
        match peer.events.recv().await {
            Some(PeerEvent::Control(Control::Auth { pin })) => Ok(pin),
            Some(PeerEvent::Control(_)) | Some(PeerEvent::Video(_)) => {
                Err("expected a PIN first".to_string())
            }
            None | Some(PeerEvent::Closed) => Err("the viewer left".to_string()),
        }
    })
    .await
    .map_err(|_| "no PIN received".to_string())??;
    let fingerprint = peer.remote_fingerprint().to_string();
    let result = check(&fingerprint, &pin);
    let (ok, message) = match &result {
        Ok(()) => (true, String::new()),
        Err(e) => (false, e.clone()),
    };
    let _ = peer
        .send_control(&Control::AuthResult { ok, message })
        .await;
    if !ok {
        // Let the message reach the viewer before closing.
        tokio::time::sleep(Duration::from_millis(300)).await;
        peer.close().await;
    }
    result
}

/// Viewer side: send the PIN and wait for the host's answer.
pub async fn viewer_auth(peer: &mut Peer, pin: &str) -> Result<(), String> {
    peer.send_control(&Control::Auth {
        pin: pin.to_string(),
    })
    .await
    .map_err(|e| e.to_string())?;
    tokio::time::timeout(AUTH_TIMEOUT, async {
        loop {
            match peer.events.recv().await {
                Some(PeerEvent::Control(Control::AuthResult { ok: true, .. })) => return Ok(()),
                Some(PeerEvent::Control(Control::AuthResult { ok: false, message })) => {
                    return Err(message)
                }
                Some(_) => continue,
                None => return Err("the other computer closed the connection".to_string()),
            }
        }
    })
    .await
    .map_err(|_| "the other computer didn't answer".to_string())?
}
