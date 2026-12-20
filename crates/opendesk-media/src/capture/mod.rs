//! Screen capture behind one trait.

use crate::Frame;
use serde::Serialize;
use std::time::Duration;

#[cfg(windows)]
mod dxgi;
#[cfg(target_os = "linux")]
mod x11;
#[cfg(not(target_os = "linux"))]
mod xcap_backend;

#[derive(Debug, thiserror::Error)]
pub enum CaptureError {
    #[error("no monitor with id {0}")]
    NoSuchMonitor(u32),
    /// The display mode changed or the desktop switched (e.g. a UAC prompt). Re-open.
    #[error("capture access lost; reopen the capturer")]
    AccessLost,
    #[error("capture failed: {0}")]
    Platform(String),
}

/// A display that can be captured. `x`/`y` are its position on the virtual desktop,
/// needed to map remote mouse input onto the right screen.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MonitorInfo {
    pub id: u32,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub primary: bool,
    pub scale_factor: f32,
}

pub trait Capturer: Send {
    fn monitor(&self) -> &MonitorInfo;

    /// Waits up to `timeout` for the screen to change. `Ok(None)` means nothing changed,
    /// which lets callers skip encoding identical frames.
    fn next_frame(&mut self, timeout: Duration) -> Result<Option<Frame>, CaptureError>;
}

/// Lists the displays, primary first.
pub fn monitors() -> Result<Vec<MonitorInfo>, CaptureError> {
    #[cfg(target_os = "linux")]
    let mut list = x11::monitors()?;
    #[cfg(not(target_os = "linux"))]
    let mut list = xcap_backend::monitors()?;
    list.sort_by_key(|m| (!m.primary, m.id));
    Ok(list)
}

/// Opens a capturer for the monitor with this id (from [`monitors`]).
pub fn open(monitor_id: u32) -> Result<Box<dyn Capturer>, CaptureError> {
    #[cfg(target_os = "linux")]
    {
        Ok(Box::new(x11::X11Capturer::open(monitor_id)?))
    }
    #[cfg(windows)]
    {
        let (info, device) = xcap_backend::find(monitor_id)?;
        Ok(Box::new(dxgi::DxgiCapturer::new(info, &device)?))
    }
    #[cfg(target_os = "macos")]
    {
        Ok(Box::new(xcap_backend::XcapCapturer::open(monitor_id)?))
    }
}

pub(crate) fn platform(e: impl std::fmt::Display) -> CaptureError {
    CaptureError::Platform(e.to_string())
}

/// Paces polling backends to the caller's interval so an idle screen doesn't spin a core.
#[allow(dead_code)]
pub(crate) fn poll_pace(last_at: &mut Option<std::time::Instant>, interval: Duration) {
    if let Some(at) = *last_at {
        let since = at.elapsed();
        if since < interval {
            std::thread::sleep(interval - since);
        }
    }
    *last_at = Some(std::time::Instant::now());
}
