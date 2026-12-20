//! Admission control for blocking API work.
//!
//! Every database-backed handler draws from one bounded pool. One client (a
//! network address or a session cookie) may only hold a small share of it, and
//! that share includes requests still waiting. Waiting requests queue briefly
//! instead of failing at once. Meadow presence rechecks use their own reserved
//! pool so request floods cannot starve them.
use crate::game::Error;
use axum::{
    extract::{ConnectInfo, Request, State},
    http::HeaderMap,
    middleware::Next,
    response::{IntoResponse, Response},
};
use std::{
    collections::HashMap,
    net::{IpAddr, Ipv6Addr, SocketAddr},
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub general: usize,
    pub presence_recheck: usize,
    pub per_address: usize,
    pub per_session: usize,
    pub permit_wait: Duration,
    pub recheck_wait: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            general: 16,
            presence_recheck: 4,
            per_address: 6,
            per_session: 4,
            permit_wait: Duration::from_secs(2),
            recheck_wait: Duration::from_secs(5),
        }
    }
}

#[derive(Clone)]
pub struct Admission {
    inner: Arc<Inner>,
}

struct Inner {
    general: Arc<Semaphore>,
    presence_recheck: Arc<Semaphore>,
    in_flight: Mutex<HashMap<ClientKey, usize>>,
    limits: Limits,
    trust_forwarded_for: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum ClientKey {
    Address(IpAddr),
    Session([u8; 32]),
}

/// Counts one in-flight request against its client until dropped.
pub struct ClientGuard {
    inner: Arc<Inner>,
    keys: Vec<ClientKey>,
}

impl Drop for ClientGuard {
    fn drop(&mut self) {
        let mut in_flight = self
            .inner
            .in_flight
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        for key in &self.keys {
            if let Some(count) = in_flight.get_mut(key) {
                *count -= 1;
                if *count == 0 {
                    in_flight.remove(key);
                }
            }
        }
    }
}

impl Default for Admission {
    fn default() -> Self {
        Self::new(Limits::default(), false)
    }
}

impl Admission {
    /// `trust_forwarded_for` must only be set when every request arrives through
    /// a proxy that appends the viewer address to `X-Forwarded-For` (CloudFront,
    /// the Heroku router); otherwise clients could pick their own address.
    pub fn new(limits: Limits, trust_forwarded_for: bool) -> Self {
        Self {
            inner: Arc::new(Inner {
                general: Arc::new(Semaphore::new(limits.general)),
                presence_recheck: Arc::new(Semaphore::new(limits.presence_recheck)),
                in_flight: Mutex::new(HashMap::new()),
                limits,
                trust_forwarded_for,
            }),
        }
    }

    /// Reserves one in-flight slot for the client, or rejects it when the client
    /// already holds its share.
    pub fn claim(&self, headers: &HeaderMap, peer: Option<IpAddr>) -> Result<ClientGuard, Error> {
        let mut keys = Vec::with_capacity(2);
        if let Some(address) = self.client_address(headers, peer) {
            keys.push(ClientKey::Address(address));
        }
        if let Some(digest) = crate::identity::workos::session_token_digest(headers) {
            keys.push(ClientKey::Session(digest));
        }
        let limits = self.inner.limits;
        let mut in_flight = self
            .inner
            .in_flight
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let over_limit = keys.iter().any(|key| {
            let limit = match key {
                ClientKey::Address(_) => limits.per_address,
                ClientKey::Session(_) => limits.per_session,
            };
            in_flight.get(key).copied().unwrap_or(0) >= limit
        });
        if over_limit {
            return Err(Error::RateLimited);
        }
        for key in &keys {
            *in_flight.entry(key.clone()).or_insert(0) += 1;
        }
        drop(in_flight);
        Ok(ClientGuard {
            inner: self.inner.clone(),
            keys,
        })
    }

    /// Waits briefly for a shared permit; a request still queued after the wait
    /// is rate limited.
    pub async fn acquire(&self) -> Result<OwnedSemaphorePermit, Error> {
        match tokio::time::timeout(
            self.inner.limits.permit_wait,
            self.inner.general.clone().acquire_owned(),
        )
        .await
        {
            Ok(Ok(permit)) => Ok(permit),
            Ok(Err(_)) => Err(Error::Unavailable),
            Err(_) => Err(Error::RateLimited),
        }
    }

    /// Permit from the reserved presence pool, or `None` when the recheck could
    /// not start in time. Callers must treat `None` as a failed recheck.
    pub async fn acquire_presence_recheck(&self) -> Option<OwnedSemaphorePermit> {
        tokio::time::timeout(
            self.inner.limits.recheck_wait,
            self.inner.presence_recheck.clone().acquire_owned(),
        )
        .await
        .ok()?
        .ok()
    }

    pub(crate) fn client_address(
        &self,
        headers: &HeaderMap,
        peer: Option<IpAddr>,
    ) -> Option<IpAddr> {
        let forwarded = self
            .inner
            .trust_forwarded_for
            .then(|| rightmost_forwarded_for(headers))
            .flatten();
        match forwarded {
            Some(address) => Some(group_address(address)),
            // Loopback peers without a trusted proxy are local development tools.
            None => peer.filter(|ip| !ip.is_loopback()).map(group_address),
        }
    }
}

/// The trusted proxy appends the address it saw last, so earlier entries are
/// client-controlled and ignored.
fn rightmost_forwarded_for(headers: &HeaderMap) -> Option<IpAddr> {
    let value = headers.get_all("x-forwarded-for").iter().next_back()?;
    value.to_str().ok()?.rsplit(',').next()?.trim().parse().ok()
}

/// IPv6 clients usually control a whole /64, so they share one budget.
fn group_address(address: IpAddr) -> IpAddr {
    match address {
        IpAddr::V4(_) => address,
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => IpAddr::V4(v4),
            None => {
                let mut segments = v6.segments();
                segments[4..].fill(0);
                IpAddr::V6(Ipv6Addr::from(segments))
            }
        },
    }
}

pub(crate) async fn limit_clients(
    State(admission): State<Admission>,
    request: Request,
    next: Next,
) -> Response {
    let peer = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|info| info.0.ip());
    match admission.claim(request.headers(), peer) {
        Ok(guard) => {
            let response = next.run(request).await;
            drop(guard);
            response
        }
        Err(error) => error.into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    fn limits() -> Limits {
        Limits {
            permit_wait: Duration::from_millis(100),
            recheck_wait: Duration::from_millis(50),
            ..Limits::default()
        }
    }

    fn client(address: &str, session: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(
            "x-forwarded-for",
            HeaderValue::from_str(&format!("203.0.113.250, {address}")).unwrap(),
        );
        headers.insert(
            "cookie",
            HeaderValue::from_str(&format!("wonderwilds_session={session}")).unwrap(),
        );
        headers
    }

    #[tokio::test]
    async fn one_client_flooding_with_fake_sessions_cannot_hold_the_shared_pool() {
        let admission = Admission::new(limits(), true);
        let mut held = Vec::new();
        let mut rejected = 0;
        for n in 0..16 {
            let headers = client("198.51.100.7", &format!("{n:0>40}"));
            match admission.claim(&headers, None) {
                Ok(guard) => held.push((guard, admission.acquire().await.unwrap())),
                Err(Error::RateLimited) => rejected += 1,
                Err(other) => panic!("unexpected {other:?}"),
            }
        }
        assert_eq!(held.len(), Limits::default().per_address);
        assert_eq!(rejected, 16 - held.len());

        let other = client("192.0.2.44", &"b".repeat(40));
        let _guard = admission.claim(&other, None).unwrap();
        let _permit = admission.acquire().await.unwrap();

        drop(held);
        let headers = client("198.51.100.7", &"c".repeat(40));
        assert!(admission.claim(&headers, None).is_ok());
    }

    #[tokio::test]
    async fn one_session_is_limited_across_addresses() {
        let admission = Admission::new(limits(), true);
        let session = "d".repeat(40);
        let guards: Vec<_> = (0..Limits::default().per_session)
            .map(|n| {
                admission
                    .claim(&client(&format!("192.0.2.{n}"), &session), None)
                    .unwrap()
            })
            .collect();
        assert!(matches!(
            admission.claim(&client("192.0.2.99", &session), None),
            Err(Error::RateLimited)
        ));
        drop(guards);
        assert!(
            admission
                .claim(&client("192.0.2.99", &session), None)
                .is_ok()
        );
    }

    #[tokio::test]
    async fn waits_briefly_for_a_permit_before_rate_limiting() {
        let admission = Admission::new(
            Limits {
                general: 1,
                ..limits()
            },
            false,
        );
        let permit = admission.acquire().await.unwrap();
        assert!(matches!(admission.acquire().await, Err(Error::RateLimited)));
        let waiter = tokio::spawn({
            let admission = admission.clone();
            async move { admission.acquire().await.is_ok() }
        });
        tokio::time::sleep(Duration::from_millis(20)).await;
        drop(permit);
        assert!(waiter.await.unwrap());
    }

    #[tokio::test]
    async fn presence_rechecks_use_a_reserved_pool_and_report_exhaustion() {
        let admission = Admission::new(
            Limits {
                general: 1,
                presence_recheck: 1,
                ..limits()
            },
            false,
        );
        let _general = admission.acquire().await.unwrap();
        let recheck = admission.acquire_presence_recheck().await;
        assert!(recheck.is_some());
        assert!(admission.acquire_presence_recheck().await.is_none());
        drop(recheck);
        assert!(admission.acquire_presence_recheck().await.is_some());
    }

    #[test]
    fn forwarded_for_is_only_used_when_trusted_and_only_its_last_entry() {
        let mut headers = HeaderMap::new();
        headers.insert(
            "x-forwarded-for",
            HeaderValue::from_static("10.9.9.9, 198.51.100.7"),
        );
        let peer = Some("192.0.2.1".parse().unwrap());
        let untrusted = Admission::new(limits(), false);
        assert_eq!(
            untrusted.client_address(&headers, peer),
            Some("192.0.2.1".parse().unwrap())
        );
        assert_eq!(
            untrusted.client_address(&headers, Some("127.0.0.1".parse().unwrap())),
            None
        );
        let trusted = Admission::new(limits(), true);
        assert_eq!(
            trusted.client_address(&headers, peer),
            Some("198.51.100.7".parse().unwrap())
        );
    }

    #[test]
    fn ipv6_clients_share_their_slash_64() {
        assert_eq!(
            group_address("2001:db8:1:2:aaaa:bbbb:cccc:dddd".parse().unwrap()),
            "2001:db8:1:2::".parse::<IpAddr>().unwrap()
        );
        assert_eq!(
            group_address("::ffff:198.51.100.7".parse().unwrap()),
            "198.51.100.7".parse::<IpAddr>().unwrap()
        );
    }
}
