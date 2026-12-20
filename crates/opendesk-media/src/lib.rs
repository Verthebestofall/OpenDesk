//! Media pipeline for OpenDesk Remote: screen capture, H.264 encode and decode.
//!
//! Platform code sits behind [`capture::Capturer`], so the rest of the app never touches
//! a platform API directly. Windows uses DXGI Desktop Duplication; other platforms use
//! `xcap` (X11 / Wayland portal / ScreenCaptureKit).

pub mod capture;
pub mod codec;
pub mod frame;

pub use frame::Frame;
