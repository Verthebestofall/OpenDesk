//! Persistent local settings, stored as JSON in the OS app-config dir.
//!
//! The unattended-access PIN is stored only as an Argon2id hash.

use opendesk_core::{device::DeviceId, unattended::TrustedDevice};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

/// Empty means "use the connection server built into the app" (local network).
pub const DEFAULT_SIGNALING_URL: &str = "";
/// The default from v0.1.0, which pointed at a server most people never ran.
const OLD_DEFAULT_SIGNALING_URL: &str = "ws://127.0.0.1:8080/ws";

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
    /// Install new releases automatically when the app starts. On by default; the app
    /// always shows a visible notice while it updates.
    #[serde(default = "default_true")]
    pub auto_update: bool,
    /// STUN/TURN URLs, comma-separated. Empty: local-network connections only, and no
    /// third party learns this computer's address.
    #[serde(default)]
    pub ice_servers: String,
    /// Copy and paste between the two computers during a session.
    #[serde(default = "default_true")]
    pub sync_clipboard: bool,
    /// Devices allowed to use unattended access to this computer (with the PIN).
    #[serde(default)]
    pub trusted_devices: Vec<TrustedDevice>,
    /// Other computers this one can connect to unattended.
    #[serde(default)]
    pub saved_computers: Vec<SavedComputer>,
}

/// A computer saved on the viewer side for unattended access. The fingerprint pins its
/// identity: the PIN is only sent to a computer that proves it holds the same key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedComputer {
    pub name: String,
    pub fingerprint: String,
    pub access_code: String,
    /// Network address for the built-in server; empty when a configured server is used.
    #[serde(default)]
    pub address: String,
    pub added_ms: u64,
}

fn default_signaling() -> String {
    DEFAULT_SIGNALING_URL.into()
}
fn default_theme() -> String {
    "system".into()
}
fn default_true() -> bool {
    true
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
            auto_update: true,
            ice_servers: String::new(),
            sync_clipboard: true,
            trusted_devices: Vec::new(),
            saved_computers: Vec::new(),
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
            Ok(text) => {
                let mut s: Settings = serde_json::from_str(&text)
                    .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
                if s.signaling_url == OLD_DEFAULT_SIGNALING_URL {
                    s.signaling_url = DEFAULT_SIGNALING_URL.into();
                }
                Ok(s)
            }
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
        assert!(second.auto_update);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn older_settings_files_default_to_auto_update() {
        let old = r#"{"deviceId":"0123456789abcdef0123456789abcdef","deviceName":"Old PC"}"#;
        let s: Settings = serde_json::from_str(old).unwrap();
        assert!(s.auto_update);
        assert_eq!(s.ice_servers, "");
        assert!(s.trusted_devices.is_empty() && s.saved_computers.is_empty());
    }

    #[test]
    fn old_default_server_migrates_to_built_in() {
        let dir =
            std::env::temp_dir().join(format!("opendesk-test-{}", DeviceId::generate().as_str()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("settings.json"),
            r#"{"deviceId":"0123456789abcdef0123456789abcdef","deviceName":"PC","signalingUrl":"ws://127.0.0.1:8080/ws"}"#,
        )
        .unwrap();
        let s = Store::new(&dir).load_or_create(|| "x".into()).unwrap();
        assert_eq!(s.signaling_url, "");
        fs::remove_dir_all(dir).unwrap();
    }
}
