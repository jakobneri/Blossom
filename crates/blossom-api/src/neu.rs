//! Felder, Themen und Gelesen-Marken der neuen Oberfläche (ADR 0026, docs/neu/vertrag.md).

use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use blossom_service::{
    AssignRequest, AssignResponse, EntryCreated, EntryDetail, EntryKind, EntryPage, EntryQuery,
    FieldSearch, FieldSearchQuery, FieldsView, MergeRequest, NewEntry, NewRule, NewTopic,
    ReadRequest, ReshapeView, RuleList, RulePatch, SavedRule, SuggestRequest, SuggestResponse,
    TopicPatch, TopicView, domain::Id,
};

use crate::{
    AppState,
    auth::WsAuth,
    blocking,
    error::{ApiResult, ErrorBody},
};

/// Felder aus den Einstellungen mit Themen, Zahlen, Gewicht und Farbtönen.
#[utoipa::path(get, path = "/fields", tag = "neu",
    responses((status = 200, body = FieldsView), (status = 403, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn fields(State(s): State<AppState>, WsAuth(a): WsAuth) -> ApiResult<Json<FieldsView>> {
    Ok(Json(blocking(&s, move |svc| svc.list_fields(&a)).await?))
}

/// Die letzten Umbauten der Felder (zusammengelegt, geteilt, aufgelöst), neueste zuerst.
#[utoipa::path(get, path = "/fields/reshapes", tag = "neu",
    responses((status = 200, body = Vec<ReshapeView>), (status = 403, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn reshapes(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
) -> ApiResult<Json<Vec<ReshapeView>>> {
    Ok(Json(blocking(&s, move |svc| svc.list_reshapes(&a)).await?))
}

/// Nimmt einen Umbau zurück, samt Zuordnungen und Feldern. Nur Nutzer.
#[utoipa::path(post, path = "/fields/reshapes/{id}/undo", tag = "neu",
    params(("id" = Id, Path, description = "Umbau")),
    responses((status = 200, body = ReshapeView), (status = 403, body = ErrorBody),
        (status = 404, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn undo_reshape(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Path(id): Path<Id>,
) -> ApiResult<Json<ReshapeView>> {
    Ok(Json(
        blocking(&s, move |svc| svc.undo_reshape(&a, id)).await?,
    ))
}

/// Merkt die gelesene Version von Einträgen (höchstens 200). Unbekannte werden übergangen.
#[utoipa::path(post, path = "/entries/read", tag = "neu", request_body = ReadRequest,
    responses((status = 204), (status = 403, body = ErrorBody), (status = 422, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn mark_read(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Json(req): Json<ReadRequest>,
) -> ApiResult<StatusCode> {
    blocking(&s, move |svc| svc.mark_entries_read(&a, req)).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Einträge auflisten, neueste Änderung zuerst. Filter gelten zusammen; `unassigned` mit
/// `field` oder `topic` ist 422.
#[utoipa::path(get, path = "/entries", tag = "neu", params(EntryQuery),
    responses((status = 200, body = EntryPage), (status = 422, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn entries(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Query(q): Query<EntryQuery>,
) -> ApiResult<Json<EntryPage>> {
    Ok(Json(
        blocking(&s, move |svc| svc.list_entries(&a, &q)).await?,
    ))
}

/// Ein Eintrag mit Text und Verbindungen. Markiert nichts als gelesen.
#[utoipa::path(get, path = "/entries/{kind}/{id}", tag = "neu",
    params(("kind" = EntryKind, Path), ("id" = String, Path)),
    responses((status = 200, body = EntryDetail), (status = 404, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn entry(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Path((kind, id)): Path<(EntryKind, Id)>,
) -> ApiResult<Json<EntryDetail>> {
    Ok(Json(
        blocking(&s, move |svc| svc.get_entry(&a, kind, id)).await?,
    ))
}

/// Suche wie `/search`, Treffer nach Feld gruppiert.
#[utoipa::path(get, path = "/search/fields", tag = "neu", params(FieldSearchQuery),
    responses((status = 200, body = FieldSearch)), security(("bearer" = [])))]
pub async fn search_fields(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Query(q): Query<FieldSearchQuery>,
) -> ApiResult<Json<FieldSearch>> {
    Ok(Json(
        blocking(&s, move |svc| svc.search_fields(&a, &q)).await?,
    ))
}

/// Ziel für einen Text vorschlagen (feste Regel, genanntes Thema, ähnliche Einträge).
#[utoipa::path(post, path = "/entries/suggest", tag = "neu", request_body = SuggestRequest,
    responses((status = 200, body = SuggestResponse), (status = 422, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn suggest(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Json(req): Json<SuggestRequest>,
) -> ApiResult<Json<SuggestResponse>> {
    Ok(Json(
        blocking(&s, move |svc| svc.suggest_target(&a, &req)).await?,
    ))
}

/// Einträge zuordnen oder lösen (höchstens 200, alle oder keiner). 409 mit `conflicts`.
#[utoipa::path(post, path = "/entries/assign", tag = "neu", request_body = AssignRequest,
    responses((status = 200, body = AssignResponse), (status = 409, body = ErrorBody),
        (status = 422, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn assign(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Json(req): Json<AssignRequest>,
) -> ApiResult<Json<AssignResponse>> {
    Ok(Json(
        blocking(&s, move |svc| svc.assign_entries(&a, req)).await?,
    ))
}

/// Feste Regeln: Wörter, die einen Eintrag immer in ein Feld oder Thema legen.
#[utoipa::path(get, path = "/rules", tag = "neu",
    responses((status = 200, body = RuleList)), security(("bearer" = [])))]
pub async fn rules(State(s): State<AppState>, WsAuth(a): WsAuth) -> ApiResult<Json<RuleList>> {
    Ok(Json(blocking(&s, move |svc| svc.list_rules(&a)).await?))
}

/// Regel anlegen (nur Nutzer); ordnet passende, noch freie Einträge sofort ein.
#[utoipa::path(post, path = "/rules", tag = "neu", request_body = NewRule,
    responses((status = 201, body = SavedRule), (status = 403, body = ErrorBody),
        (status = 422, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn create_rule(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Json(req): Json<NewRule>,
) -> ApiResult<(StatusCode, Json<SavedRule>)> {
    let r = blocking(&s, move |svc| svc.create_rule(&a, req)).await?;
    Ok((StatusCode::CREATED, Json(r)))
}

/// Regel ändern (nur Nutzer).
#[utoipa::path(patch, path = "/rules/{id}", tag = "neu", request_body = RulePatch,
    params(("id" = String, Path)),
    responses((status = 200, body = SavedRule), (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn update_rule(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Path(id): Path<Id>,
    Json(req): Json<RulePatch>,
) -> ApiResult<Json<SavedRule>> {
    Ok(Json(
        blocking(&s, move |svc| svc.update_rule(&a, id, req)).await?,
    ))
}

#[derive(serde::Deserialize)]
pub struct VersionQuery {
    version: Option<i64>,
}

/// Regel löschen (nur Nutzer). Schon zugeordnete Einträge bleiben, wo sie sind.
#[utoipa::path(delete, path = "/rules/{id}", tag = "neu",
    params(("id" = String, Path), ("version" = Option<i64>, Query)),
    responses((status = 204), (status = 404, body = ErrorBody), (status = 409, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn delete_rule(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Path(id): Path<Id>,
    Query(q): Query<VersionQuery>,
) -> ApiResult<StatusCode> {
    blocking(&s, move |svc| svc.delete_rule(&a, id, q.version)).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Thema anlegen. Agenten dürfen das. Gibt es den Namen im Feld, ist es 409 `topic_exists`.
#[utoipa::path(post, path = "/topics", tag = "neu", request_body = NewTopic,
    responses((status = 201, body = TopicView), (status = 409, body = ErrorBody),
        (status = 422, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn create_topic(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Json(req): Json<NewTopic>,
) -> ApiResult<(StatusCode, Json<TopicView>)> {
    let t = blocking(&s, move |svc| svc.create_topic(&a, req)).await?;
    Ok((StatusCode::CREATED, Json(t)))
}

/// Thema umbenennen oder in ein anderes Feld verschieben; Einträge ziehen mit.
#[utoipa::path(patch, path = "/topics/{id}", tag = "neu", request_body = TopicPatch,
    params(("id" = String, Path)),
    responses((status = 200, body = TopicView), (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn update_topic(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Path(id): Path<Id>,
    Json(req): Json<TopicPatch>,
) -> ApiResult<Json<TopicView>> {
    Ok(Json(
        blocking(&s, move |svc| svc.update_topic(&a, id, req)).await?,
    ))
}

/// Thema in ein anderes überführen; Antwort ist das Ziel.
#[utoipa::path(post, path = "/topics/{id}/merge", tag = "neu", request_body = MergeRequest,
    params(("id" = String, Path)),
    responses((status = 200, body = TopicView), (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn merge_topic(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Path(id): Path<Id>,
    Json(req): Json<MergeRequest>,
) -> ApiResult<Json<TopicView>> {
    Ok(Json(
        blocking(&s, move |svc| svc.merge_topic(&a, id, req)).await?,
    ))
}

/// Leeres Thema löschen.
#[utoipa::path(delete, path = "/topics/{id}", tag = "neu",
    params(("id" = String, Path), ("version" = Option<i64>, Query)),
    responses((status = 204), (status = 404, body = ErrorBody), (status = 409, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn delete_topic(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Path(id): Path<Id>,
    Query(q): Query<VersionQuery>,
) -> ApiResult<StatusCode> {
    blocking(&s, move |svc| svc.delete_topic(&a, id, q.version)).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Eintrag speichern (Notiz) und einordnen. Eine vergebene `id` ist 409.
#[utoipa::path(post, path = "/entries", tag = "neu", request_body = NewEntry,
    responses((status = 201, body = EntryCreated), (status = 409, body = ErrorBody),
        (status = 422, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn save_entry(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Json(req): Json<NewEntry>,
) -> ApiResult<(StatusCode, Json<EntryCreated>)> {
    let e = blocking(&s, move |svc| svc.save_entry(&a, req)).await?;
    Ok((StatusCode::CREATED, Json(e)))
}

#[derive(serde::Deserialize)]
pub struct PurgeQuery {
    permanent: Option<bool>,
    version: Option<i64>,
}

/// Gelöschten Eintrag endgültig entfernen (nur Nutzer). Ohne `permanent=true` ist es 422.
#[utoipa::path(delete, path = "/entries/{kind}/{id}", tag = "neu",
    params(("kind" = EntryKind, Path), ("id" = String, Path),
        ("permanent" = Option<bool>, Query), ("version" = Option<i64>, Query)),
    responses((status = 204), (status = 403, body = ErrorBody), (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn purge_entry(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Path((kind, id)): Path<(EntryKind, Id)>,
    Query(q): Query<PurgeQuery>,
) -> ApiResult<StatusCode> {
    if q.permanent != Some(true) {
        return Err(blossom_service::Error::Validation(
            blossom_service::domain::ValidationError::new("permanent", "must be true"),
        )
        .into());
    }
    blocking(&s, move |svc| svc.purge_entry(&a, kind, id, q.version)).await?;
    Ok(StatusCode::NO_CONTENT)
}
