//! PIN hashing for unattended access.
//!
//! PINs are never stored in plaintext. They are hashed with Argon2id
//! (RustCrypto `argon2`, default OWASP-recommended parameters) using a
//! random per-PIN salt, and stored as a PHC string.

use argon2::{
    password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};

/// Minimum PIN length. Unattended access combines the PIN with device
/// authorization and server-side rate limiting.
pub const MIN_PIN_LEN: usize = 6;
pub const MAX_PIN_LEN: usize = 32;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum PinError {
    #[error("PIN must be {MIN_PIN_LEN}-{MAX_PIN_LEN} digits")]
    InvalidFormat,
    #[error("PIN must not be a trivial sequence like 000000 or 123456")]
    TooWeak,
    #[error("stored PIN hash is corrupt")]
    CorruptHash,
    #[error("hashing failed")]
    HashFailed,
}

/// Checks a PIN's format and rejects trivially guessable PINs.
pub fn validate(pin: &str) -> Result<(), PinError> {
    let len = pin.len();
    if !(MIN_PIN_LEN..=MAX_PIN_LEN).contains(&len) || !pin.bytes().all(|b| b.is_ascii_digit()) {
        return Err(PinError::InvalidFormat);
    }
    let b = pin.as_bytes();
    let all_same = b.iter().all(|&d| d == b[0]);
    let ascending = b.windows(2).all(|w| w[1] == w[0] + 1);
    let descending = b.windows(2).all(|w| w[0] == w[1] + 1);
    if all_same || ascending || descending {
        return Err(PinError::TooWeak);
    }
    Ok(())
}

/// Validates and hashes a PIN, returning a PHC-format Argon2id hash.
pub fn hash(pin: &str) -> Result<String, PinError> {
    validate(pin)?;
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(pin.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|_| PinError::HashFailed)
}

/// Verifies a PIN against a stored hash. Constant-time inside `argon2`.
pub fn verify(pin: &str, stored_hash: &str) -> Result<bool, PinError> {
    let parsed = PasswordHash::new(stored_hash).map_err(|_| PinError::CorruptHash)?;
    Ok(Argon2::default()
        .verify_password(pin.as_bytes(), &parsed)
        .is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_and_verify() {
        let h = hash("947261").unwrap();
        assert!(h.starts_with("$argon2id$"));
        assert!(!h.contains("947261"));
        assert_eq!(verify("947261", &h), Ok(true));
        assert_eq!(verify("947262", &h), Ok(false));
    }

    #[test]
    fn same_pin_gets_different_salts() {
        assert_ne!(hash("947261").unwrap(), hash("947261").unwrap());
    }

    #[test]
    fn rejects_bad_formats() {
        assert_eq!(validate("12345"), Err(PinError::InvalidFormat));
        assert_eq!(validate("12a456"), Err(PinError::InvalidFormat));
        assert_eq!(validate(&"9".repeat(33)), Err(PinError::InvalidFormat));
    }

    #[test]
    fn rejects_trivial_pins() {
        assert_eq!(validate("000000"), Err(PinError::TooWeak));
        assert_eq!(validate("123456"), Err(PinError::TooWeak));
        assert_eq!(validate("987654"), Err(PinError::TooWeak));
        assert_eq!(validate("135790"), Ok(()));
    }

    #[test]
    fn corrupt_hash_is_an_error() {
        assert_eq!(verify("947261", "not-a-hash"), Err(PinError::CorruptHash));
    }
}
