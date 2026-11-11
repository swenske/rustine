//! The directory of instances, on a server started to keep one
//! (`--directory`): see `rustine_net::directory` for the contract.
//!
//! Anyone reads it. A player of this server proposes an instance; an
//! administrator accepts it. The directory never goes and looks at an
//! address it is given: accepting is a person's decision.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use rustine_net::api::ErrorCode;
use rustine_net::directory::{
    DESCRIPTION_MAX_CHARS, Instance, Listing, ListingState, NAME_MAX_CHARS, validate_url,
};

use crate::api::{clean, username};
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::extract::{Admin, Auth};
use crate::state::AppState;

/// Instances one account may have waiting for a decision.
const MAX_PENDING: i64 = 3;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/instances", get(list).post(propose))
        .route("/admin/instances", get(all))
        .route("/admin/instances/{id}", delete(remove))
        .route("/admin/instances/{id}/accept", post(accept))
        .route("/admin/instances/{id}/reject", post(reject))
        .route("/admin/instances/{id}/suspend", post(suspend))
        .fallback(not_found)
}

async fn not_found() -> ApiError {
    ApiError::not_found()
}

/// What games and the website read: the accepted instances.
async fn list(State(state): State<AppState>) -> ApiResult<Json<Vec<Instance>>> {
    let listed = db::directory(&state.db(), true)?;
    Ok(Json(listed.into_iter().map(|l| l.instance).collect()))
}

async fn propose(
    State(state): State<AppState>,
    auth: Auth,
    Json(req): Json<Instance>,
) -> ApiResult<(StatusCode, Json<Listing>)> {
    let handle = username(&req.handle)?;
    let url = req.url.trim().to_ascii_lowercase();
    validate_url(&url).map_err(|_| {
        ApiError::bad_request(
            ErrorCode::InvalidUrl,
            "the address must look like https://rustine.example.org",
        )
    })?;
    let instance = Instance {
        // A name is asked for; the handle will do for one who gave none.
        name: clean(Some(&req.name), NAME_MAX_CHARS).unwrap_or_else(|| handle.clone()),
        description: clean(Some(&req.description), DESCRIPTION_MAX_CHARS).unwrap_or_default(),
        handle,
        url,
    };
    // A well-formed proposal counts, whatever becomes of it: a few a day.
    state.limit("directory", &auth.user.username, 5, 24 * 3600)?;
    let texts = state.texts();
    let (listing, notices) = {
        let conn = state.db();
        if db::listing_exists(&conn, &instance)? {
            return Err(ApiError::new(
                StatusCode::CONFLICT,
                ErrorCode::HandleTaken,
                "this handle or this address is already in the directory",
            ));
        }
        if db::pending_listings_of(&conn, auth.user.id)? >= MAX_PENDING {
            return Err(ApiError::new(
                StatusCode::TOO_MANY_REQUESTS,
                ErrorCode::RateLimited,
                "you already have instances waiting for a decision",
            ));
        }
        let id = db::propose_instance(&conn, &instance, auth.user.id)?;
        let listing = db::listing(&conn, id)?.ok_or_else(ApiError::not_found)?;
        let notices: Vec<_> = db::admin_mailboxes(&conn)?
            .iter()
            .map(|(_, to, lang)| {
                texts.speaking(*lang).instance_proposed(
                    to,
                    &instance.handle,
                    &instance.url,
                    &auth.user.username,
                )
            })
            .collect();
        (listing, notices)
    };
    tracing::info!(handle = %instance.handle, by = %auth.user.username, "instance proposed to the directory");
    for mail in notices {
        state.mailer().send(mail, db::now());
    }
    Ok((StatusCode::CREATED, Json(listing)))
}

async fn all(State(state): State<AppState>, Admin(_): Admin) -> ApiResult<Json<Vec<Listing>>> {
    Ok(Json(db::directory(&state.db(), false)?))
}

/// Moves an entry from one of `from` to `to`.
fn change(
    state: &AppState,
    id: i64,
    from: &[ListingState],
    to: ListingState,
) -> ApiResult<Json<Listing>> {
    let conn = state.db();
    let listing = db::listing(&conn, id)?.ok_or_else(ApiError::not_found)?;
    if !from.contains(&listing.state) {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            ErrorCode::WrongState,
            "the entry is not in a state this applies to",
        ));
    }
    db::set_listing_state(&conn, id, to)?;
    Ok(Json(Listing {
        state: to,
        ..listing
    }))
}

async fn accept(
    State(state): State<AppState>,
    Admin(admin): Admin,
    Path(id): Path<i64>,
) -> ApiResult<Json<Listing>> {
    let from = [
        ListingState::Pending,
        ListingState::Rejected,
        ListingState::Suspended,
    ];
    let listing = change(&state, id, &from, ListingState::Listed)?;
    tracing::info!(handle = %listing.instance.handle, by = %admin.username, "instance listed");
    Ok(listing)
}

async fn reject(
    State(state): State<AppState>,
    Admin(admin): Admin,
    Path(id): Path<i64>,
) -> ApiResult<Json<Listing>> {
    let listing = change(&state, id, &[ListingState::Pending], ListingState::Rejected)?;
    tracing::info!(handle = %listing.instance.handle, by = %admin.username, "instance refused");
    Ok(listing)
}

async fn suspend(
    State(state): State<AppState>,
    Admin(admin): Admin,
    Path(id): Path<i64>,
) -> ApiResult<Json<Listing>> {
    let listing = change(&state, id, &[ListingState::Listed], ListingState::Suspended)?;
    tracing::info!(handle = %listing.instance.handle, by = %admin.username, "instance suspended");
    Ok(listing)
}

async fn remove(
    State(state): State<AppState>,
    Admin(admin): Admin,
    Path(id): Path<i64>,
) -> ApiResult<StatusCode> {
    let conn = state.db();
    let listing = db::listing(&conn, id)?.ok_or_else(ApiError::not_found)?;
    db::delete_listing(&conn, id)?;
    tracing::info!(handle = %listing.instance.handle, by = %admin.username, "instance removed from the directory");
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use rustine_net::api::{ErrorBody, Registration, ServerInfo, Session};
    use serde_json::{Value, json};

    use super::*;
    use crate::state::Settings;
    use crate::testutil::{TestServer, parse};

    const PASSWORD: &str = "a long password";
    const DIRECTORY: &str = "/directory/v1";

    /// A server that keeps a directory and has listed itself, as `serve`
    /// does at start.
    fn directory_server() -> TestServer {
        let server = TestServer::with(Settings {
            name: "Rustine".into(),
            public_url: Some("https://rustine.example.org".into()),
            registration: Registration::Approval,
            handle: Some("rustine".into()),
            directory: true,
            ..Settings::default()
        });
        let own = Instance {
            handle: "rustine".into(),
            name: "Rustine".into(),
            url: "https://rustine.example.org".into(),
            description: String::new(),
        };
        db::list_own_instance(&server.state.db(), &own).unwrap();
        server
    }

    impl TestServer {
        async fn directory(
            &self,
            method: &str,
            path: &str,
            token: Option<&str>,
            body: Option<Value>,
        ) -> (StatusCode, Value) {
            let bearer = token.map(|t| format!("Bearer {t}"));
            let headers: Vec<(&str, &str)> = bearer
                .iter()
                .map(|b| ("authorization", b.as_str()))
                .collect();
            self.request(method, &format!("{DIRECTORY}{path}"), &headers, body)
                .await
                .into_parts()
        }

        async fn listed(&self) -> Vec<Instance> {
            let (status, list) = self.directory("GET", "/instances", None, None).await;
            assert_eq!(status, StatusCode::OK);
            parse(list)
        }
    }

    async fn admin(server: &TestServer) -> Session {
        let body = json!({ "code": server.code, "username": "seb", "password": PASSWORD, "email": "seb@example.org" });
        let (_, session) = server.call("POST", "/setup", None, Some(body)).await;
        parse(session)
    }

    fn proposal(handle: &str, url: &str) -> Value {
        json!({ "handle": handle, "name": "Les Copains", "url": url, "description": "Un serveur entre amis." })
    }

    #[tokio::test]
    async fn a_server_keeps_a_directory_only_when_told_to() {
        let server = TestServer::new();
        let answer = server
            .request("GET", "/directory/v1/instances", &[], None)
            .await;
        // Without a directory, the path belongs to the website: its 404.
        assert_eq!(answer.status, StatusCode::NOT_FOUND);
        let (_, info) = server.call("GET", "/server", None, None).await;
        let info: ServerInfo = parse(info);
        assert!(!info.directory);
        assert_eq!(info.handle, None);

        let server = directory_server();
        let (_, info) = server.call("GET", "/server", None, None).await;
        let info: ServerInfo = parse(info);
        assert!(info.directory);
        assert_eq!(info.handle.as_deref(), Some("rustine"));
        // It lists itself.
        let listed = server.listed().await;
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].handle, "rustine");
        assert_eq!(listed[0].url, "https://rustine.example.org");
        // Listing itself again changes nothing.
        db::list_own_instance(&server.state.db(), &listed[0]).unwrap();
        assert_eq!(server.listed().await.len(), 1);
    }

    #[tokio::test]
    async fn an_instance_is_proposed_then_accepted() {
        let server = directory_server();
        let admin = admin(&server).await;
        // Proposing takes an account here.
        let (status, _) = server
            .directory(
                "POST",
                "/instances",
                None,
                Some(proposal("copains", "https://velo.example.net")),
            )
            .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);

        let (status, listing) = server
            .directory(
                "POST",
                "/instances",
                Some(&admin.token),
                Some(proposal("copains", "https://Velo.Example.net")),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED);
        let listing: Listing = parse(listing);
        assert_eq!(listing.state, ListingState::Pending);
        assert_eq!(listing.instance.url, "https://velo.example.net");
        assert_eq!(listing.proposed_by.as_deref(), Some("seb"));
        // The administrators are told; the public list has not changed.
        let mails = server.new_mails();
        assert_eq!(mails.len(), 1);
        assert!(
            mails[0]
                .subject
                .contains("@copains demande à entrer dans l'annuaire")
        );
        assert_eq!(server.listed().await.len(), 1);

        // Accepted, it is listed; suspended, it no longer is; then back.
        let entry = format!("/admin/instances/{}", listing.id);
        let (status, accepted) = server
            .directory("POST", &format!("{entry}/accept"), Some(&admin.token), None)
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(parse::<Listing>(accepted).state, ListingState::Listed);
        let listed = server.listed().await;
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[1].handle, "copains");
        assert_eq!(listed[1].name, "Les Copains");
        let (status, err) = server
            .directory("POST", &format!("{entry}/reject"), Some(&admin.token), None)
            .await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(parse::<ErrorBody>(err).code, Some(ErrorCode::WrongState));
        let (status, _) = server
            .directory(
                "POST",
                &format!("{entry}/suspend"),
                Some(&admin.token),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(server.listed().await.len(), 1);
        let (_, all) = server
            .directory("GET", "/admin/instances", Some(&admin.token), None)
            .await;
        assert_eq!(parse::<Vec<Listing>>(all).len(), 2);
        let (status, _) = server
            .directory("DELETE", &entry, Some(&admin.token), None)
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (status, _) = server
            .directory("POST", &format!("{entry}/accept"), Some(&admin.token), None)
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn what_is_proposed_is_checked() {
        let server = directory_server();
        let admin = admin(&server).await;
        for (body, expected) in [
            (
                proposal("Les Copains", "https://velo.example.net"),
                ErrorCode::InvalidUsername,
            ),
            (
                proposal("copains", "http://velo.example.net"),
                ErrorCode::InvalidUrl,
            ),
            (
                proposal("copains", "https://velo.example.net/chemin"),
                ErrorCode::InvalidUrl,
            ),
            (
                proposal("copains", "https://localhost"),
                ErrorCode::InvalidUrl,
            ),
        ] {
            let (status, err) = server
                .directory("POST", "/instances", Some(&admin.token), Some(body))
                .await;
            assert_eq!(status, StatusCode::BAD_REQUEST);
            assert_eq!(parse::<ErrorBody>(err).code, Some(expected));
        }
        // The handle and the address of an entry are its own.
        for body in [
            proposal("rustine", "https://other.example.net"),
            proposal("other", "https://RUSTINE.example.org"),
        ] {
            let (status, err) = server
                .directory("POST", "/instances", Some(&admin.token), Some(body))
                .await;
            assert_eq!(status, StatusCode::CONFLICT);
            assert_eq!(parse::<ErrorBody>(err).code, Some(ErrorCode::HandleTaken));
        }
        assert!(server.new_mails().is_empty());
    }

    #[tokio::test]
    async fn deciding_is_for_administrators() {
        let server = directory_server();
        let admin = admin(&server).await;
        // A player: asked for, verified, approved.
        let ask = json!({ "username": "lea", "password": PASSWORD, "email": "lea@example.org" });
        server.call("POST", "/register", None, Some(ask)).await;
        let mail = server.new_mails().remove(0);
        let token = mail
            .body
            .split("#token=")
            .nth(1)
            .unwrap()
            .lines()
            .next()
            .unwrap()
            .to_string();
        server
            .call(
                "POST",
                "/email/verify",
                None,
                Some(json!({ "token": token })),
            )
            .await;
        let (_, users) = server
            .call(
                "GET",
                "/admin/users?state=pending",
                Some(&admin.token),
                None,
            )
            .await;
        let id = users[0]["id"].as_i64().unwrap();
        server
            .call(
                "POST",
                &format!("/admin/users/{id}/approve"),
                Some(&admin.token),
                None,
            )
            .await;
        let (_, session) = server
            .call(
                "POST",
                "/login",
                None,
                Some(json!({ "username": "lea", "password": PASSWORD })),
            )
            .await;
        let lea: Session = parse(session);
        server.new_mails();

        // She may propose, and no more than a few at a time.
        for n in 0..MAX_PENDING {
            let (status, _) = server
                .directory(
                    "POST",
                    "/instances",
                    Some(&lea.token),
                    Some(proposal(
                        &format!("club{n}"),
                        &format!("https://club{n}.example.net"),
                    )),
                )
                .await;
            assert_eq!(status, StatusCode::CREATED);
        }
        let (status, err) = server
            .directory(
                "POST",
                "/instances",
                Some(&lea.token),
                Some(proposal("club9", "https://club9.example.net")),
            )
            .await;
        assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(parse::<ErrorBody>(err).code, Some(ErrorCode::RateLimited));
        // She may not decide, nor see what waits.
        for (method, path) in [
            ("GET", "/admin/instances"),
            ("POST", "/admin/instances/2/accept"),
            ("DELETE", "/admin/instances/1"),
        ] {
            let (status, err) = server.directory(method, path, Some(&lea.token), None).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path}");
            assert_eq!(parse::<ErrorBody>(err).code, Some(ErrorCode::Forbidden));
        }
        assert_eq!(server.listed().await.len(), 1);
    }
}
