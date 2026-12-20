//! Applies a viewer's input on the host. Only ever called for an approved, live
//! session that is not view-only; see `host.rs`.

use crate::keymap::{self, WinKey};
use enigo::{Axis, Button, Coordinate, Direction, Enigo, Keyboard, Mouse, Settings};
use opendesk_core::session::{InputEvent, MouseButton};
use opendesk_media::capture::MonitorInfo;
use std::collections::HashSet;

pub trait Injector: Send {
    fn apply(&mut self, monitor: &MonitorInfo, ev: &InputEvent) -> Result<(), String>;
}

pub struct OsInjector {
    enigo: Enigo,
    keys_down: HashSet<String>,
    buttons_down: HashSet<MouseButton>,
}

impl OsInjector {
    pub fn new() -> Result<Self, String> {
        let settings = Settings {
            // enigo's default adds a delay after each event on Linux; we want none.
            linux_delay: 0,
            release_keys_when_dropped: true,
            ..Default::default()
        };
        let enigo = Enigo::new(&settings).map_err(|e| e.to_string())?;
        Ok(OsInjector {
            enigo,
            keys_down: HashSet::new(),
            buttons_down: HashSet::new(),
        })
    }

    fn key(&mut self, code: &str, down: bool) -> Result<(), String> {
        let Some(k) = keymap::lookup(code) else {
            return Ok(());
        }; // unknown keys are ignored
        let dir = if down {
            Direction::Press
        } else {
            Direction::Release
        };
        let r = if cfg!(windows) {
            match k.windows {
                WinKey::Scan(s) => self.enigo.raw(s, dir),
                WinKey::Vk(v) => {
                    #[cfg(windows)]
                    let key = enigo::Key::Other(v);
                    #[cfg(not(windows))]
                    let key = {
                        let _ = v;
                        enigo::Key::Other(0)
                    };
                    self.enigo.key(key, dir)
                }
            }
        } else {
            self.enigo.raw(k.evdev + 8, dir)
        };
        if down {
            self.keys_down.insert(code.to_string());
        } else {
            self.keys_down.remove(code);
        }
        r.map_err(|e| e.to_string())
    }
}

fn button(b: MouseButton) -> Button {
    match b {
        MouseButton::Left => Button::Left,
        MouseButton::Right => Button::Right,
        MouseButton::Middle => Button::Middle,
        MouseButton::Back => Button::Back,
        MouseButton::Forward => Button::Forward,
    }
}

/// Maps a 0–1 position on the shown monitor to virtual-desktop pixels.
pub fn to_pixels(m: &MonitorInfo, x: f32, y: f32) -> (i32, i32) {
    let x = x.clamp(0.0, 1.0);
    let y = y.clamp(0.0, 1.0);
    let px = m.x + ((m.width.saturating_sub(1)) as f32 * x).round() as i32;
    let py = m.y + ((m.height.saturating_sub(1)) as f32 * y).round() as i32;
    (px, py)
}

impl Injector for OsInjector {
    fn apply(&mut self, monitor: &MonitorInfo, ev: &InputEvent) -> Result<(), String> {
        let e = |r: enigo::InputResult<()>| r.map_err(|e| e.to_string());
        match ev {
            InputEvent::MouseMove { x, y } => {
                let (px, py) = to_pixels(monitor, *x, *y);
                e(self.enigo.move_mouse(px, py, Coordinate::Abs))
            }
            InputEvent::MouseButton { button: b, down } => {
                if *down {
                    self.buttons_down.insert(*b);
                } else {
                    self.buttons_down.remove(b);
                }
                e(self.enigo.button(
                    button(*b),
                    if *down {
                        Direction::Press
                    } else {
                        Direction::Release
                    },
                ))
            }
            InputEvent::Wheel { dx, dy } => {
                if dy.abs() >= 0.5 {
                    e(self.enigo.scroll(dy.round() as i32, Axis::Vertical))?;
                }
                if dx.abs() >= 0.5 {
                    e(self.enigo.scroll(dx.round() as i32, Axis::Horizontal))?;
                }
                Ok(())
            }
            InputEvent::Key { code, down } => self.key(code, *down),
            InputEvent::Text { text } => e(self.enigo.text(text)),
            InputEvent::ReleaseAll => {
                for code in std::mem::take(&mut self.keys_down) {
                    let _ = self.key(&code, false);
                }
                for b in std::mem::take(&mut self.buttons_down) {
                    let _ = self.enigo.button(button(b), Direction::Release);
                }
                Ok(())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_normalized_positions_onto_the_monitor() {
        let m = MonitorInfo {
            id: 1,
            name: "B".into(),
            x: 1920,
            y: -200,
            width: 1280,
            height: 1024,
            primary: false,
            scale_factor: 1.0,
        };
        assert_eq!(to_pixels(&m, 0.0, 0.0), (1920, -200));
        assert_eq!(to_pixels(&m, 1.0, 1.0), (1920 + 1279, -200 + 1023));
        assert_eq!(to_pixels(&m, 2.0, -1.0), (1920 + 1279, -200));
    }
}
