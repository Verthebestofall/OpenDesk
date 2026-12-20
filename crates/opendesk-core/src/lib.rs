//! Platform-independent building blocks shared by the OpenDesk Remote
//! desktop app and the signaling server.
//!
//! Nothing in this crate implements cryptography itself: PIN hashing uses
//! Argon2id from the RustCrypto project and randomness comes from the
//! operating system's CSPRNG.

pub mod device;
pub mod pin;
pub mod protocol;
pub mod ratelimit;
pub mod session;
pub mod support_code;
pub mod unattended;
pub mod video;
