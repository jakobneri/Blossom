use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use blossom_service::Error;
use serde::Serialize;
use utoipa::ToSchema;

/// Fehlerantwort aller Endpunkte.
#[derive(Debug, Serialize, ToSchema)]
pub struct ErrorBody {
    /// Maschinenlesbar: `not_found`, `conflict`, `invalid`, `forbidden`, `unauthorized`, `rate_limited`, `internal`.
    pub error: &'static str,
    pub message: String,
    /// Bei `conflict`: aktuelle Version des Objekts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_version: Option<i64>,
}

#[derive(Debug)]
pub struct ApiError(pub Error);

impl From<Error> for ApiError {
    fn from(e: Error) -> Self {
        Self(e)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, code, current_version) = match &self.0 {
            Error::NotFound => (StatusCode::NOT_FOUND, "not_found", None),
            Error::Unauthorized => (StatusCode::UNAUTHORIZED, "unauthorized", None),
            Error::Conflict {
                current_version, ..
            } => (StatusCode::CONFLICT, "conflict", *current_version),
            Error::Validation(_) => (StatusCode::UNPROCESSABLE_ENTITY, "invalid", None),
            Error::Forbidden(_) | Error::AccountNotAllowed => {
                (StatusCode::FORBIDDEN, "forbidden", None)
            }
            Error::Store(e) => {
                tracing::error!(error = %e, "internal error");
                (StatusCode::INTERNAL_SERVER_ERROR, "internal", None)
            }
        };
        let message = match &self.0 {
            Error::Store(_) => "internal error".to_owned(),
            e => e.to_string(),
        };
        let body = ErrorBody {
            error: code,
            message,
            current_version,
        };
        let mut res = (status, Json(body)).into_response();
        if status == StatusCode::UNAUTHORIZED {
            // RFC 6750; mit OAuth kommt `resource_metadata` (RFC 9728) dazu.
            res.headers_mut().insert(
                axum::http::header::WWW_AUTHENTICATE,
                axum::http::HeaderValue::from_static("Bearer"),
            );
        }
        res
    }
}

pub type ApiResult<T> = Result<T, ApiError>;
