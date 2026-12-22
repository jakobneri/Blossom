//! Eigene Schriften (S1b): nur Nutzer. Die Datei kommt nur als `font/*` mit `nosniff` und
//! ohne Ausführung zurück.

use axum::{
    Json,
    extract::{Multipart, Path, State, multipart::MultipartError},
    http::{HeaderName, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use blossom_service::domain::{Id, ValidationError};
use blossom_service::{Error, Font, MAX_FONT_BYTES, font_mime};
use serde::Serialize;

use crate::{
    AppState,
    auth::Auth,
    blocking,
    error::{ApiError, ApiResult, ErrorBody},
};

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct FontList {
    pub items: Vec<Font>,
    pub total: usize,
    pub next_cursor: Option<String>,
}

/// Eigene Schriften des Nutzers.
#[utoipa::path(get, path = "/fonts", tag = "fonts",
    responses((status = 200, body = FontList), (status = 403, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn list(State(s): State<AppState>, Auth(a): Auth) -> ApiResult<Json<FontList>> {
    let items = blocking(&s, move |svc| svc.list_fonts(&a)).await?;
    Ok(Json(FontList {
        total: items.len(),
        items,
        next_cursor: None,
    }))
}

fn multipart_error(e: &MultipartError) -> ApiError {
    if e.status() == StatusCode::PAYLOAD_TOO_LARGE {
        ApiError(Error::TooLarge {
            max_bytes: MAX_FONT_BYTES as u64,
        })
    } else {
        ApiError(Error::Validation(ValidationError::new(
            "file",
            "invalid multipart body",
        )))
    }
}

/// Schrift hochladen: `multipart/form-data` mit `file` und optional `name`. Der Typ wird am
/// Inhalt bestimmt, größer als 1 MB bricht schon im Datenstrom ab.
#[utoipa::path(post, path = "/fonts", tag = "fonts",
    responses((status = 201, body = Font), (status = 403, body = ErrorBody), (status = 409, body = ErrorBody),
        (status = 413, body = ErrorBody), (status = 415, body = ErrorBody), (status = 422, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn upload(
    State(s): State<AppState>,
    Auth(a): Auth,
    mut form: Multipart,
) -> ApiResult<(StatusCode, Json<Font>)> {
    let mut name: Option<String> = None;
    let mut file: Option<(Option<String>, Vec<u8>)> = None;
    while let Some(mut field) = form.next_field().await.map_err(|e| multipart_error(&e))? {
        match field.name() {
            Some("name") if name.is_none() => {
                let text = field.text().await.map_err(|e| multipart_error(&e))?;
                if text.len() > 200 {
                    return Err(ApiError(Error::Validation(ValidationError::new(
                        "name",
                        "must be 1 to 40 characters",
                    ))));
                }
                name = Some(text);
            }
            Some("file") if file.is_none() => {
                let filename = field.file_name().map(str::to_owned);
                let mut data = Vec::new();
                while let Some(chunk) = field.chunk().await.map_err(|e| multipart_error(&e))? {
                    if data.len() + chunk.len() > MAX_FONT_BYTES {
                        // Abbruch, bevor mehr im Speicher liegt.
                        return Err(ApiError(Error::TooLarge {
                            max_bytes: MAX_FONT_BYTES as u64,
                        }));
                    }
                    data.extend_from_slice(&chunk);
                }
                file = Some((filename, data));
            }
            _ => {
                return Err(ApiError(Error::Validation(ValidationError::new(
                    "file",
                    "unexpected or repeated form field",
                ))));
            }
        }
    }
    let Some((filename, data)) = file else {
        return Err(ApiError(Error::Validation(ValidationError::new(
            "file",
            "the form field file is required",
        ))));
    };
    let font = blocking(&s, move |svc| {
        svc.upload_font(&a, name.as_deref(), filename.as_deref(), &data)
    })
    .await?;
    Ok((StatusCode::CREATED, Json(font)))
}

/// Schrift löschen. Wird sie noch benutzt, fällt die Einstellung beim Lesen auf den Standard zurück.
#[utoipa::path(delete, path = "/fonts/{id}", tag = "fonts", params(("id" = String, Path)),
    responses((status = 204), (status = 403, body = ErrorBody), (status = 404, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn delete(
    State(s): State<AppState>,
    Auth(a): Auth,
    Path(id): Path<Id>,
) -> ApiResult<StatusCode> {
    blocking(&s, move |svc| svc.delete_font(&a, id)).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Die Schriftdatei. Nur als `font/*`, mit `nosniff`, `sandbox` und langer Cache-Frist; der
/// Inhalt ändert sich unter einer ID nie.
#[utoipa::path(get, path = "/fonts/{id}/file", tag = "fonts", params(("id" = String, Path)),
    responses((status = 200, content_type = "font/woff2"), (status = 403, body = ErrorBody), (status = 404, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn file(
    State(s): State<AppState>,
    Auth(a): Auth,
    Path(id): Path<Id>,
) -> ApiResult<Response> {
    let f = blocking(&s, move |svc| svc.font_file(&a, id)).await?;
    let h = |name: &'static str, value: &'static str| {
        (
            HeaderName::from_static(name),
            HeaderValue::from_static(value),
        )
    };
    Ok((
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static(font_mime(f.format)),
            ),
            h("x-content-type-options", "nosniff"),
            h("content-disposition", "attachment"),
            h("content-security-policy", "sandbox"),
            h("cross-origin-resource-policy", "same-origin"),
            h("cache-control", "private, max-age=31536000, immutable"),
        ],
        f.data,
    )
        .into_response())
}
