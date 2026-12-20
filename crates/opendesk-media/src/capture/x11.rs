//! Linux (X11) capture: RandR for the monitor layout, GetImage on the root window.
//! Unchanged frames are reported as `None` so the encoder can skip them.

use super::{platform, CaptureError, Capturer, MonitorInfo};
use crate::Frame;
use std::time::{Duration, Instant};
use x11rb::{
    connection::Connection,
    protocol::{
        randr::ConnectionExt as _,
        xproto::{ConnectionExt as _, ImageFormat},
    },
    rust_connection::RustConnection,
};

fn connect() -> Result<(RustConnection, usize), CaptureError> {
    x11rb::connect(None).map_err(platform)
}

pub fn monitors() -> Result<Vec<MonitorInfo>, CaptureError> {
    let (conn, screen) = connect()?;
    let root = conn.setup().roots[screen].clone();
    let reply = conn
        .randr_get_monitors(root.root, true)
        .map_err(platform)?
        .reply()
        .map_err(platform)?;
    let mut out: Vec<MonitorInfo> = reply
        .monitors
        .iter()
        .enumerate()
        .map(|(i, m)| MonitorInfo {
            id: i as u32,
            name: conn
                .get_atom_name(m.name)
                .ok()
                .and_then(|c| c.reply().ok())
                .map(|r| String::from_utf8_lossy(&r.name).into_owned())
                .unwrap_or_else(|| format!("Display {}", i + 1)),
            x: m.x as i32,
            y: m.y as i32,
            width: m.width as u32,
            height: m.height as u32,
            primary: m.primary,
            scale_factor: 1.0,
        })
        .collect();
    if out.is_empty() {
        // No RandR monitors (e.g. a bare Xvfb): treat the whole screen as one.
        out.push(MonitorInfo {
            id: 0,
            name: "Screen".into(),
            x: 0,
            y: 0,
            width: root.width_in_pixels as u32,
            height: root.height_in_pixels as u32,
            primary: true,
            scale_factor: 1.0,
        });
    }
    if !out.iter().any(|m| m.primary) {
        out[0].primary = true;
    }
    Ok(out)
}

pub struct X11Capturer {
    info: MonitorInfo,
    conn: RustConnection,
    root: u32,
    last: Vec<u8>,
    last_at: Option<Instant>,
}

impl X11Capturer {
    pub fn open(id: u32) -> Result<Self, CaptureError> {
        let info = monitors()?
            .into_iter()
            .find(|m| m.id == id)
            .ok_or(CaptureError::NoSuchMonitor(id))?;
        let (conn, screen) = connect()?;
        let root = conn.setup().roots[screen].root;
        Ok(X11Capturer {
            info,
            conn,
            root,
            last: Vec::new(),
            last_at: None,
        })
    }
}

impl Capturer for X11Capturer {
    fn monitor(&self) -> &MonitorInfo {
        &self.info
    }

    fn next_frame(&mut self, timeout: Duration) -> Result<Option<Frame>, CaptureError> {
        super::poll_pace(&mut self.last_at, timeout);
        let m = &self.info;
        let img = self
            .conn
            .get_image(
                ImageFormat::Z_PIXMAP,
                self.root,
                m.x as i16,
                m.y as i16,
                m.width as u16,
                m.height as u16,
                !0,
            )
            .map_err(platform)?
            .reply()
            .map_err(platform)?;
        let expected = (m.width * m.height * 4) as usize;
        if img.depth < 24 || img.data.len() < expected {
            return Err(CaptureError::Platform(format!(
                "unsupported X11 visual: depth {}, {} bytes",
                img.depth,
                img.data.len()
            )));
        }
        // 24/32-bit ZPixmap on little-endian is already BGRX.
        let mut px = img.data;
        px.truncate(expected);
        if px == self.last {
            return Ok(None);
        }
        self.last.clone_from(&px);
        Ok(Some(Frame::new(m.width, m.height, px)))
    }
}
