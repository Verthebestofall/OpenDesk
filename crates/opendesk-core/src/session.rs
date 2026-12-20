//! Messages on the reliable, ordered "control" data channel of a live session.
//! JSON, one message per data-channel message, at most [`MAX_CONTROL_BYTES`].

use serde::{Deserialize, Serialize};

pub const SESSION_VERSION: u32 = 1;
pub const MAX_CONTROL_BYTES: usize = 256 * 1024;
/// Clipboard text above this size is not synced.
pub const MAX_CLIPBOARD_BYTES: usize = 128 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Control {
    /// Viewer → host, first message of an unattended connection: the host's PIN. Sent
    /// inside the encrypted WebRTC channel, never through the signaling server.
    Auth {
        pin: String,
    },
    /// Host → viewer: the answer to `Auth`. On failure the host closes the connection.
    AuthResult {
        ok: bool,
        message: String,
    },
    /// Viewer → host, first message (after `Auth` when unattended).
    Hello {
        version: u32,
        viewer_name: String,
    },
    /// Host → viewer: what is being shown and what the viewer may do.
    HostInfo {
        host_name: String,
        monitors: Vec<Monitor>,
        active_monitor: u32,
        /// Host decided the viewer may only watch.
        view_only: bool,
        /// The host's unattended access code, when it has unattended access on, so the
        /// viewer can save this computer for later.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        access_code: Option<String>,
    },
    RequestKeyframe,
    Input {
        event: InputEvent,
    },
    SelectMonitor {
        id: u32,
    },
    /// Viewer → host: requested stream quality. The host clamps it.
    Quality {
        bitrate_kbps: u32,
        max_fps: u32,
    },
    /// Round-trip time probe. The other side echoes `t` back in `Pong`.
    Ping {
        t: u64,
    },
    Pong {
        t: u64,
    },
    /// Host → viewer: encoder-side statistics, once a second.
    Stats {
        fps: f32,
        bitrate_kbps: u32,
        encode_ms: f32,
        capture_ms: f32,
        width: u32,
        height: u32,
    },
    Clipboard {
        text: String,
    },
    /// Either side is ending the session.
    Bye {
        reason: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Monitor {
    pub id: u32,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub primary: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MouseButton {
    Left,
    Right,
    Middle,
    Back,
    Forward,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum InputEvent {
    /// Absolute position on the shown monitor, 0.0–1.0 on each axis.
    MouseMove {
        x: f32,
        y: f32,
    },
    MouseButton {
        button: MouseButton,
        down: bool,
    },
    /// Scroll in wheel "lines"; positive `dy` scrolls down.
    Wheel {
        dx: f32,
        dy: f32,
    },
    /// A physical key, named by the W3C `KeyboardEvent.code` value ("KeyA", "Enter").
    Key {
        code: String,
        down: bool,
    },
    /// Text that has no physical key (IME, emoji, mobile keyboards).
    Text {
        text: String,
    },
    /// Release every pressed key and button (viewer lost focus).
    ReleaseAll,
}

impl Control {
    pub fn encode(&self) -> Vec<u8> {
        serde_json::to_vec(self).expect("control messages always serialize")
    }

    pub fn decode(b: &[u8]) -> Option<Control> {
        if b.len() > MAX_CONTROL_BYTES {
            return None;
        }
        serde_json::from_slice(b).ok()
    }
}

impl InputEvent {
    /// Rejects values a well-behaved viewer never sends, before they reach the OS.
    pub fn is_valid(&self) -> bool {
        match self {
            InputEvent::MouseMove { x, y } => x.is_finite() && y.is_finite(),
            InputEvent::Wheel { dx, dy } => {
                dx.is_finite() && dy.is_finite() && dx.abs() <= 100.0 && dy.abs() <= 100.0
            }
            InputEvent::Key { code, .. } => code.len() <= 32,
            InputEvent::Text { text } => !text.is_empty() && text.len() <= 1024,
            InputEvent::MouseButton { .. } | InputEvent::ReleaseAll => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_format_is_stable() {
        let m = Control::Input {
            event: InputEvent::Key {
                code: "KeyA".into(),
                down: true,
            },
        };
        assert_eq!(
            String::from_utf8(m.encode()).unwrap(),
            r#"{"type":"input","event":{"kind":"key","code":"KeyA","down":true}}"#
        );
        assert_eq!(Control::decode(&m.encode()), Some(m));
        let p = Control::Ping { t: 5 };
        assert_eq!(
            String::from_utf8(p.encode()).unwrap(),
            r#"{"type":"ping","t":5}"#
        );
    }

    #[test]
    fn rejects_garbage_and_oversized_messages() {
        assert_eq!(Control::decode(b"{\"type\":\"nope\"}"), None);
        assert_eq!(Control::decode(&vec![b' '; MAX_CONTROL_BYTES + 1]), None);
    }

    #[test]
    fn input_validation() {
        assert!(InputEvent::MouseMove { x: 0.5, y: 0.5 }.is_valid());
        assert!(!InputEvent::MouseMove {
            x: f32::NAN,
            y: 0.0
        }
        .is_valid());
        assert!(!InputEvent::Wheel { dx: 0.0, dy: 1e9 }.is_valid());
        assert!(!InputEvent::Text {
            text: String::new()
        }
        .is_valid());
    }
}
