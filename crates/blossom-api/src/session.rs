use axum::{
    Json,
    extract::State,
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use blossom_service::{
    Error, NewSession, SESSION_COOKIE, SESSION_TTL_MS, SessionInfo, SetupRequest, SetupStatus,
};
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
    Ok(with_session_cookie(info, &session))
}

pub(crate) fn with_session_cookie(info: SessionInfo, session: &NewSession) -> Response {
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
    res
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PasswordLoginRequest {
    pub email: String,
    pub password: String,
}

/// Anmeldung mit lokalem Konto (E-Mail und Passwort): setzt das Session-Cookie.
#[utoipa::path(post, path = "/session/login", tag = "system", request_body = PasswordLoginRequest,
    responses((status = 200, body = SessionInfo), (status = 401, body = ErrorBody)))]
pub async fn login_password(
    State(s): State<AppState>,
    Json(req): Json<PasswordLoginRequest>,
) -> ApiResult<Response> {
    let (session, info) =
        blocking(&s, move |svc| svc.login_password(&req.email, &req.password)).await?;
    Ok(with_session_cookie(info, &session))
}

/// Öffentlicher Zustand für Loginseite und Setup-Assistent.
#[utoipa::path(get, path = "/setup/status", tag = "system",
    responses((status = 200, body = SetupStatus)))]
pub async fn setup_status(State(s): State<AppState>) -> ApiResult<Json<SetupStatus>> {
    Ok(Json(blocking(&s, |svc| svc.setup_status()).await?))
}

/// Browser-Setup: legt mit dem Token aus dem Server-Log den ersten Admin an (einmalig).
#[utoipa::path(post, path = "/setup", tag = "system", request_body = SetupRequest,
    responses((status = 200, body = SessionInfo), (status = 401, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn setup(
    State(s): State<AppState>,
    Json(req): Json<SetupRequest>,
) -> ApiResult<Response> {
    let (session, info) = blocking(&s, move |svc| svc.complete_setup(&req)).await?;
    Ok(with_session_cookie(info, &session))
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
