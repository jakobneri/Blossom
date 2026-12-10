use axum::{
    Json,
    extract::State,
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use blossom_service::{Error, SESSION_COOKIE, SESSION_TTL_MS, SessionInfo};
use serde::Deserialize;
use utoipa::ToSchema;

use crate::{
    AppState,
    auth::{CSRF_HEADER, read_cookie},
    blocking,
    error::{ApiError, ApiResult, ErrorBody},
};

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct TokenLoginRequest {
    pub token: String,
}

/// Lokale Anmeldung mit einem API-Token: setzt das HttpOnly-Session-Cookie.
#[utoipa::path(post, path = "/session/token", tag = "system", request_body = TokenLoginRequest,
    responses((status = 200, body = SessionInfo), (status = 401, body = ErrorBody)))]
pub async fn login_token(
    State(s): State<AppState>,
    Json(req): Json<TokenLoginRequest>,
) -> ApiResult<Response> {
    let (session, info) = blocking(&s, move |svc| svc.login_api_token(&req.token)).await?;
    let max_age = (SESSION_TTL_MS / 1000).max(0);
    let mut res = Json(info).into_response();
    res.headers_mut().insert(
        header::SET_COOKIE,
        HeaderValue::from_str(&format!(
            "{SESSION_COOKIE}={}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age}",
            session.token
        ))
        .expect("static cookie"),
    );
    Ok(res)
}

/// Aktuelle Web-Session (nach Google-Login) inkl. CSRF-Token.
#[utoipa::path(get, path = "/session", tag = "system",
    responses((status = 200, body = SessionInfo), (status = 401, body = ErrorBody)))]
pub async fn info(State(s): State<AppState>, headers: HeaderMap) -> ApiResult<Json<SessionInfo>> {
    let token = read_cookie(&headers, SESSION_COOKIE).ok_or(ApiError(Error::Unauthorized))?;
    Ok(Json(
        blocking(&s, move |svc| svc.session_info(&token)).await?,
    ))
}

/// Abmelden: Session löschen, Cookie entfernen. Braucht das CSRF-Token.
#[utoipa::path(post, path = "/session/logout", tag = "system",
    responses((status = 204), (status = 401, body = ErrorBody)))]
pub async fn logout(State(s): State<AppState>, headers: HeaderMap) -> ApiResult<Response> {
    let token = read_cookie(&headers, SESSION_COOKIE).ok_or(ApiError(Error::Unauthorized))?;
    let csrf = headers
        .get(CSRF_HEADER)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    blocking(&s, move |svc| {
        let auth = svc.authenticate_session(&token)?;
        if csrf.as_deref() != Some(auth.csrf.as_str()) {
            return Err(Error::Unauthorized);
        }
        svc.logout(&token)
    })
    .await?;
    let mut res = StatusCode::NO_CONTENT.into_response();
    res.headers_mut().insert(
        header::SET_COOKIE,
        HeaderValue::from_str(&format!(
            "{SESSION_COOKIE}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0"
        ))
        .expect("static cookie"),
    );
    Ok(res)
}
