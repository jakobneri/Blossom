use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use blossom_service::{ConflictItem, EntityCandidate, Error};
use serde::Serialize;
use utoipa::ToSchema;

/// Fehlerantwort aller Endpunkte.
#[derive(Debug, Serialize, ToSchema)]
pub struct ErrorBody {
    /// Maschinenlesbar: `not_found`, `conflict`, `read_only`, `ambiguous`, `field_not_empty`, `invalid`, `forbidden`, `unauthorized`, `rate_limited`, `internal`.
    pub error: &'static str,
    pub message: String,
    /// Bei `conflict`: aktuelle Version des Objekts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_version: Option<i64>,
    /// Bei `ambiguous`: alle Entitäten, auf die der Name passt.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub candidates: Option<Vec<EntityCandidate>>,
    /// Bei `conflict` in einer Sammel-Anfrage: die Einträge mit neuerer Version.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conflicts: Option<Vec<ConflictItem>>,
    /// Bei `field_not_empty`: was das Feld noch enthält.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blocked_by: Option<BlockedBy>,
    /// Bei `right_missing`: das fehlende Recht (`read`, `save`, `delete`, `settings`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub right: Option<String>,
    /// Bei `locked`: alle gesperrten Einträge der Anfrage.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entries: Option<Vec<blossom_service::LockedEntry>>,
    /// Bei `conflict` auf dem Zurücknehmen einer Einstellung: Schlüssel, die sich seitdem geändert haben.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conflicting_keys: Option<Vec<String>>,
    /// Bei `too_large`: das Limit in Byte.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_bytes: Option<u64>,
}

/// Was ein Feld noch enthält.
#[derive(Debug, Serialize, ToSchema)]
pub struct BlockedBy {
    pub field: String,
    pub topics: i64,
    pub entries: i64,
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
            Error::Conflicts(_) => (StatusCode::CONFLICT, "conflict", None),
            Error::UndoConflict {
                current_version, ..
            } => (StatusCode::CONFLICT, "conflict", Some(*current_version)),
            Error::Ambiguous { .. } => (StatusCode::CONFLICT, "ambiguous", None),
            Error::TopicExists { .. } => (StatusCode::CONFLICT, "topic_exists", None),
            Error::FieldNotEmpty { .. } => (StatusCode::CONFLICT, "field_not_empty", None),
            Error::Validation(_) => (StatusCode::UNPROCESSABLE_ENTITY, "invalid", None),
            Error::Forbidden(_) | Error::UserOnly | Error::AccountNotAllowed => {
                (StatusCode::FORBIDDEN, "forbidden", None)
            }
            Error::TooLarge { .. } => (StatusCode::PAYLOAD_TOO_LARGE, "too_large", None),
            Error::UnsupportedType => {
                (StatusCode::UNSUPPORTED_MEDIA_TYPE, "unsupported_type", None)
            }
            Error::ReadOnly => (StatusCode::CONFLICT, "read_only", None),
            Error::RightMissing(_) => (StatusCode::FORBIDDEN, "right_missing", None),
            Error::Locked { .. } => (StatusCode::LOCKED, "locked", None),
            Error::Upstream(_) => (StatusCode::BAD_GATEWAY, "bad_gateway", None),
            Error::Store(e) => {
                tracing::error!(error = %e, "internal error");
                (StatusCode::INTERNAL_SERVER_ERROR, "internal", None)
            }
        };
        let mut message = match &self.0 {
            Error::Store(_) => "internal error".to_owned(),
            e => e.to_string(),
        };
        let right = match &self.0 {
            Error::RightMissing(r) => Some((*r).to_owned()),
            _ => None,
        };
        let max_bytes = match &self.0 {
            Error::TooLarge { max_bytes } => Some(*max_bytes),
            _ => None,
        };
        let conflicting_keys = match &self.0 {
            Error::UndoConflict {
                conflicting_keys, ..
            } => Some(conflicting_keys.clone()),
            _ => None,
        };
        let (candidates, blocked_by, conflicts, entries) = match self.0 {
            Error::Ambiguous { candidates } => (Some(candidates), None, None, None),
            Error::TopicExists { existing } => {
                // Die vorhandene ID steht in `message`, damit die Oberfläche zusammenlegen kann.
                message = format!("{message} ({existing})");
                (None, None, None, None)
            }
            Error::Conflicts(items) => (None, None, Some(items), None),
            Error::Locked { entries } => (None, None, None, Some(entries)),
            Error::FieldNotEmpty {
                field,
                topics,
                entries,
            } => (
                None,
                Some(BlockedBy {
                    field,
                    topics,
                    entries,
                }),
                None,
                None,
            ),
            _ => (None, None, None, None),
        };
        let body = ErrorBody {
            error: code,
            message,
            current_version,
            candidates,
            conflicts,
            blocked_by,
            right,
            entries,
            conflicting_keys,
            max_bytes,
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
            field: None,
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

    #[tokio::test]
    async fn field_not_empty_names_what_blocks() {
        let error = Error::FieldNotEmpty {
            field: "garten".into(),
            topics: 2,
            entries: 7,
        };
        let res = ApiError(error).into_response();
        assert_eq!(res.status(), StatusCode::CONFLICT);
        let bytes = axum::body::to_bytes(res.into_body(), 4096).await.unwrap();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body["error"], "field_not_empty");
        assert_eq!(body["message"], "field still contains topics or entries");
        assert_eq!(
            body["blocked_by"],
            serde_json::json!({ "field": "garten", "topics": 2, "entries": 7 })
        );
    }
}
