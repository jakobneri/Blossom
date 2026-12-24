use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use blossom_service::{
    InviteInfo, InvitePreview, NewInvite, ShareKind, ShareMode, ShareProposal, Shared,
    domain::{Id, WorkspaceRole},
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::{
    AppState,
    auth::Auth,
    blocking,
    error::{ApiResult, ErrorBody},
    session::with_session_cookie,
};

#[derive(Debug, Serialize, ToSchema)]
pub struct WorkspaceDto {
    pub id: String,
    /// `personal` oder `team`.
    pub kind: String,
    pub name: String,
    pub slug: String,
    /// Eigene Rolle im Workspace.
    pub role: WorkspaceRole,
    /// Team-Richtlinie für Agenten: `on` oder `off` (nur lesen).
    pub agent_write: String,
}

impl From<blossom_service::WorkspaceInfo> for WorkspaceDto {
    fn from(w: blossom_service::WorkspaceInfo) -> Self {
        Self {
            id: w.id.to_string(),
            kind: w.kind,
            name: w.name,
            slug: w.slug,
            role: w.role,
            agent_write: w.agent_write,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MemberDto {
    pub user_id: String,
    pub email: String,
    pub name: Option<String>,
    pub role: WorkspaceRole,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct NewTeam {
    pub name: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct SetMember {
    /// E-Mail eines bestehenden Kontos dieser Instanz.
    pub email: String,
    pub role: WorkspaceRole,
}

#[utoipa::path(get, path = "/workspaces", tag = "workspaces",
    responses((status = 200, body = Vec<WorkspaceDto>)), security(("bearer" = [])))]
pub async fn list(State(s): State<AppState>, Auth(a): Auth) -> ApiResult<Json<Vec<WorkspaceDto>>> {
    let list = blocking(&s, move |svc| svc.list_workspaces(&a)).await?;
    Ok(Json(list.into_iter().map(Into::into).collect()))
}

/// Legt ein Team an (nur Instanz-Admins). Der Ersteller wird Owner.
#[utoipa::path(post, path = "/workspaces", tag = "workspaces", request_body = NewTeam,
    responses((status = 201, body = WorkspaceDto), (status = 403, body = ErrorBody)), security(("bearer" = [])))]
pub async fn create(
    State(s): State<AppState>,
    Auth(a): Auth,
    Json(body): Json<NewTeam>,
) -> ApiResult<(StatusCode, Json<WorkspaceDto>)> {
    let ws = blocking(&s, move |svc| svc.create_team(&a, &body.name)).await?;
    Ok((StatusCode::CREATED, Json(ws.into())))
}

#[utoipa::path(get, path = "/workspaces/{id}/members", tag = "workspaces",
    responses((status = 200, body = Vec<MemberDto>), (status = 404, body = ErrorBody)), security(("bearer" = [])))]
pub async fn members(
    State(s): State<AppState>,
    Auth(a): Auth,
    Path(id): Path<Id>,
) -> ApiResult<Json<Vec<MemberDto>>> {
    let list = blocking(&s, move |svc| svc.list_members(&a, id)).await?;
    Ok(Json(
        list.into_iter()
            .map(|m| MemberDto {
                user_id: m.user_id.to_string(),
                email: m.email,
                name: m.name,
                role: m.role,
            })
            .collect(),
    ))
}

/// Fügt ein Mitglied hinzu oder ändert seine Rolle (Admin/Owner des Teams).
#[utoipa::path(put, path = "/workspaces/{id}/members", tag = "workspaces", request_body = SetMember,
    responses((status = 204), (status = 403, body = ErrorBody), (status = 404, body = ErrorBody), (status = 409, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn set_member(
    State(s): State<AppState>,
    Auth(a): Auth,
    Path(id): Path<Id>,
    Json(body): Json<SetMember>,
) -> ApiResult<StatusCode> {
    blocking(&s, move |svc| {
        svc.set_member(&a, id, &body.email, body.role)
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(delete, path = "/workspaces/{id}/members/{user_id}", tag = "workspaces",
    responses((status = 204), (status = 403, body = ErrorBody), (status = 404, body = ErrorBody), (status = 409, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn remove_member(
    State(s): State<AppState>,
    Auth(a): Auth,
    Path((id, user_id)): Path<(Id, Id)>,
) -> ApiResult<StatusCode> {
    blocking(&s, move |svc| svc.remove_member(&a, id, user_id)).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct NewInviteRequest {
    /// `guest`, `member` oder `admin` (Admin-Einladungen nur Owner).
    pub role: WorkspaceRole,
    /// Optional: Einladung gilt nur für diese E-Mail.
    pub email: Option<String>,
    /// Gültigkeit in Tagen (1 bis 30, Standard 7).
    pub days: Option<u32>,
    /// Das neue Konto ist ein verknüpftes: Es hält sein Privates auf der eigenen Instanz und
    /// bekommt hier keinen persönlichen Bereich, nur Mitgliedschaft.
    #[serde(default)]
    pub linked: bool,
}

/// Erzeugt einen Einladungslink. Der Token steht nur in dieser Antwort.
#[utoipa::path(post, path = "/workspaces/{id}/invites", tag = "workspaces", request_body = NewInviteRequest,
    responses((status = 201, body = NewInvite), (status = 403, body = ErrorBody), (status = 404, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn create_invite(
    State(s): State<AppState>,
    Auth(a): Auth,
    Path(id): Path<Id>,
    Json(body): Json<NewInviteRequest>,
) -> ApiResult<(StatusCode, Json<NewInvite>)> {
    let inv = blocking(&s, move |svc| {
        svc.create_invite(
            &a,
            id,
            body.role,
            body.email.as_deref(),
            body.days,
            body.linked,
        )
    })
    .await?;
    Ok((StatusCode::CREATED, Json(inv)))
}

#[utoipa::path(get, path = "/workspaces/{id}/invites", tag = "workspaces",
    responses((status = 200, body = Vec<InviteInfo>), (status = 403, body = ErrorBody)), security(("bearer" = [])))]
pub async fn list_invites(
    State(s): State<AppState>,
    Auth(a): Auth,
    Path(id): Path<Id>,
) -> ApiResult<Json<Vec<InviteInfo>>> {
    Ok(Json(
        blocking(&s, move |svc| svc.list_invites(&a, id)).await?,
    ))
}

#[utoipa::path(delete, path = "/workspaces/{id}/invites/{invite_id}", tag = "workspaces",
    responses((status = 204), (status = 403, body = ErrorBody), (status = 404, body = ErrorBody)), security(("bearer" = [])))]
pub async fn revoke_invite(
    State(s): State<AppState>,
    Auth(a): Auth,
    Path((id, invite_id)): Path<(Id, Id)>,
) -> ApiResult<StatusCode> {
    blocking(&s, move |svc| svc.revoke_invite(&a, id, invite_id)).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Öffentlich: zeigt Team, Rolle und eine feste E-Mail. Ungültig, benutzt und abgelaufen sind alle 404.
#[utoipa::path(get, path = "/invites/{token}", tag = "workspaces",
    responses((status = 200, body = InvitePreview), (status = 404, body = ErrorBody)))]
pub async fn invite_preview(
    State(s): State<AppState>,
    Path(token): Path<String>,
) -> ApiResult<Json<InvitePreview>> {
    Ok(Json(
        blocking(&s, move |svc| svc.invite_preview(&token)).await?,
    ))
}

/// Beitritt mit dem eingeloggten Konto.
#[utoipa::path(post, path = "/invites/{token}/accept", tag = "workspaces",
    responses((status = 200, body = WorkspaceDto), (status = 404, body = ErrorBody)), security(("bearer" = [])))]
pub async fn accept_invite(
    State(s): State<AppState>,
    Auth(a): Auth,
    Path(token): Path<String>,
) -> ApiResult<Json<WorkspaceDto>> {
    let ws = blocking(&s, move |svc| svc.accept_invite(&a, &token)).await?;
    Ok(Json(ws.into()))
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SignupRequest {
    pub email: String,
    pub password: String,
    pub name: Option<String>,
}

/// Beitritt ohne Konto: legt ein lokales Konto an und meldet es an (setzt das Session-Cookie).
#[utoipa::path(post, path = "/invites/{token}/signup", tag = "workspaces", request_body = SignupRequest,
    responses((status = 200, body = blossom_service::SessionInfo), (status = 404, body = ErrorBody), (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn invite_signup(
    State(s): State<AppState>,
    Path(token): Path<String>,
    Json(req): Json<SignupRequest>,
) -> ApiResult<Response> {
    let (session, info, _ws) = blocking(&s, move |svc| {
        svc.accept_invite_new_account(&token, &req.email, &req.password, req.name.as_deref())
    })
    .await?;
    Ok(with_session_cookie(info, &session).into_response())
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PolicyPatch {
    /// `on` (Agenten dürfen schreiben) oder `off` (nur lesen).
    pub agent_write: String,
}

/// Team-Richtlinie setzen (Admin oder Owner, nur Nutzer).
#[utoipa::path(patch, path = "/workspaces/{id}", tag = "workspaces", request_body = PolicyPatch,
    responses((status = 204), (status = 403, body = ErrorBody), (status = 404, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn patch(
    State(s): State<AppState>,
    Auth(a): Auth,
    Path(id): Path<Id>,
    Json(body): Json<PolicyPatch>,
) -> ApiResult<StatusCode> {
    blocking(&s, move |svc| {
        svc.set_agent_write(&a, id, &body.agent_write)
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ClientWorkspaces {
    /// Team-Workspaces (IDs), in denen die Verbindung arbeiten darf. Der persönliche immer.
    pub workspaces: Vec<Id>,
}

/// Freigegebene Teams einer Agent-Verbindung (nur Nutzer).
#[utoipa::path(get, path = "/clients/{id}/workspaces", tag = "workspaces",
    responses((status = 200, body = ClientWorkspaces), (status = 404, body = ErrorBody)), security(("bearer" = [])))]
pub async fn client_workspaces(
    State(s): State<AppState>,
    Auth(a): Auth,
    Path(id): Path<Id>,
) -> ApiResult<Json<ClientWorkspaces>> {
    let workspaces = blocking(&s, move |svc| svc.client_workspaces(&a, id)).await?;
    Ok(Json(ClientWorkspaces { workspaces }))
}

/// Ersetzt die freigegebenen Teams einer Agent-Verbindung (nur Nutzer, nur eigene Teams).
#[utoipa::path(put, path = "/clients/{id}/workspaces", tag = "workspaces", request_body = ClientWorkspaces,
    responses((status = 200, body = ClientWorkspaces), (status = 404, body = ErrorBody)), security(("bearer" = [])))]
pub async fn set_client_workspaces(
    State(s): State<AppState>,
    Auth(a): Auth,
    Path(id): Path<Id>,
    Json(body): Json<ClientWorkspaces>,
) -> ApiResult<Json<ClientWorkspaces>> {
    let workspaces = blocking(&s, move |svc| {
        svc.set_client_workspaces(&a, id, &body.workspaces)
    })
    .await?;
    Ok(Json(ClientWorkspaces { workspaces }))
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ShareRequest {
    /// Ziel-Workspace (ID oder Slug).
    pub to: String,
    pub kind: ShareKind,
    #[schema(value_type = String)]
    pub id: Id,
    /// `copy` (Standard) oder `move`.
    pub mode: Option<ShareMode>,
}

/// Teilt einen Eintrag bewusst in einen anderen Workspace (Kopie mit Herkunft oder Verschieben).
/// Nur Nutzer, nie ein Agent. `{from}` ist der Quell-Workspace (ID oder Slug).
#[utoipa::path(post, path = "/workspaces/{from}/share", tag = "workspaces", request_body = ShareRequest,
    responses((status = 201, body = Shared), (status = 403, body = ErrorBody), (status = 404, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn share(
    State(s): State<AppState>,
    Auth(a): Auth,
    Path(from): Path<String>,
    Json(body): Json<ShareRequest>,
) -> ApiResult<(StatusCode, Json<Shared>)> {
    let shared = blocking(&s, move |svc| {
        svc.share_entry(
            &a,
            &from,
            &body.to,
            body.kind,
            body.id,
            body.mode.unwrap_or(ShareMode::Copy),
        )
    })
    .await?;
    Ok((StatusCode::CREATED, Json(shared)))
}

/// Offene Vorschläge von Agenten, Einträge zwischen Workspaces zu übertragen (nur Nutzer).
#[utoipa::path(get, path = "/share-proposals", tag = "workspaces",
    responses((status = 200, body = Vec<ShareProposal>), (status = 403, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn share_proposals(
    State(s): State<AppState>,
    Auth(a): Auth,
) -> ApiResult<Json<Vec<ShareProposal>>> {
    Ok(Json(
        blocking(&s, move |svc| svc.list_share_proposals(&a)).await?,
    ))
}

/// Übernimmt einen Vorschlag: überträgt den Eintrag als Nutzer, mit Herkunft.
#[utoipa::path(post, path = "/share-proposals/{id}/accept", tag = "workspaces",
    responses((status = 204), (status = 404, body = ErrorBody), (status = 409, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn accept_share_proposal(
    State(s): State<AppState>,
    Auth(a): Auth,
    Path(id): Path<Id>,
) -> ApiResult<StatusCode> {
    blocking(&s, move |svc| svc.decide_share_proposal(&a, id, true)).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Lehnt einen Vorschlag ab.
#[utoipa::path(post, path = "/share-proposals/{id}/reject", tag = "workspaces",
    responses((status = 204), (status = 404, body = ErrorBody), (status = 409, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn reject_share_proposal(
    State(s): State<AppState>,
    Auth(a): Auth,
    Path(id): Path<Id>,
) -> ApiResult<StatusCode> {
    blocking(&s, move |svc| svc.decide_share_proposal(&a, id, false)).await?;
    Ok(StatusCode::NO_CONTENT)
}
