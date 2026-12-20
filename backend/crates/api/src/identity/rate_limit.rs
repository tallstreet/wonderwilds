//! Per-client creation limit for unauthenticated guest sign-up.
//!
//! Each client address (as resolved by `Admission::client_address`) gets a
//! small token bucket so one caller cannot create unbounded guest parents.
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const GUEST_SIGNUP_BURST: u32 = 10;
pub const GUEST_SIGNUP_REFILL_INTERVAL: Duration = Duration::from_secs(60);
const MAX_TRACKED_CLIENTS: usize = 10_000;

struct Bucket {
    tokens: f64,
    updated: Instant,
}

pub struct GuestSignupLimiter {
    burst: u32,
    refill_interval: Duration,
    max_clients: usize,
    buckets: Mutex<HashMap<Option<IpAddr>, Bucket>>,
}

impl Default for GuestSignupLimiter {
    fn default() -> Self {
        Self::new(
            GUEST_SIGNUP_BURST,
            GUEST_SIGNUP_REFILL_INTERVAL,
            MAX_TRACKED_CLIENTS,
        )
    }
}

impl GuestSignupLimiter {
    pub fn new(burst: u32, refill_interval: Duration, max_clients: usize) -> Self {
        Self {
            burst: burst.max(1),
            refill_interval: refill_interval.max(Duration::from_millis(1)),
            max_clients: max_clients.max(1),
            buckets: Mutex::new(HashMap::new()),
        }
    }

    fn refilled(&self, bucket: &Bucket, now: Instant) -> f64 {
        let elapsed = now.saturating_duration_since(bucket.updated);
        (bucket.tokens + elapsed.as_secs_f64() / self.refill_interval.as_secs_f64())
            .min(f64::from(self.burst))
    }

    /// Consumes one sign-up token for `key`. Fails closed when the tracking
    /// table is full of clients that are still being limited.
    pub fn try_acquire(&self, key: Option<IpAddr>, now: Instant) -> bool {
        let mut buckets = self
            .buckets
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if !buckets.contains_key(&key) && buckets.len() >= self.max_clients {
            let burst = f64::from(self.burst);
            buckets.retain(|_, bucket| self.refilled(bucket, now) < burst);
            if buckets.len() >= self.max_clients {
                return false;
            }
        }
        let bucket = buckets.entry(key).or_insert(Bucket {
            tokens: f64::from(self.burst),
            updated: now,
        });
        bucket.tokens = self.refilled(bucket, now);
        bucket.updated = now;
        if bucket.tokens >= 1.0 {
            bucket.tokens -= 1.0;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(value: &str) -> Option<IpAddr> {
        Some(value.parse().unwrap())
    }

    #[test]
    fn bucket_limits_each_client_and_refills_over_time() {
        let limiter = GuestSignupLimiter::new(3, Duration::from_secs(10), 100);
        let start = Instant::now();
        for _ in 0..3 {
            assert!(limiter.try_acquire(ip("198.51.100.1"), start));
        }
        assert!(!limiter.try_acquire(ip("198.51.100.1"), start));
        assert!(limiter.try_acquire(ip("198.51.100.2"), start));
        assert!(!limiter.try_acquire(ip("198.51.100.1"), start + Duration::from_secs(9)));
        assert!(limiter.try_acquire(ip("198.51.100.1"), start + Duration::from_secs(19)));
        assert!(!limiter.try_acquire(ip("198.51.100.1"), start + Duration::from_secs(19)));
    }

    #[test]
    fn full_table_evicts_recovered_clients_and_otherwise_fails_closed() {
        let limiter = GuestSignupLimiter::new(1, Duration::from_secs(10), 2);
        let start = Instant::now();
        assert!(limiter.try_acquire(ip("198.51.100.1"), start));
        assert!(limiter.try_acquire(ip("198.51.100.2"), start));
        assert!(!limiter.try_acquire(ip("198.51.100.3"), start));
        assert!(limiter.try_acquire(ip("198.51.100.3"), start + Duration::from_secs(10)));
    }
}
