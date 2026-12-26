//! Per-client-address limits on the endpoints anyone can call to reach an account: sign-in and
//! password reset (DNK-32). Lockout protects one account and one pending email protects one
//! inbox; these limits stop one client from trying many accounts or asking for many emails.
//!
//! Each limit is a GCRA (generic cell rate algorithm) per client address: `requests` within any
//! minute, spread evenly once the burst is spent. State lives in memory, so each Studio instance
//! counts its own requests.

use crate::error::ApiError;
use crate::AppState;
use axum::extract::{ConnectInfo, FromRequestParts};
use axum::http::request::Parts;
use ipnet::IpNet;
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The window a limit's `requests` are counted over.
pub const WINDOW: Duration = Duration::from_secs(60);

/// Addresses tracked before idle ones are dropped.
const PRUNE_ABOVE: usize = 10_000;

/// At most `requests` per client address within any [`WINDOW`].
#[derive(Debug)]
pub struct RateLimiter {
    /// Time one request "costs".
    interval: Duration,
    /// When each address's budget is fully restored (its theoretical arrival time).
    restored_at: Mutex<HashMap<IpAddr, Instant>>,
}

impl RateLimiter {
    pub fn per_minute(requests: u32) -> Self {
        Self {
            interval: WINDOW / requests.max(1),
            restored_at: Mutex::new(HashMap::new()),
        }
    }

    /// Counts one request from `client`, or says how long until it would be allowed.
    pub fn check(&self, client: IpAddr) -> Result<(), Duration> {
        self.check_at(client, Instant::now())
    }

    fn check_at(&self, client: IpAddr, now: Instant) -> Result<(), Duration> {
        let mut restored_at = self
            .restored_at
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if restored_at.len() > PRUNE_ABOVE {
            restored_at.retain(|_, at| *at > now);
        }
        let start = restored_at.get(&client).copied().unwrap_or(now).max(now);
        let next = start + self.interval;
        let used = next - now;
        if used > WINDOW {
            return Err(used - WINDOW);
        }
        restored_at.insert(client, next);
        Ok(())
    }
}

/// The limits on sign-in and password reset, and whose `X-Forwarded-For` to believe.
#[derive(Clone, Debug)]
pub struct AuthLimits {
    pub sign_in: Arc<RateLimiter>,
    pub password_reset: Arc<RateLimiter>,
    /// Reverse proxies in front of Studio. Only their `X-Forwarded-For` is read.
    pub trusted_proxies: Arc<[IpNet]>,
}

impl AuthLimits {
    pub fn new(
        sign_in_per_minute: u32,
        reset_per_minute: u32,
        trusted_proxies: Vec<IpNet>,
    ) -> Self {
        Self {
            sign_in: Arc::new(RateLimiter::per_minute(sign_in_per_minute)),
            password_reset: Arc::new(RateLimiter::per_minute(reset_per_minute)),
            trusted_proxies: trusted_proxies.into(),
        }
    }

    fn trusted(&self, addr: IpAddr) -> bool {
        self.trusted_proxies.iter().any(|net| net.contains(&addr))
    }

    /// The client's address: the peer, unless the peer is a trusted proxy; then the last
    /// `X-Forwarded-For` hop that is not one (proxies append, so earlier hops can be forged).
    pub fn client(&self, peer: IpAddr, forwarded_for: Option<&str>) -> IpAddr {
        if !self.trusted(peer) {
            return peer;
        }
        let Some(header) = forwarded_for else {
            return peer;
        };
        let mut client = peer;
        for hop in header.rsplit(',') {
            let Ok(addr) = hop.trim().parse::<IpAddr>() else {
                return client;
            };
            client = addr;
            if !self.trusted(addr) {
                break;
            }
        }
        client
    }
}

/// The address a request comes from, as [`AuthLimits::client`] decides it.
pub struct ClientAddr(pub IpAddr);

impl ClientAddr {
    /// Counts this request against `limiter`.
    pub fn check(&self, limiter: &RateLimiter) -> Result<(), ApiError> {
        limiter.check(self.0).map_err(ApiError::RateLimited)
    }
}

impl FromRequestParts<AppState> for ClientAddr {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        // Always there when served (main.rs); absent only when a test calls the router directly.
        let peer = parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED), |info| info.0.ip());
        let forwarded_for = parts
            .headers
            .get("x-forwarded-for")
            .and_then(|value| value.to_str().ok());
        Ok(Self(state.auth_limits.client(peer, forwarded_for)))
    }
}

#[cfg(test)]
mod tests;
