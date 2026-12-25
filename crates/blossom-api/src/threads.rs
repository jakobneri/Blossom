//! Agent-Threads in Teams (ADR 0031). Der Workspace kommt aus dem Header `X-Workspace`.

use axum::{
    Json,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
};
use blossom_service::{
    CallRequest, NewThread, NewThreadMessage, ThreadAgent, ThreadDetail, ThreadMessage,
    ThreadPatch, ThreadSummary, WakeHookCreated, WakeSetting, domain::Id,
};
use serde::Deserialize;
use utoipa::{IntoParams, ToSchema};

use crate::{
    AppState,
    auth::{Auth, WORKSPACE_HEADER},
    blocking,
    error::{ApiResult, ErrorBody},
};

fn workspace(h: &HeaderMap) -> Option<String> {
    h.get(WORKSPACE_HEADER)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned)
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct ThreadQuery {
    /// `open` oder `done`; ohne Angabe alle.
    pub status: Option<String>,
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct SinceQuery {
    /// Nur Nachrichten nach diesem Zeitpunkt (Unix-Millisekunden).
    pub since: Option<i64>,
}

/// Threads des Teams, zuletzt geschriebene zuerst.
#[utoipa::path(get, path = "/threads", tag = "threads", params(ThreadQuery),
    responses((status = 200, body = Vec<ThreadSummary>), (status = 404, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn list(
    State(s): State<AppState>,
    Auth(a): Auth,
    h: HeaderMap,
    Query(q): Query<ThreadQuery>,
) -> ApiResult<Json<Vec<ThreadSummary>>> {
    let ws = workspace(&h);
    Ok(Json(
        blocking(&s, move |svc| {
            svc.list_threads(&a, ws.as_deref(), q.status.as_deref())
        })
        .await?,
    ))
}

/// Legt einen Thread an, optional mit erster Nachricht und Rufen an Agenten. Nur Nutzer.
#[utoipa::path(post, path = "/threads", tag = "threads", request_body = NewThread,
    responses((status = 201, body = ThreadDetail), (status = 403, body = ErrorBody), (status = 422, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn create(
    State(s): State<AppState>,
    Auth(a): Auth,
    h: HeaderMap,
    Json(body): Json<NewThread>,
) -> ApiResult<(StatusCode, Json<ThreadDetail>)> {
    let ws = workspace(&h);
    let d = blocking(&s, move |svc| svc.create_thread(&a, ws.as_deref(), body)).await?;
    Ok((StatusCode::CREATED, Json(d)))
}

/// Ein Thread mit Nachrichten (höchstens 200) und Rufen. Öffnen markiert ihn als gelesen.
#[utoipa::path(get, path = "/threads/{id}", tag = "threads",
    params(("id" = String, Path), SinceQuery),
    responses((status = 200, body = ThreadDetail), (status = 404, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn get(
    State(s): State<AppState>,
    Auth(a): Auth,
    h: HeaderMap,
    Path(id): Path<Id>,
    Query(q): Query<SinceQuery>,
) -> ApiResult<Json<ThreadDetail>> {
    let ws = workspace(&h);
    Ok(Json(
        blocking(&s, move |svc| {
            svc.get_thread(&a, ws.as_deref(), id, q.since)
        })
        .await?,
    ))
}

/// Titel ändern oder den Thread erledigen und wieder öffnen. Nur Nutzer.
#[utoipa::path(patch, path = "/threads/{id}", tag = "threads", request_body = ThreadPatch,
    params(("id" = String, Path)),
    responses((status = 200, body = ThreadSummary), (status = 404, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn patch(
    State(s): State<AppState>,
    Auth(a): Auth,
    h: HeaderMap,
    Path(id): Path<Id>,
    Json(body): Json<ThreadPatch>,
) -> ApiResult<Json<ThreadSummary>> {
    let ws = workspace(&h);
    Ok(Json(
        blocking(&s, move |svc| {
            svc.update_thread(&a, ws.as_deref(), id, body)
        })
        .await?,
    ))
}

/// Schreibt eine Nachricht. Nutzer dürfen mit `call` Agenten rufen, auch mehrere zugleich.
#[utoipa::path(post, path = "/threads/{id}/messages", tag = "threads", request_body = NewThreadMessage,
    params(("id" = String, Path)),
    responses((status = 201, body = ThreadMessage), (status = 403, body = ErrorBody), (status = 409, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn post_message(
    State(s): State<AppState>,
    Auth(a): Auth,
    h: HeaderMap,
    Path(id): Path<Id>,
    Json(body): Json<NewThreadMessage>,
) -> ApiResult<(StatusCode, Json<ThreadMessage>)> {
    let ws = workspace(&h);
    let m = blocking(&s, move |svc| {
        svc.post_thread_message(&a, ws.as_deref(), id, body)
    })
    .await?;
    Ok((StatusCode::CREATED, Json(m)))
}

/// Agenten, die in diesem Team gerufen werden dürfen.
#[utoipa::path(get, path = "/threads/agents", tag = "threads",
    responses((status = 200, body = Vec<ThreadAgent>)), security(("bearer" = [])))]
pub async fn agents(
    State(s): State<AppState>,
    Auth(a): Auth,
    h: HeaderMap,
) -> ApiResult<Json<Vec<ThreadAgent>>> {
    let ws = workspace(&h);
    Ok(Json(
        blocking(&s, move |svc| svc.list_thread_agents(&a, ws.as_deref())).await?,
    ))
}

/// Rufe an meine Agenten, die auf meine Bestätigung warten, über alle Teams.
#[utoipa::path(get, path = "/agent-calls", tag = "threads",
    responses((status = 200, body = Vec<CallRequest>)), security(("bearer" = [])))]
pub async fn requests(
    State(s): State<AppState>,
    Auth(a): Auth,
) -> ApiResult<Json<Vec<CallRequest>>> {
    Ok(Json(
        blocking(&s, move |svc| svc.list_call_requests(&a)).await?,
    ))
}

/// Bestätigt einen Ruf an einen eigenen Agenten.
#[utoipa::path(post, path = "/agent-calls/{id}/approve", tag = "threads",
    params(("id" = String, Path)),
    responses((status = 204), (status = 404, body = ErrorBody), (status = 409, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn approve(
    State(s): State<AppState>,
    Auth(a): Auth,
    Path(id): Path<Id>,
) -> ApiResult<StatusCode> {
    blocking(&s, move |svc| svc.decide_call(&a, id, true)).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Lehnt einen Ruf an einen eigenen Agenten ab.
#[utoipa::path(post, path = "/agent-calls/{id}/deny", tag = "threads",
    params(("id" = String, Path)),
    responses((status = 204), (status = 404, body = ErrorBody), (status = 409, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn deny(
    State(s): State<AppState>,
    Auth(a): Auth,
    Path(id): Path<Id>,
) -> ApiResult<StatusCode> {
    blocking(&s, move |svc| svc.decide_call(&a, id, false)).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Wer meine Agenten rufen darf, je Verbindung.
#[utoipa::path(get, path = "/agent-wake", tag = "threads",
    responses((status = 200, body = Vec<WakeSetting>)), security(("bearer" = [])))]
pub async fn wake_list(
    State(s): State<AppState>,
    Auth(a): Auth,
) -> ApiResult<Json<Vec<WakeSetting>>> {
    Ok(Json(
        blocking(&s, move |svc| svc.list_wake_settings(&a)).await?,
    ))
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct WakeBody {
    /// `owner` (Standard), `members` oder `off`.
    pub wake_by: String,
}

/// Stellt ein, wer diese Agent-Verbindung rufen darf. Nur der Besitzer.
#[utoipa::path(put, path = "/agent-wake/{id}", tag = "threads", request_body = WakeBody,
    params(("id" = String, Path)),
    responses((status = 204), (status = 404, body = ErrorBody), (status = 422, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn wake_set(
    State(s): State<AppState>,
    Auth(a): Auth,
    Path(id): Path<Id>,
    Json(body): Json<WakeBody>,
) -> ApiResult<StatusCode> {
    blocking(&s, move |svc| svc.set_wake_setting(&a, id, &body.wake_by)).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct HookBody {
    /// `https://…`-Adresse, die einen bestätigten Ruf gemeldet bekommt.
    pub url: String,
}

/// Trägt die Weck-Adresse einer Agent-Verbindung ein und gibt das Geheimnis zum Prüfen der
/// Signatur zurück. Es wird nur dieses eine Mal gezeigt. Nur der Besitzer.
#[utoipa::path(put, path = "/agent-wake/{id}/hook", tag = "threads", request_body = HookBody,
    params(("id" = String, Path)),
    responses((status = 200, body = WakeHookCreated), (status = 404, body = ErrorBody), (status = 422, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn hook_set(
    State(s): State<AppState>,
    Auth(a): Auth,
    Path(id): Path<Id>,
    Json(body): Json<HookBody>,
) -> ApiResult<Json<WakeHookCreated>> {
    Ok(Json(
        blocking(&s, move |svc| svc.set_wake_hook(&a, id, &body.url)).await?,
    ))
}

/// Entfernt die Weck-Adresse.
#[utoipa::path(delete, path = "/agent-wake/{id}/hook", tag = "threads",
    params(("id" = String, Path)),
    responses((status = 204), (status = 404, body = ErrorBody)), security(("bearer" = [])))]
pub async fn hook_clear(
    State(s): State<AppState>,
    Auth(a): Auth,
    Path(id): Path<Id>,
) -> ApiResult<StatusCode> {
    blocking(&s, move |svc| svc.clear_wake_hook(&a, id)).await?;
    Ok(StatusCode::NO_CONTENT)
}
