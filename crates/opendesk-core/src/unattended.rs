//! Unattended access to your own computers: a connection without anyone clicking
//! Allow. It needs **both** a trusted device (its DTLS certificate fingerprint, which
//! the WebRTC handshake authenticates) **and** the host's PIN (checked against an
//! Argon2id hash), with brute-force lockout. Off by default; turning it on needs a PIN
//! and explicit consent.

use crate::{pin, ratelimit::AttemptLimiter, support_code::Code};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::time::Instant;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrustedDevice {
    pub name: String,
    /// `sha-256 AB:CD:…` as it appears in SDP, lower-cased.
    pub fingerprint: String,
    pub added_ms: u64,
}

/// The stable 12-digit code this computer listens on for unattended connections,
/// derived from its device id (not secret: the PIN and device trust protect it).
pub fn access_code(device_id: &str) -> Code {
    let d = Sha256::digest(format!("opendesk-access-code:{device_id}").as_bytes());
    let n = u64::from_be_bytes(d[..8].try_into().expect("8 bytes")) % 1_000_000_000_000;
    Code::parse(&format!("{n:012}")).expect("12 digits")
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AuthError {
    #[error("unattended access is turned off on that computer")]
    Disabled,
    #[error("this device isn't trusted by that computer. Connect once with a support code and choose \"Trust this device\" there")]
    UntrustedDevice,
    #[error("wrong PIN")]
    WrongPin,
    #[error("too many wrong PINs. Try again in {0} seconds")]
    LockedOut(u64),
}

pub struct UnattendedPolicy<'a> {
    pub enabled: bool,
    pub pin_hash: Option<&'a str>,
    pub trusted: &'a [TrustedDevice],
}

/// Decides an unattended connection attempt. Failures are counted per device
/// fingerprint *and* globally (key ""), so neither one device nor many can grind PINs.
pub fn authorize(
    policy: &UnattendedPolicy<'_>,
    fingerprint: &str,
    pin_attempt: &str,
    limiter: &mut AttemptLimiter<String>,
    now: Instant,
) -> Result<(), AuthError> {
    let (Some(hash), true) = (policy.pin_hash, policy.enabled) else {
        return Err(AuthError::Disabled);
    };
    let fingerprint = fingerprint.to_ascii_lowercase();
    for key in [fingerprint.clone(), String::new()] {
        if let Err(wait) = limiter.check(&key, now) {
            return Err(AuthError::LockedOut(wait.as_secs().max(1)));
        }
    }
    let trusted = policy.trusted.iter().any(|t| t.fingerprint == fingerprint);
    // Always run the hash, so timing doesn't reveal whether the device was trusted.
    let pin_ok = pin::verify(pin_attempt, hash).unwrap_or(false);
    if trusted && pin_ok {
        limiter.record_success(&fingerprint);
        return Ok(());
    }
    limiter.record_failure(&fingerprint, now);
    limiter.record_failure(&String::new(), now);
    Err(if trusted {
        AuthError::WrongPin
    } else {
        AuthError::UntrustedDevice
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ratelimit::LimiterConfig;

    fn setup() -> (String, Vec<TrustedDevice>) {
        let hash = pin::hash("482913").unwrap();
        let trusted = vec![TrustedDevice {
            name: "Laptop".into(),
            fingerprint: "sha-256 aa:bb".into(),
            added_ms: 0,
        }];
        (hash, trusted)
    }

    #[test]
    fn access_code_is_stable_and_valid() {
        assert_eq!(access_code("abc"), access_code("abc"));
        assert_ne!(access_code("abc"), access_code("abd"));
        assert_eq!(access_code("abc").as_str().len(), 12);
    }

    #[test]
    fn needs_trusted_device_and_pin_and_enabled() {
        let (hash, trusted) = setup();
        let mut lim = AttemptLimiter::new(LimiterConfig::default());
        let now = Instant::now();
        let on = UnattendedPolicy {
            enabled: true,
            pin_hash: Some(&hash),
            trusted: &trusted,
        };
        assert_eq!(
            authorize(&on, "SHA-256 AA:BB", "482913", &mut lim, now),
            Ok(())
        );
        assert_eq!(
            authorize(&on, "sha-256 cc:dd", "482913", &mut lim, now),
            Err(AuthError::UntrustedDevice)
        );
        assert_eq!(
            authorize(&on, "sha-256 aa:bb", "000000", &mut lim, now),
            Err(AuthError::WrongPin)
        );
        let off = UnattendedPolicy {
            enabled: false,
            ..on
        };
        assert_eq!(
            authorize(&off, "sha-256 aa:bb", "482913", &mut lim, now),
            Err(AuthError::Disabled)
        );
    }

    #[test]
    fn repeated_failures_lock_out() {
        let (hash, trusted) = setup();
        let mut lim = AttemptLimiter::new(LimiterConfig::default());
        let now = Instant::now();
        let p = UnattendedPolicy {
            enabled: true,
            pin_hash: Some(&hash),
            trusted: &trusted,
        };
        let mut locked = false;
        for _ in 0..20 {
            if let Err(AuthError::LockedOut(_)) =
                authorize(&p, "sha-256 aa:bb", "111111", &mut lim, now)
            {
                locked = true;
                break;
            }
        }
        assert!(locked, "lockout kicks in");
        // Even the right PIN is refused while locked out.
        assert!(matches!(
            authorize(&p, "sha-256 aa:bb", "482913", &mut lim, now),
            Err(AuthError::LockedOut(_))
        ));
    }
}
