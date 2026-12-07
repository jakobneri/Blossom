use axum::{extract::FromRequestParts, http::request::Parts};
use blossom_service::{Error, domain::Actor};

use crate::{AppState, error::ApiError};

/// Authentifizierter Aufrufer aus `Authorization: Bearer <token>`.
pub struct Auth(pub Actor);

impl FromRequestParts<AppState> for Auth {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let token = parts
            .headers
            .get(axum::http::header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| {
                v.strip_prefix("Bearer ")
                    .or_else(|| v.strip_prefix("bearer "))
            })
            .map(|t| t.trim().to_owned())
            .ok_or(ApiError(Error::Unauthorized))?;
        let actor = crate::blocking(state, move |svc| svc.authenticate(&token)).await?;
        Ok(Auth(actor))
    }
}
