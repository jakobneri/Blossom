use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use blossom_service::{EntityCandidate, Error};
use serde::Serialize;
use utoipa::ToSchema;

/// Fehlerantwort aller Endpunkte.
#[derive(Debug, Serialize, ToSchema)]
pub struct ErrorBody {
    /// Maschinenlesbar: `not_found`, `conflict`, `read_only`, `ambiguous`, `invalid`, `forbidden`, `unauthorized`, `rate_limited`, `internal`.
    pub error: &'static str,
    pub message: String,
    /// Bei `conflict`: aktuelle Version des Objekts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_version: Option<i64>,
    /// Bei `ambiguous`: alle Entitäten, auf die der Name passt.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub candidates: Option<Vec<EntityCandidate>>,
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
            Error::Ambiguous { .. } => (StatusCode::CONFLICT, "ambiguous", None),
            Error::Validation(_) => (StatusCode::UNPROCESSABLE_ENTITY, "invalid", None),
            Error::Forbidden(_) | Error::AccountNotAllowed => {
                (StatusCode::FORBIDDEN, "forbidden", None)
            }
            Error::ReadOnly => (StatusCode::CONFLICT, "read_only", None),
            Error::Store(e) => {
                tracing::error!(error = %e, "internal error");
                (StatusCode::INTERNAL_SERVER_ERROR, "internal", None)
            }
        };
        let message = match &self.0 {
            Error::Store(_) => "internal error".to_owned(),
            e => e.to_string(),
        };
        let candidates = match self.0 {
            Error::Ambiguous { candidates } => Some(candidates),
            _ => None,
        };
        let body = ErrorBody {
            error: code,
            message,
            current_version,
            candidates,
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

#[cfg(test)]
mod tests {
    use super::*;
    use blossom_service::domain::Id;

    #[tokio::test]
    async fn ambiguous_lists_candidates() {
        let id = Id::new();
        let candidate = EntityCandidate {
            id,
            name: "Sicherung".into(),
            entity_type: "topic".into(),
        };
        let error = Error::Ambiguous {
            candidates: vec![candidate.clone(), candidate],
        };
        let res = ApiError(error).into_response();
        assert_eq!(res.status(), StatusCode::CONFLICT);
        let bytes = axum::body::to_bytes(res.into_body(), 4096).await.unwrap();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body["error"], "ambiguous");
        assert_eq!(body["message"], "name matches 2 entities, use an id");
        let first = serde_json::json!({"id": id, "name": "Sicherung", "type": "topic"});
        assert_eq!(body["candidates"][0], first);
        assert!(body.get("current_version").is_none());
    }
}
