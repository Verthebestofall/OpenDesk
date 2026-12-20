//! Monitor enumeration on Windows and macOS via `xcap`, and polling capture on macOS.

use super::{platform, CaptureError, MonitorInfo};
#[cfg(target_os = "macos")]
use {
    super::Capturer,
    crate::Frame,
    std::time::{Duration, Instant},
};

pub fn monitors() -> Result<Vec<MonitorInfo>, CaptureError> {
    Ok(native()?.into_iter().map(|(info, _)| info).collect())
}

fn native() -> Result<Vec<(MonitorInfo, xcap::Monitor)>, CaptureError> {
    let mut out = Vec::new();
    for (i, m) in xcap::Monitor::all()
        .map_err(platform)?
        .into_iter()
        .enumerate()
    {
        let info = MonitorInfo {
            id: i as u32,
            name: m
                .friendly_name()
                .or_else(|_| m.name())
                .unwrap_or_else(|_| format!("Display {}", i + 1)),
            x: m.x().map_err(platform)?,
            y: m.y().map_err(platform)?,
            width: m.width().map_err(platform)?,
            height: m.height().map_err(platform)?,
            primary: m.is_primary().unwrap_or(i == 0),
            scale_factor: m.scale_factor().unwrap_or(1.0),
        };
        out.push((info, m));
    }
    Ok(out)
}

#[cfg(windows)]
/// The monitor's info and its OS device name (`\\.\DISPLAY1` on Windows).
pub fn find(id: u32) -> Result<(MonitorInfo, String), CaptureError> {
    let (info, m) = native()?
        .into_iter()
        .find(|(i, _)| i.id == id)
        .ok_or(CaptureError::NoSuchMonitor(id))?;
    Ok((info, m.name().map_err(platform)?))
}

#[cfg(target_os = "macos")]
pub struct XcapCapturer {
    info: MonitorInfo,
    monitor: xcap::Monitor,
    last: Vec<u8>,
    last_at: Option<Instant>,
}

#[cfg(target_os = "macos")]
impl XcapCapturer {
    pub fn open(id: u32) -> Result<Self, CaptureError> {
        let (info, monitor) = native()?
            .into_iter()
            .find(|(i, _)| i.id == id)
            .ok_or(CaptureError::NoSuchMonitor(id))?;
        Ok(XcapCapturer {
            info,
            monitor,
            last: Vec::new(),
            last_at: None,
        })
    }
}

#[cfg(target_os = "macos")]
impl Capturer for XcapCapturer {
    fn monitor(&self) -> &MonitorInfo {
        &self.info
    }

    fn next_frame(&mut self, timeout: Duration) -> Result<Option<Frame>, CaptureError> {
        super::poll_pace(&mut self.last_at, timeout);
        let img = self.monitor.capture_image().map_err(platform)?;
        let (w, h) = (img.width(), img.height());
        let mut px = img.into_raw();
        if px == self.last {
            return Ok(None);
        }
        self.last.clone_from(&px);
        for p in px.chunks_exact_mut(4) {
            p.swap(0, 2); // RGBA -> BGRA
        }
        Ok(Some(Frame::new(w, h, px)))
    }
}
