//! What handlers ask of a request: who is logged in, and from where it
//! really comes.

use std::convert::Infallible;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use axum::extract::{ConnectInfo, FromRequestParts};
use axum::http::header;
use axum::http::request::Parts;

use crate::auth;
use crate::db::{self, User};
use crate::error::ApiError;
use crate::state::AppState;

/// The logged-in user, from `Authorization: Bearer <token>`.
pub struct Auth {
    pub user: User,
    /// Identifies the session, e.g. to end it.
    pub token_hash: String,
}

impl FromRequestParts<AppState> for Auth {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let token = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.strip_prefix("Bearer "))
            .map(str::trim)
            .ok_or_else(ApiError::not_logged_in)?;
        let token_hash = auth::token_hash(token);
        let user =
            db::session_user(&state.db(), &token_hash)?.ok_or_else(ApiError::not_logged_in)?;
        Ok(Self { user, token_hash })
    }
}

/// The address the request comes from: the peer, or, when the peer is one
/// of the trusted reverse proxies, the client it forwards for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientIp(pub IpAddr);

impl FromRequestParts<AppState> for ClientIp {
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Infallible> {
        let peer = ConnectInfo::<SocketAddr>::from_request_parts(parts, state)
            .await
            .map(|ConnectInfo(addr)| addr.ip())
            .unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED));
        let forwarded: Vec<&str> = parts
            .headers
            .get_all("x-forwarded-for")
            .iter()
            .filter_map(|value| value.to_str().ok())
            .collect();
        Ok(Self(client_ip(
            peer,
            &forwarded,
            &state.settings().trusted_proxies,
        )))
    }
}

/// Reads `X-Forwarded-For` from the right: each proxy appends the address
/// it got the request from, so the first address that is not one of our
/// proxies is the client. Anything further left is the client's own claim.
fn client_ip(peer: IpAddr, forwarded: &[&str], trusted: &[IpAddr]) -> IpAddr {
    let peer = peer.to_canonical();
    let is_trusted = |ip: &IpAddr| trusted.iter().any(|t| t.to_canonical() == *ip);
    if !is_trusted(&peer) {
        return peer;
    }
    let mut client = peer;
    for value in forwarded.iter().rev().flat_map(|line| line.rsplit(',')) {
        let Ok(ip) = value.trim().parse::<IpAddr>() else {
            break;
        };
        client = ip.to_canonical();
        if !is_trusted(&client) {
            break;
        }
    }
    client
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    #[test]
    fn a_direct_client_cannot_claim_an_address() {
        let trusted = [ip("192.0.2.1")];
        assert_eq!(
            client_ip(ip("203.0.113.9"), &["198.51.100.7"], &trusted),
            ip("203.0.113.9")
        );
        assert_eq!(client_ip(ip("203.0.113.9"), &[], &[]), ip("203.0.113.9"));
    }

    #[test]
    fn a_trusted_proxy_is_believed() {
        let trusted = [ip("192.0.2.1"), ip("192.0.2.2")];
        assert_eq!(
            client_ip(ip("192.0.2.1"), &["198.51.100.7"], &trusted),
            ip("198.51.100.7")
        );
        // The left-most value is whatever the client sent.
        assert_eq!(
            client_ip(ip("192.0.2.1"), &["10.0.0.1, 198.51.100.7"], &trusted),
            ip("198.51.100.7")
        );
        // Two proxies in a row, in one header or two.
        assert_eq!(
            client_ip(ip("192.0.2.1"), &["198.51.100.7, 192.0.2.2"], &trusted),
            ip("198.51.100.7")
        );
        assert_eq!(
            client_ip(ip("192.0.2.1"), &["198.51.100.7", "192.0.2.2"], &trusted),
            ip("198.51.100.7")
        );
        assert_eq!(
            client_ip(ip("192.0.2.1"), &["2001:db8::7"], &trusted),
            ip("2001:db8::7")
        );
    }

    #[test]
    fn without_a_usable_header_the_proxy_is_the_client() {
        let trusted = [ip("192.0.2.1")];
        assert_eq!(client_ip(ip("192.0.2.1"), &[], &trusted), ip("192.0.2.1"));
        assert_eq!(
            client_ip(ip("192.0.2.1"), &["not an address"], &trusted),
            ip("192.0.2.1")
        );
    }

    #[test]
    fn mapped_addresses_compare_as_ipv4() {
        let trusted = [ip("192.0.2.1")];
        assert_eq!(
            client_ip(ip("::ffff:192.0.2.1"), &["198.51.100.7"], &trusted),
            ip("198.51.100.7")
        );
        assert_eq!(
            client_ip(ip("::ffff:203.0.113.9"), &[], &trusted),
            ip("203.0.113.9")
        );
    }
}
