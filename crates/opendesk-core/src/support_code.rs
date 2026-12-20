//! Temporary, expiring, single-use support codes.
//!
//! A support code is 12 decimal digits (~39.9 bits of entropy) drawn from
//! the OS CSPRNG. Codes expire after a short TTL, can be redeemed only
//! once, and the host must still approve every incoming connection, so a
//! guessed code alone never grants access. Brute force is further limited
//! by [`crate::ratelimit::AttemptLimiter`] on the signaling server.

use rand::{rngs::OsRng, Rng};
use serde::{Deserialize, Serialize};
use std::time::{Duration, SystemTime};

/// Number of digits in a support code.
pub const CODE_DIGITS: usize = 12;
/// Default lifetime of a support code.
pub const DEFAULT_TTL: Duration = Duration::from_secs(5 * 60);

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum CodeError {
    #[error("support codes are {CODE_DIGITS} digits")]
    Malformed,
    #[error("this support code has expired")]
    Expired,
    #[error("this support code has already been used")]
    AlreadyUsed,
    #[error("the support code does not match")]
    Mismatch,
}

/// The normalized digits of a support code, e.g. `"482910375521"`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Code(String);

impl Code {
    /// Generates a fresh random code.
    pub fn generate() -> Self {
        let mut rng = OsRng;
        let digits: String = (0..CODE_DIGITS)
            .map(|_| char::from(b'0' + rng.gen_range(0..10u8)))
            .collect();
        Code(digits)
    }

    /// Parses user input, ignoring spaces and dashes.
    pub fn parse(input: &str) -> Result<Self, CodeError> {
        let digits: String = input
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '-')
            .collect();
        if digits.len() == CODE_DIGITS && digits.bytes().all(|b| b.is_ascii_digit()) {
            Ok(Code(digits))
        } else {
            Err(CodeError::Malformed)
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Human-friendly form, grouped in fours: `4829 1037 5521`.
    pub fn display(&self) -> String {
        self.0
            .as_bytes()
            .chunks(4)
            .map(|c| std::str::from_utf8(c).expect("ascii digits"))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

impl TryFrom<String> for Code {
    type Error = CodeError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        Code::parse(&value)
    }
}

impl From<Code> for String {
    fn from(c: Code) -> String {
        c.0
    }
}

/// A support code issued by a host, with its expiry and use state.
#[derive(Debug, Clone)]
pub struct IssuedCode {
    code: Code,
    expires_at: SystemTime,
    used: bool,
}

impl IssuedCode {
    pub fn new(now: SystemTime, ttl: Duration) -> Self {
        IssuedCode {
            code: Code::generate(),
            expires_at: now + ttl,
            used: false,
        }
    }

    pub fn code(&self) -> &Code {
        &self.code
    }

    pub fn expires_at(&self) -> SystemTime {
        self.expires_at
    }

    pub fn is_expired(&self, now: SystemTime) -> bool {
        now >= self.expires_at
    }

    /// Redeems the code once. Comparison is constant-time.
    pub fn redeem(&mut self, candidate: &Code, now: SystemTime) -> Result<(), CodeError> {
        if self.used {
            return Err(CodeError::AlreadyUsed);
        }
        if self.is_expired(now) {
            return Err(CodeError::Expired);
        }
        if !constant_time_eq(self.code.as_str().as_bytes(), candidate.as_str().as_bytes()) {
            return Err(CodeError::Mismatch);
        }
        self.used = true;
        Ok(())
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_codes_are_twelve_digits() {
        for _ in 0..100 {
            let c = Code::generate();
            assert_eq!(c.as_str().len(), CODE_DIGITS);
            assert!(c.as_str().bytes().all(|b| b.is_ascii_digit()));
        }
    }

    #[test]
    fn generated_codes_differ() {
        let a = Code::generate();
        let b = Code::generate();
        assert_ne!(a, b, "two 12-digit random codes collided");
    }

    #[test]
    fn parse_accepts_spacing_and_dashes() {
        let c = Code::parse("1234 5678-9012").unwrap();
        assert_eq!(c.as_str(), "123456789012");
        assert_eq!(c.display(), "1234 5678 9012");
    }

    #[test]
    fn parse_rejects_bad_input() {
        assert_eq!(Code::parse("12345"), Err(CodeError::Malformed));
        assert_eq!(Code::parse("12345678901a"), Err(CodeError::Malformed));
        assert_eq!(Code::parse("1234567890123"), Err(CodeError::Malformed));
    }

    #[test]
    fn code_is_single_use() {
        let now = SystemTime::now();
        let mut issued = IssuedCode::new(now, DEFAULT_TTL);
        let c = issued.code().clone();
        assert_eq!(issued.redeem(&c, now), Ok(()));
        assert_eq!(issued.redeem(&c, now), Err(CodeError::AlreadyUsed));
    }

    #[test]
    fn code_expires() {
        let now = SystemTime::now();
        let mut issued = IssuedCode::new(now, Duration::from_secs(60));
        let c = issued.code().clone();
        let later = now + Duration::from_secs(61);
        assert_eq!(issued.redeem(&c, later), Err(CodeError::Expired));
    }

    #[test]
    fn wrong_code_does_not_consume() {
        let now = SystemTime::now();
        let mut issued = IssuedCode::new(now, DEFAULT_TTL);
        let wrong = Code::parse("000000000000").unwrap();
        if &wrong != issued.code() {
            assert_eq!(issued.redeem(&wrong, now), Err(CodeError::Mismatch));
        }
        let c = issued.code().clone();
        assert_eq!(issued.redeem(&c, now), Ok(()));
    }

    #[test]
    fn serde_round_trip_validates() {
        let c = Code::parse("111122223333").unwrap();
        let json = serde_json::to_string(&c).unwrap();
        assert_eq!(json, "\"111122223333\"");
        let back: Code = serde_json::from_str(&json).unwrap();
        assert_eq!(back, c);
        assert!(serde_json::from_str::<Code>("\"nope\"").is_err());
    }
}
