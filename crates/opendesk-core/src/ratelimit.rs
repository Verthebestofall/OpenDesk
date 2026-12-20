//! Brute-force protection: per-key failed-attempt tracking with
//! exponential lockout.

use std::collections::HashMap;
use std::hash::Hash;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy)]
pub struct LimiterConfig {
    /// Failures allowed before the first lockout.
    pub free_attempts: u32,
    /// Lockout after the first excess failure; doubles each further failure.
    pub base_lockout: Duration,
    /// Upper bound on a single lockout.
    pub max_lockout: Duration,
    /// Failure history is forgotten after this much quiet time.
    pub forget_after: Duration,
}

impl Default for LimiterConfig {
    fn default() -> Self {
        LimiterConfig {
            free_attempts: 5,
            base_lockout: Duration::from_secs(2),
            max_lockout: Duration::from_secs(15 * 60),
            forget_after: Duration::from_secs(60 * 60),
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Entry {
    failures: u32,
    locked_until: Option<Instant>,
    last_seen: Instant,
}

/// Tracks failed attempts per key (an IP address, a device id, ...).
#[derive(Debug)]
pub struct AttemptLimiter<K> {
    cfg: LimiterConfig,
    entries: HashMap<K, Entry>,
}

impl<K: Eq + Hash + Clone> AttemptLimiter<K> {
    pub fn new(cfg: LimiterConfig) -> Self {
        AttemptLimiter {
            cfg,
            entries: HashMap::new(),
        }
    }

    /// Returns `Err(remaining)` if `key` is currently locked out.
    pub fn check(&mut self, key: &K, now: Instant) -> Result<(), Duration> {
        self.expire(key, now);
        match self.entries.get(key).and_then(|e| e.locked_until) {
            Some(until) if until > now => Err(until - now),
            _ => Ok(()),
        }
    }

    /// Records a failed attempt and returns the resulting lockout, if any.
    pub fn record_failure(&mut self, key: &K, now: Instant) -> Option<Duration> {
        self.expire(key, now);
        let cfg = self.cfg;
        let e = self.entries.entry(key.clone()).or_insert(Entry {
            failures: 0,
            locked_until: None,
            last_seen: now,
        });
        e.failures += 1;
        e.last_seen = now;
        if e.failures <= cfg.free_attempts {
            return None;
        }
        let exponent = (e.failures - cfg.free_attempts - 1).min(20);
        let lockout = cfg
            .base_lockout
            .saturating_mul(1u32 << exponent)
            .min(cfg.max_lockout);
        e.locked_until = Some(now + lockout);
        Some(lockout)
    }

    /// Clears history after a successful attempt.
    pub fn record_success(&mut self, key: &K) {
        self.entries.remove(key);
    }

    /// Drops stale entries to bound memory use.
    pub fn prune(&mut self, now: Instant) {
        let forget = self.cfg.forget_after;
        self.entries.retain(|_, e| {
            now.duration_since(e.last_seen) < forget || e.locked_until.is_some_and(|u| u > now)
        });
    }

    fn expire(&mut self, key: &K, now: Instant) {
        let forget = self.cfg.forget_after;
        if let Some(e) = self.entries.get(key) {
            let locked = e.locked_until.is_some_and(|u| u > now);
            if !locked && now.duration_since(e.last_seen) >= forget {
                self.entries.remove(key);
            }
        }
    }

    pub fn tracked_keys(&self) -> usize {
        self.entries.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> LimiterConfig {
        LimiterConfig {
            free_attempts: 3,
            base_lockout: Duration::from_secs(1),
            max_lockout: Duration::from_secs(8),
            forget_after: Duration::from_secs(100),
        }
    }

    #[test]
    fn free_attempts_then_exponential_lockout() {
        let mut l = AttemptLimiter::new(cfg());
        let t = Instant::now();
        for _ in 0..3 {
            assert_eq!(l.record_failure(&"ip", t), None);
            assert!(l.check(&"ip", t).is_ok());
        }
        assert_eq!(l.record_failure(&"ip", t), Some(Duration::from_secs(1)));
        assert!(l.check(&"ip", t).is_err());
        assert_eq!(l.record_failure(&"ip", t), Some(Duration::from_secs(2)));
        assert_eq!(l.record_failure(&"ip", t), Some(Duration::from_secs(4)));
        assert_eq!(l.record_failure(&"ip", t), Some(Duration::from_secs(8)));
        assert_eq!(
            l.record_failure(&"ip", t),
            Some(Duration::from_secs(8)),
            "capped"
        );
    }

    #[test]
    fn lockout_ends() {
        let mut l = AttemptLimiter::new(cfg());
        let t = Instant::now();
        for _ in 0..4 {
            l.record_failure(&"ip", t);
        }
        assert!(l.check(&"ip", t).is_err());
        assert!(l.check(&"ip", t + Duration::from_secs(2)).is_ok());
    }

    #[test]
    fn keys_are_independent_and_success_resets() {
        let mut l = AttemptLimiter::new(cfg());
        let t = Instant::now();
        for _ in 0..4 {
            l.record_failure(&"a", t);
        }
        assert!(l.check(&"a", t).is_err());
        assert!(l.check(&"b", t).is_ok());
        l.record_success(&"a");
        assert!(l.check(&"a", t).is_ok());
    }

    #[test]
    fn history_is_forgotten_and_pruned() {
        let mut l = AttemptLimiter::new(cfg());
        let t = Instant::now();
        l.record_failure(&"a", t);
        assert_eq!(l.tracked_keys(), 1);
        l.prune(t + Duration::from_secs(101));
        assert_eq!(l.tracked_keys(), 0);
    }
}
