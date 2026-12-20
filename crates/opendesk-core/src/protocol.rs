//! Messages exchanged with the signaling server over WebSocket (JSON).
//!
//! The signaling server only introduces peers. It forwards `Signal`
//! payloads (WebRTC SDP offers/answers and ICE candidates) between the two
//! members of a session without interpreting them. Media and input never
//! pass through it; they travel over an end-to-end encrypted WebRTC
//! connection (DTLS-SRTP), directly or via a TURN relay.

use crate::support_code::Code;
use serde::{Deserialize, Serialize};

/// Bump on any incompatible change.
pub const PROTOCOL_VERSION: u32 = 1;
/// Largest accepted message, in bytes. SDP blobs are a few KB.
pub const MAX_MESSAGE_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMessage {
    /// Host announces a support code it generated and waits for a peer.
    Host { version: u32, code: Code },
    /// Client asks to join the session identified by a support code.
    Join { version: u32, code: Code },
    /// Host's decision on the pending join request.
    Decision { approved: bool },
    /// Opaque WebRTC signaling payload for the other peer.
    Signal { payload: serde_json::Value },
    /// Leave the session.
    Leave,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage {
    /// Host's code is registered.
    Hosting {
        expires_in_secs: u64,
    },
    /// Sent to the host: someone wants to connect. The host must approve.
    JoinRequest,
    /// Sent to the client: waiting for the host to approve.
    AwaitingApproval,
    /// Sent to both: the host approved; start WebRTC negotiation.
    Paired,
    /// Sent to the client: the host declined.
    Rejected,
    /// Forwarded signaling payload from the other peer.
    Signal {
        payload: serde_json::Value,
    },
    /// The other peer left or disconnected.
    PeerLeft,
    Error {
        code: ErrorCode,
        message: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    UnsupportedVersion,
    BadMessage,
    UnknownCode,
    CodeInUse,
    SessionFull,
    RateLimited,
    NotPaired,
    TooLarge,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_format_is_stable() {
        let m = ClientMessage::Join {
            version: 1,
            code: Code::parse("123412341234").unwrap(),
        };
        assert_eq!(
            serde_json::to_string(&m).unwrap(),
            r#"{"type":"join","version":1,"code":"123412341234"}"#
        );
        let e = ServerMessage::Error {
            code: ErrorCode::RateLimited,
            message: "slow down".into(),
        };
        assert_eq!(
            serde_json::to_string(&e).unwrap(),
            r#"{"type":"error","code":"rate_limited","message":"slow down"}"#
        );
    }

    #[test]
    fn invalid_code_is_rejected_at_parse_time() {
        let bad = r#"{"type":"join","version":1,"code":"12"}"#;
        assert!(serde_json::from_str::<ClientMessage>(bad).is_err());
    }
}
