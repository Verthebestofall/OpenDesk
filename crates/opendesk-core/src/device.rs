//! Device identity: a random, stable identifier plus a user-chosen name.

use rand::{rngs::OsRng, RngCore};
use serde::{Deserialize, Serialize};

pub const MAX_NAME_LEN: usize = 64;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum DeviceError {
    #[error("device name must be 1-{MAX_NAME_LEN} characters")]
    InvalidName,
    #[error("device id is malformed")]
    InvalidId,
}

/// 128-bit random device id, hex-encoded.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct DeviceId(String);

impl DeviceId {
    pub fn generate() -> Self {
        let mut bytes = [0u8; 16];
        OsRng.fill_bytes(&mut bytes);
        DeviceId(bytes.iter().map(|b| format!("{b:02x}")).collect())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Short form for display, e.g. `3f9a-c210`.
    pub fn short(&self) -> String {
        format!("{}-{}", &self.0[0..4], &self.0[4..8])
    }
}

impl TryFrom<String> for DeviceId {
    type Error = DeviceError;
    fn try_from(s: String) -> Result<Self, Self::Error> {
        if s.len() == 32
            && s.bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        {
            Ok(DeviceId(s))
        } else {
            Err(DeviceError::InvalidId)
        }
    }
}

impl From<DeviceId> for String {
    fn from(d: DeviceId) -> String {
        d.0
    }
}

/// Trims and validates a user-supplied device name.
pub fn validate_name(name: &str) -> Result<String, DeviceError> {
    let trimmed = name.trim();
    let count = trimmed.chars().count();
    if count == 0 || count > MAX_NAME_LEN || trimmed.chars().any(char::is_control) {
        return Err(DeviceError::InvalidName);
    }
    Ok(trimmed.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_random_hex() {
        let a = DeviceId::generate();
        let b = DeviceId::generate();
        assert_ne!(a, b);
        assert_eq!(a.as_str().len(), 32);
        assert_eq!(a.short().len(), 9);
        let back: DeviceId = serde_json::from_str(&serde_json::to_string(&a).unwrap()).unwrap();
        assert_eq!(back, a);
    }

    #[test]
    fn rejects_bad_ids() {
        assert!(DeviceId::try_from("xyz".to_string()).is_err());
        assert!(DeviceId::try_from("A".repeat(32)).is_err());
    }

    #[test]
    fn names() {
        assert_eq!(validate_name("  Office PC "), Ok("Office PC".into()));
        assert_eq!(validate_name("   "), Err(DeviceError::InvalidName));
        assert_eq!(
            validate_name(&"x".repeat(65)),
            Err(DeviceError::InvalidName)
        );
        assert_eq!(validate_name("bad\nname"), Err(DeviceError::InvalidName));
    }
}
