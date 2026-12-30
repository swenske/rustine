//! What handlers ask of a request: who is logged in, and from where it
//! really comes.

use std::convert::Infallible;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use axum::extract::{ConnectInfo, FromRequestParts};
use axum::http::request::Parts;
use axum::http::{HeaderMap, Method, StatusCode, header};
use rustine_net::api::ErrorCode;

use crate::auth;
use crate::db::{self, User};
use crate::error::ApiError;
use crate::i18n::Lang;
use crate::state::AppState;

/// The logged-in user: the game sends `Authorization: Bearer <token>`, the
/// website the cookie that logging in gave it.
pub struct Auth {
    pub user: User,
    /// Identifies the session, e.g. to end it.
    pub token_hash: String,
    /// Logged in by the website's cookie, not by the game's token.
    pub by_cookie: bool,
}

impl FromRequestParts<AppState> for Auth {
    type Rejection = ApiError;

    /// Refuses a session that can only add a second factor (the server
    /// requires one, and its deadline passed): only `Enrolling` takes it.
    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let auth = session(parts, state)?;
        if state.mfa().restricting(db::now()) && !db::has_second_factor(&state.db(), auth.user.id)?
        {
            return Err(ApiError::new(
                StatusCode::FORBIDDEN,
                ErrorCode::MfaRequired,
                "this server requires two-step verification: add a second factor first",
            ));
        }
        Ok(auth)
    }
}

/// A logged-in user, even one whose session can only add a second factor:
/// for what adding one takes (`/me`, `/me/mfa`, logging out).
pub struct Enrolling(pub Auth);

impl FromRequestParts<AppState> for Enrolling {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        Ok(Self(session(parts, state)?))
    }
}

/// The session a request carries, whatever it may do.
fn session(parts: &Parts, state: &AppState) -> Result<Auth, ApiError> {
    let by_cookie = bearer(&parts.headers).is_none();
    let token = match bearer(&parts.headers) {
        Some(token) => token.to_string(),
        None => {
            let token = cookie(&parts.headers, state.session_cookie())
                .ok_or_else(ApiError::not_logged_in)?;
            // A browser sends its cookie with whatever page asks: only
            // this site's own pages may change anything with it.
            if !is_read(&parts.method) && !same_origin(&parts.headers, state) {
                return Err(ApiError::forbidden());
            }
            token.to_string()
        }
    };
    let token_hash = auth::token_hash(&token);
    let conn = state.db();
    let user = db::session_user(&conn, &token_hash)?.ok_or_else(ApiError::not_logged_in)?;
    // For the administrators: when the account was last used, and by
    // which version of the game.
    let game = if by_cookie {
        None
    } else {
        game_version(&parts.headers)
    };
    db::seen(&conn, user.id, game.as_deref(), db::now())?;
    drop(conn);
    Ok(Auth {
        user,
        token_hash,
        by_cookie,
    })
}

/// The version of the game a request comes from, as its `User-Agent`
/// says (`Rustine/0.81.0`): none from a browser, nor from a game before
/// 0.81, which did not say.
pub fn game_version(headers: &HeaderMap) -> Option<String> {
    let agent = headers.get(header::USER_AGENT)?.to_str().ok()?;
    let said = agent.strip_prefix("Rustine/")?.split(' ').next()?;
    version_said(said)
}

/// A version as a game says it, read and written again: nothing of what
/// came from outside is kept as it came.
pub fn version_said(said: &str) -> Option<String> {
    rustine_net::version::Version::parse(said).map(|version| version.to_string())
}

/// The language a request asks for (`Accept-Language`), among ours: the
/// game's, or the page's the request comes from.
pub struct Language(pub Option<Lang>);

impl<S: Send + Sync> FromRequestParts<S> for Language {
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Infallible> {
        Ok(Self(asked_language(&parts.headers)))
    }
}

/// The same, from the headers.
pub fn asked_language(headers: &HeaderMap) -> Option<Lang> {
    headers
        .get(header::ACCEPT_LANGUAGE)
        .and_then(|value| value.to_str().ok())
        .and_then(Lang::accepted)
}

/// A logged-in administrator.
pub struct Admin(pub User);

impl FromRequestParts<AppState> for Admin {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let auth = Auth::from_request_parts(parts, state).await?;
        if auth.user.is_admin {
            Ok(Self(auth.user))
        } else {
            Err(ApiError::forbidden())
        }
    }
}

/// An administrator, by an API key of `scope` they made
/// (`rustine_net::keys`), else by their session.
async fn admin_or_key(
    parts: &mut Parts,
    state: &AppState,
    scope: rustine_net::keys::Scope,
) -> Result<User, ApiError> {
    if let Some(key) = bearer(&parts.headers) {
        let hash = auth::token_hash(key);
        if let Some(user) = db::api_key_admin(&state.db(), &hash, scope, db::now())? {
            return Ok(user);
        }
    }
    Ok(Admin::from_request_parts(parts, state).await?.0)
}

/// An administrator, by their session or by an API key they made that may
/// read and answer the players' reports (`Scope::Feedback`).
pub struct FeedbackReader(pub User);

impl FromRequestParts<AppState> for FeedbackReader {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let scope = rustine_net::keys::Scope::Feedback;
        Ok(Self(admin_or_key(parts, state, scope).await?))
    }
}

/// An administrator, by their session or by an API key they made that may
/// read the proposed tracks (`Scope::Proposals`).
pub struct ProposalReader;

impl FromRequestParts<AppState> for ProposalReader {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let scope = rustine_net::keys::Scope::Proposals;
        admin_or_key(parts, state, scope).await?;
        Ok(Self)
    }
}

/// An administrator, by their session or by an API key they made that may
/// read how many ride now (`Scope::Riding`).
pub struct RidingReader(pub User);

impl FromRequestParts<AppState> for RidingReader {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let scope = rustine_net::keys::Scope::Riding;
        Ok(Self(admin_or_key(parts, state, scope).await?))
    }
}

fn bearer(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(header::AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
        .map(str::trim)
}

/// The value of the cookie `name`, among those the request carries.
pub fn cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|line| line.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value)
}

fn is_read(method: &Method) -> bool {
    matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS)
}

/// `scheme://host[:port]` of a URL.
fn origin_of(url: &str) -> Option<&str> {
    let after_scheme = url.find("://")? + 3;
    let end = url[after_scheme..]
        .find('/')
        .map_or(url.len(), |i| after_scheme + i);
    Some(&url[..end])
}

/// Whether the request says it comes from this site's own pages: its
/// `Origin` is the public URL's, or, when the server was told none
/// (development), names the host the request was sent to.
pub fn same_origin(headers: &HeaderMap, state: &AppState) -> bool {
    let Some(origin) = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) else {
        return false;
    };
    match state.settings().public_url.as_deref() {
        Some(public) => origin_of(public).is_some_and(|ours| ours.eq_ignore_ascii_case(origin)),
        None => {
            let host = headers.get(header::HOST).and_then(|v| v.to_str().ok());
            let named = origin.split_once("://").map(|(_, host)| host);
            host.is_some() && named == host
        }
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
    fn cookies_and_origins() {
        let mut headers = HeaderMap::new();
        headers.append(
            header::COOKIE,
            "a=1; rustine_session=TOKEN ;b=2".parse().unwrap(),
        );
        headers.append(header::COOKIE, "c=3".parse().unwrap());
        assert_eq!(cookie(&headers, "rustine_session"), Some("TOKEN"));
        assert_eq!(cookie(&headers, "c"), Some("3"));
        assert_eq!(cookie(&headers, "session"), None);

        assert_eq!(
            origin_of("https://rustine.example.org"),
            Some("https://rustine.example.org")
        );
        assert_eq!(
            origin_of("http://box.example.net:7425/some/page"),
            Some("http://box.example.net:7425")
        );
        assert_eq!(origin_of("rustine.example.org"), None);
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
