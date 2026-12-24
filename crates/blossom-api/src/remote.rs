//! Verbindung zu einer fremden Blossom-Instanz (ADR 0030, Business B5).
//!
//! Verwaltung unter `/remote-instances`. Dazu die Weiterleitung: Ein Aufruf mit
//! `X-Workspace: remote:<id>/<team>` an einen Inhalts-Endpunkt geht, nach Prüfung von Nutzer,
//! Pfad und Größe, mit dem gespeicherten Token an das Team der anderen Instanz.

use axum::{
    Json,
    body::{Body, to_bytes},
    extract::{FromRequestParts, Path, Request, State},
    http::{HeaderValue, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use blossom_service::{
    Error, MAX_FORWARD_BODY, RemoteCall, RemoteGrantInfo, RemoteInstanceInfo, RemoteLinked,
    RemoteTeam, domain::Id,
};
use serde::Deserialize;
use utoipa::ToSchema;

use crate::{
    AppState,
    auth::{Auth, WORKSPACE_HEADER},
    blocking,
    error::{ApiError, ApiResult, ErrorBody},
};

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct LinkRequest {
    /// Anzeigename der Verbindung.
    pub name: String,
    /// Adresse der anderen Instanz, nur `https://host[:port]`.
    pub url: String,
    /// API-Token eines Kontos auf der anderen Instanz (am besten ohne Admin-Scope).
    pub token: String,
}

#[utoipa::path(get, path = "/remote-instances", tag = "workspaces",
    responses((status = 200, body = Vec<RemoteInstanceInfo>)), security(("bearer" = [])))]
pub async fn list(
    State(s): State<AppState>,
    Auth(a): Auth,
) -> ApiResult<Json<Vec<RemoteInstanceInfo>>> {
    Ok(Json(
        blocking(&s, move |svc| svc.list_remote_instances(&a)).await?,
    ))
}

/// Verbindet mit einer anderen Instanz. Adresse und Token werden mit einem ersten Aufruf
/// geprüft; der Token wird verschlüsselt gespeichert und nie wieder ausgegeben.
#[utoipa::path(post, path = "/remote-instances", tag = "workspaces", request_body = LinkRequest,
    responses((status = 201, body = RemoteLinked), (status = 422, body = ErrorBody),
        (status = 502, body = ErrorBody)), security(("bearer" = [])))]
pub async fn link(
    State(s): State<AppState>,
    Auth(a): Auth,
    Json(req): Json<LinkRequest>,
) -> ApiResult<(StatusCode, Json<RemoteLinked>)> {
    let linked = blocking(&s, move |svc| {
        svc.add_remote_instance(&a, &req.name, &req.url, &req.token)
    })
    .await?;
    Ok((StatusCode::CREATED, Json(linked)))
}

#[utoipa::path(delete, path = "/remote-instances/{id}", tag = "workspaces",
    responses((status = 204), (status = 404, body = ErrorBody)), security(("bearer" = [])))]
pub async fn unlink(
    State(s): State<AppState>,
    Auth(a): Auth,
    Path(id): Path<Id>,
) -> ApiResult<StatusCode> {
    blocking(&s, move |svc| svc.delete_remote_instance(&a, id)).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Die Teams, die der Token auf der anderen Instanz sieht.
#[utoipa::path(get, path = "/remote-instances/{id}/teams", tag = "workspaces",
    responses((status = 200, body = Vec<RemoteTeam>), (status = 404, body = ErrorBody),
        (status = 502, body = ErrorBody)), security(("bearer" = [])))]
pub async fn teams(
    State(s): State<AppState>,
    Auth(a): Auth,
    Path(id): Path<Id>,
) -> ApiResult<Json<Vec<RemoteTeam>>> {
    Ok(Json(
        blocking(&s, move |svc| svc.remote_teams(&a, id)).await?,
    ))
}

/// `remote:<id>/<team>` aus dem Header `X-Workspace`.
fn parse_target(value: &str) -> Option<(Id, &str)> {
    let rest = value.strip_prefix("remote:")?;
    let (id, team) = rest.split_once('/')?;
    Some((id.parse().ok()?, team))
}

/// Leitet Anfragen mit `X-Workspace: remote:…` an die andere Instanz weiter; alle anderen
/// gehen unverändert durch. Es werden nur Methode, Pfad mit Query, Inhaltstyp und Body
/// übernommen, nie Cookies oder Header des Aufrufers.
pub async fn forward(State(s): State<AppState>, req: Request, next: Next) -> Response {
    let target = req
        .headers()
        .get(WORKSPACE_HEADER)
        .and_then(|v| v.to_str().ok())
        .filter(|v| v.starts_with("remote:"))
        .map(str::to_owned);
    let Some(target) = target else {
        return next.run(req).await;
    };
    match proxy(&s, req, &target).await {
        Ok(res) => res,
        Err(e) => e.into_response(),
    }
}

async fn proxy(s: &AppState, req: Request, target: &str) -> Result<Response, ApiError> {
    let (mut parts, body) = req.into_parts();
    // Anmeldung wie überall, mit CSRF-Prüfung für Cookie-Sitzungen.
    let Auth(actor) = Auth::from_request_parts(&mut parts, s).await?;
    let (id, team) = parse_target(target).ok_or(ApiError(Error::NotFound))?;
    let team = team.to_owned();
    let uri = parts.uri.clone();
    let pq = uri.path_and_query().map(|p| p.as_str()).unwrap_or("/");
    let pq = pq.strip_prefix("/api/v1").unwrap_or(pq).to_owned();
    let method = parts.method.as_str().to_owned();
    let content_type = parts
        .headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let body = to_bytes(Body::new(body), MAX_FORWARD_BODY)
        .await
        .map_err(|_| {
            ApiError(Error::TooLarge {
                max_bytes: MAX_FORWARD_BODY as u64,
            })
        })?;
    let call = RemoteCall {
        workspace: team,
        method,
        path_and_query: pq,
        content_type,
        body: body.to_vec(),
    };
    let res = blocking(s, move |svc| svc.remote_request(&actor, id, call)).await?;
    let mut out = Response::new(Body::from(res.body));
    *out.status_mut() = StatusCode::from_u16(res.status).unwrap_or(StatusCode::BAD_GATEWAY);
    // Fremde Inhalte nie als Seite ausliefern: nur JSON bleibt JSON, alles andere ist ein Download.
    let is_json = res.content_type.as_deref().is_some_and(|c| {
        c.trim()
            .to_ascii_lowercase()
            .starts_with("application/json")
    });
    let h = out.headers_mut();
    if is_json {
        h.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        );
    } else {
        h.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/octet-stream"),
        );
        h.insert(
            header::CONTENT_DISPOSITION,
            HeaderValue::from_static("attachment"),
        );
    }
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    Ok(out)
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct GrantRequest {
    /// Team auf der anderen Instanz (Slug).
    pub workspace: String,
    /// Agent-Token der anderen Instanz (dort unter Agenten angelegt, nicht der eigene Nutzer-Token).
    pub token: String,
}

/// Freigaben eines Agenten für Teams verbundener Instanzen.
#[utoipa::path(get, path = "/clients/{id}/remote-grants", tag = "workspaces",
    responses((status = 200, body = Vec<RemoteGrantInfo>), (status = 404, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn grants(
    State(s): State<AppState>,
    Auth(a): Auth,
    Path(id): Path<Id>,
) -> ApiResult<Json<Vec<RemoteGrantInfo>>> {
    Ok(Json(
        blocking(&s, move |svc| svc.list_remote_agent_grants(&a, id)).await?,
    ))
}

/// Gibt dem Agenten ein Team einer verbundenen Instanz frei. Mit der Freigabe kann der Agent
/// dort lesen und, wenn die andere Instanz es erlaubt, schreiben.
#[utoipa::path(put, path = "/clients/{id}/remote-grants/{remote}", tag = "workspaces",
    request_body = GrantRequest,
    responses((status = 200, body = RemoteGrantInfo), (status = 422, body = ErrorBody),
        (status = 502, body = ErrorBody)), security(("bearer" = [])))]
pub async fn grant(
    State(s): State<AppState>,
    Auth(a): Auth,
    Path((id, remote)): Path<(Id, Id)>,
    Json(req): Json<GrantRequest>,
) -> ApiResult<Json<RemoteGrantInfo>> {
    Ok(Json(
        blocking(&s, move |svc| {
            svc.grant_remote_agent(&a, id, remote, &req.workspace, &req.token)
        })
        .await?,
    ))
}

#[utoipa::path(delete, path = "/clients/{id}/remote-grants/{remote}", tag = "workspaces",
    responses((status = 204), (status = 404, body = ErrorBody)), security(("bearer" = [])))]
pub async fn revoke(
    State(s): State<AppState>,
    Auth(a): Auth,
    Path((id, remote)): Path<(Id, Id)>,
) -> ApiResult<StatusCode> {
    blocking(&s, move |svc| svc.revoke_remote_agent(&a, id, remote)).await?;
    Ok(StatusCode::NO_CONTENT)
}
