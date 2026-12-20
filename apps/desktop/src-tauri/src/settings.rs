//! Persistent local settings, stored as JSON in the OS app-config dir.
//!
//! The unattended-access PIN is stored only as an Argon2id hash.

use opendesk_core::device::DeviceId;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

pub const DEFAULT_SIGNALING_URL: &str = "ws://127.0.0.1:8080/ws";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub device_id: DeviceId,
    pub device_name: String,
    #[serde(default)]
    pub pin_hash: Option<String>,
    #[serde(default)]
    pub unattended_enabled: bool,
    #[serde(default = "default_signaling")]
    pub signaling_url: String,
    #[serde(default = "default_theme")]
    pub theme: String,
}

fn default_signaling() -> String {
    DEFAULT_SIGNALING_URL.into()
}
fn default_theme() -> String {
    "system".into()
}

impl Settings {
    pub fn fresh(device_name: String) -> Self {
        Settings {
            device_id: DeviceId::generate(),
            device_name,
            pin_hash: None,
            unattended_enabled: false,
            signaling_url: default_signaling(),
            theme: default_theme(),
        }
    }
}

pub struct Store {
    path: PathBuf,
}

impl Store {
    pub fn new(dir: &Path) -> Self {
        Store {
            path: dir.join("settings.json"),
        }
    }

    /// Loads settings, creating them on first run.
    pub fn load_or_create(
        &self,
        default_name: impl FnOnce() -> String,
    ) -> std::io::Result<Settings> {
        match fs::read_to_string(&self.path) {
            Ok(text) => serde_json::from_str(&text)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let s = Settings::fresh(default_name());
                self.save(&s)?;
                Ok(s)
            }
            Err(e) => Err(e),
        }
    }

    /// Writes atomically: temp file, then rename.
    pub fn save(&self, s: &Settings) -> std::io::Result<()> {
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = self.path.with_extension("json.tmp");
        {
            let mut f = fs::File::create(&tmp)?;
            f.write_all(serde_json::to_string_pretty(s)?.as_bytes())?;
            f.sync_all()?;
        }
        fs::rename(tmp, &self.path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_stable_identity() {
        let dir =
            std::env::temp_dir().join(format!("opendesk-test-{}", DeviceId::generate().as_str()));
        let store = Store::new(&dir);
        let first = store.load_or_create(|| "Test PC".into()).unwrap();
        let second = store.load_or_create(|| "Other".into()).unwrap();
        assert_eq!(first.device_id, second.device_id);
        assert_eq!(second.device_name, "Test PC");
        assert!(!second.unattended_enabled);
        fs::remove_dir_all(dir).unwrap();
    }
}
