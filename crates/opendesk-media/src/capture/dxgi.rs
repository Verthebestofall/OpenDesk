//! Windows capture with DXGI Desktop Duplication: the GPU tells us when the desktop
//! changed, so an idle screen costs almost nothing.

use super::{platform, CaptureError, Capturer, MonitorInfo};
use crate::{frame::unpad, Frame};
use std::time::Duration;
use windows_capture::{
    d3d11::StagingTexture,
    dxgi_duplication_api::{DxgiDuplicationApi, DxgiDuplicationFormat, Error as DupError},
    monitor::Monitor,
};

pub struct DxgiCapturer {
    info: MonitorInfo,
    dup: Option<DxgiDuplicationApi>,
    staging: Option<StagingTexture>,
    scratch: Vec<u8>,
}

// The D3D11 device and duplication interfaces are free-threaded; the capturer is only
// ever used from one thread at a time.
unsafe impl Send for DxgiCapturer {}

impl DxgiCapturer {
    pub fn new(info: MonitorInfo, device_name: &str) -> Result<Self, CaptureError> {
        let monitor = Monitor::enumerate()
            .map_err(platform)?
            .into_iter()
            .find(|m| m.device_name().map(|n| n == device_name).unwrap_or(false))
            .ok_or(CaptureError::NoSuchMonitor(info.id))?;
        let dup = DxgiDuplicationApi::new_options(monitor, &[DxgiDuplicationFormat::Bgra8])
            .map_err(platform)?;
        Ok(DxgiCapturer {
            info,
            dup: Some(dup),
            staging: None,
            scratch: Vec::new(),
        })
    }
}

impl Capturer for DxgiCapturer {
    fn monitor(&self) -> &MonitorInfo {
        &self.info
    }

    fn next_frame(&mut self, timeout: Duration) -> Result<Option<Frame>, CaptureError> {
        let dup = self.dup.as_mut().ok_or(CaptureError::AccessLost)?;
        let mut frame = match dup.acquire_next_frame(timeout.as_millis() as u32) {
            Ok(f) => f,
            Err(DupError::Timeout) => return Ok(None),
            Err(DupError::AccessLost) => {
                // Desktop switch or mode change: try to recreate once.
                let old = self.dup.take().ok_or(CaptureError::AccessLost)?;
                self.staging = None;
                self.dup = Some(
                    old.recreate_options(&[DxgiDuplicationFormat::Bgra8])
                        .map_err(|_| CaptureError::AccessLost)?,
                );
                return Ok(None);
            }
            Err(e) => return Err(platform(e)),
        };
        // Mouse-only updates have LastPresentTime == 0: the image itself didn't change.
        if frame.frame_info().LastPresentTime == 0 && self.staging.is_some() {
            return Ok(None);
        }
        let (w, h) = (frame.width(), frame.height());
        let desc = *frame.texture_desc();
        let stale = self
            .staging
            .as_ref()
            .map(|s| {
                let d = s.desc();
                d.Width != w || d.Height != h
            })
            .unwrap_or(true);
        if stale {
            self.staging =
                Some(StagingTexture::new(frame.device(), w, h, desc.Format).map_err(platform)?);
        }
        let staging = self.staging.as_mut().expect("staging texture exists");
        let buf = frame.buffer_with(staging).map_err(platform)?;
        let stride = buf.row_pitch() as usize;
        let mut buf = buf;
        let raw = buf.as_raw_buffer();
        unpad(w, h, stride, raw, &mut self.scratch);
        Ok(Some(Frame::new(w, h, std::mem::take(&mut self.scratch))))
    }
}
