//! Per-client admission control for unauthenticated guest sign-up.
//!
//! Each client address gets a small token bucket so one caller cannot create
//! unbounded guest parents. Behind CloudFront the API only sees CloudFront's
//! address, so production trusts the right-most `X-Forwarded-For` entry, which
//! CloudFront appends from the viewer connection and a client cannot replace.
use axum::extract::ConnectInfo;
use axum::http::{Extensions, HeaderMap};
use std::collections::HashMap;
use std::net::{IpAddr, Ipv6Addr, SocketAddr};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const GUEST_SIGNUP_BURST: u32 = 10;
pub const GUEST_SIGNUP_REFILL_INTERVAL: Duration = Duration::from_secs(60);
const MAX_TRACKED_CLIENTS: usize = 10_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ClientAddressSource {
    /// The TCP peer address (local development and direct exposure).
    #[default]
    Peer,
    /// The right-most `X-Forwarded-For` entry added by a trusted proxy.
    ForwardedFor,
}

impl ClientAddressSource {
    pub fn parse(value: Option<&str>) -> Result<Self, &'static str> {
        match value.map(str::trim) {
            None | Some("") | Some("peer") => Ok(Self::Peer),
            Some("x-forwarded-for") => Ok(Self::ForwardedFor),
            Some(_) => Err("Invalid WONDERWILDS_CLIENT_ADDRESS_SOURCE"),
        }
    }

    pub fn from_env() -> Result<Self, &'static str> {
        Self::parse(
            std::env::var("WONDERWILDS_CLIENT_ADDRESS_SOURCE")
                .ok()
                .as_deref(),
        )
    }

    /// Returns the rate-limit key for a request; `None` when no address is
    /// available, in which case all such requests share one bucket.
    pub fn client_key(self, headers: &HeaderMap, extensions: &Extensions) -> Option<IpAddr> {
        let address = match self {
            Self::Peer => extensions
                .get::<ConnectInfo<SocketAddr>>()
                .map(|info| info.0.ip()),
            Self::ForwardedFor => headers
                .get_all("x-forwarded-for")
                .iter()
                .next_back()
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.rsplit(',').next())
                .and_then(|value| value.trim().parse::<IpAddr>().ok()),
        }?;
        Some(normalize(address))
    }
}

/// IPv6 clients usually control a whole /64, so they share one bucket.
fn normalize(address: IpAddr) -> IpAddr {
    match address {
        IpAddr::V4(_) => address,
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => IpAddr::V4(v4),
            None => {
                let s = v6.segments();
                IpAddr::V6(Ipv6Addr::new(s[0], s[1], s[2], s[3], 0, 0, 0, 0))
            }
        },
    }
}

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
    use axum::http::HeaderValue;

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

    #[test]
    fn forwarded_for_uses_rightmost_entry_and_groups_ipv6_by_prefix() {
        let extensions = Extensions::new();
        let mut headers = HeaderMap::new();
        headers.insert(
            "x-forwarded-for",
            HeaderValue::from_static("203.0.113.9, 198.51.100.7"),
        );
        let source = ClientAddressSource::ForwardedFor;
        assert_eq!(source.client_key(&headers, &extensions), ip("198.51.100.7"));
        assert_eq!(
            ClientAddressSource::Peer.client_key(&headers, &extensions),
            None
        );
        headers.insert(
            "x-forwarded-for",
            HeaderValue::from_static("2001:db8:1:2:aaaa::1"),
        );
        assert_eq!(
            source.client_key(&headers, &extensions),
            ip("2001:db8:1:2::")
        );
        headers.insert("x-forwarded-for", HeaderValue::from_static("not-an-ip"));
        assert_eq!(source.client_key(&headers, &extensions), None);
    }

    #[test]
    fn peer_source_reads_connect_info() {
        let mut extensions = Extensions::new();
        extensions.insert(ConnectInfo(SocketAddr::from(([192, 0, 2, 4], 5000))));
        assert_eq!(
            ClientAddressSource::Peer.client_key(&HeaderMap::new(), &extensions),
            ip("192.0.2.4")
        );
    }

    #[test]
    fn parses_configured_source() {
        assert_eq!(
            ClientAddressSource::parse(None),
            Ok(ClientAddressSource::Peer)
        );
        assert_eq!(
            ClientAddressSource::parse(Some("x-forwarded-for")),
            Ok(ClientAddressSource::ForwardedFor)
        );
        assert!(ClientAddressSource::parse(Some("forwarded")).is_err());
    }
}
