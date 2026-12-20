//! Live remote-desktop sessions: the WebRTC link, the host loop (capture → encode →
//! send, receive → inject input) and the viewer side (receive → reassemble → display).

pub mod auth;
pub mod host;
pub mod input;
pub mod keymap;
pub mod peer;
pub mod signaling;
pub mod viewer;
