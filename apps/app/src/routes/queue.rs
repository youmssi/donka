//! The intake queue (DNK-81): requests sent from Fieldkit as branch staff follow them up.
//!
//! Lists carry no answer and no phone number; opening a request stays audited
//! (`GET /projects/{project_id}/requests/{request_id}`).

use crate::error::{ApiError, ErrorBody};
use crate::extract::{ApiJson, ProjectAccess, RequestId};
use crate::AppState;
use axum::extract::{FromRequestParts, Path, Query, State};
use axum::http::request::Parts;
use axum::http::StatusCode;
use axum::Json;
use chrono::{DateTime, Duration, Utc};
use donka_decision_log::queue::{
    AssignmentRule, Call, CallOutcome, Outcome, QueueFilter, QueueItem, Status,
};
use donka_project::Access;
use donka_shared::page::PageRequest;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

/// Where a request stands.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RequestStatus {
    PreQualified,
    Contacted,
    InVerification,
    SentOn,
    Abandoned,
    NotEligible,
}

impl From<RequestStatus> for Status {
    fn from(status: RequestStatus) -> Self {
        match status {
            RequestStatus::PreQualified => Self::PreQualified,
            RequestStatus::Contacted => Self::Contacted,
            RequestStatus::InVerification => Self::InVerification,
            RequestStatus::SentOn => Self::SentOn,
            RequestStatus::Abandoned => Self::Abandoned,
            RequestStatus::NotEligible => Self::NotEligible,
        }
    }
}

impl From<Status> for RequestStatus {
    fn from(status: Status) -> Self {
        match status {
            Status::PreQualified => Self::PreQualified,
            Status::Contacted => Self::Contacted,
            Status::InVerification => Self::InVerification,
            Status::SentOn => Self::SentOn,
            Status::Abandoned => Self::Abandoned,
            Status::NotEligible => Self::NotEligible,
        }
    }
}

/// The result Fieldkit showed the applicant.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RequestOutcome {
    Favourable,
    Review,
    Unfavourable,
}

impl From<RequestOutcome> for Outcome {
    fn from(outcome: RequestOutcome) -> Self {
        match outcome {
            RequestOutcome::Favourable => Self::Favourable,
            RequestOutcome::Review => Self::Review,
            RequestOutcome::Unfavourable => Self::Unfavourable,
        }
    }
}

impl From<Outcome> for RequestOutcome {
    fn from(outcome: Outcome) -> Self {
        match outcome {
            Outcome::Favourable => Self::Favourable,
            Outcome::Review => Self::Review,
            Outcome::Unfavourable => Self::Unfavourable,
        }
    }
}

/// How a call went.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum CallOutcomeName {
    Reached,
    NoAnswer,
    WrongNumber,
    CallBackLater,
}

impl From<CallOutcomeName> for CallOutcome {
    fn from(outcome: CallOutcomeName) -> Self {
        match outcome {
            CallOutcomeName::Reached => Self::Reached,
            CallOutcomeName::NoAnswer => Self::NoAnswer,
            CallOutcomeName::WrongNumber => Self::WrongNumber,
            CallOutcomeName::CallBackLater => Self::CallBackLater,
        }
    }
}

impl From<CallOutcome> for CallOutcomeName {
    fn from(outcome: CallOutcome) -> Self {
        match outcome {
            CallOutcome::Reached => Self::Reached,
            CallOutcome::NoAnswer => Self::NoAnswer,
            CallOutcome::WrongNumber => Self::WrongNumber,
            CallOutcome::CallBackLater => Self::CallBackLater,
        }
    }
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(rename_all = "camelCase")]
pub struct QueueQuery {
    /// Only this product (decision key).
    pub decision_key: Option<String>,
    /// Only this branch.
    pub branch: Option<String>,
    pub outcome: Option<RequestOutcome>,
    pub status: Option<RequestStatus>,
    /// Only requests given to this member.
    pub assignee_id: Option<Uuid>,
    /// Only requests received at least this many hours ago.
    pub older_than_hours: Option<u32>,
    /// Only requests waiting for a first call past the target delay.
    #[serde(default)]
    pub overdue: bool,
    /// Page size, 1 to 100 (default 50).
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct QueueItemResponse {
    pub id: Uuid,
    pub reference: String,
    pub decision_key: String,
    pub branch: Option<String>,
    pub outcome: Option<RequestOutcome>,
    pub status: RequestStatus,
    pub assignee_id: Option<Uuid>,
    pub received_at: DateTime<Utc>,
    /// The first call, reached or not.
    pub contacted_at: Option<DateTime<Utc>>,
    /// Whether the applicant left a call-back number (DNK-80); the number is on the request.
    pub callback: bool,
    pub next_appointment: Option<DateTime<Utc>>,
    pub calls: i64,
    /// Still waiting for a first call past the target delay.
    pub overdue: bool,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct QueueResponse {
    pub items: Vec<QueueItemResponse>,
    pub total: i64,
    /// How long a request may wait for its first call, in hours.
    pub target_hours: i64,
}

fn item(state: &AppState, item: QueueItem) -> QueueItemResponse {
    let overdue = state.decision_log.is_overdue(&item);
    QueueItemResponse {
        id: item.id,
        reference: item.reference,
        decision_key: item.decision_key,
        branch: item.branch,
        outcome: item.outcome.0.map(Into::into),
        status: item.status.into(),
        assignee_id: item.assignee_id,
        received_at: item.received_at,
        contacted_at: item.contacted_at,
        callback: item.callback_at.is_some(),
        next_appointment: item.next_appointment,
        calls: item.calls,
        overdue,
    }
}

/// The project's requests from Fieldkit, newest first (any member). Holds no answer and no
/// phone number.
#[utoipa::path(
    get,
    path = "/projects/{project_id}/requests",
    tag = "intake",
    params(("project_id" = Uuid, Path), QueueQuery),
    responses(
        (status = 200, body = QueueResponse),
        (status = 400, description = "A product or branch longer than 200 characters (INVALID_REQUEST)", body = ErrorBody),
        (status = 404, description = "Not a member (PROJECT_NOT_FOUND)", body = ErrorBody),
    )
)]
pub async fn list(
    State(state): State<AppState>,
    ProjectAccess(access): ProjectAccess,
    Query(query): Query<QueueQuery>,
) -> Result<Json<QueueResponse>, ApiError> {
    let filter = QueueFilter {
        decision_key: query.decision_key,
        branch: query.branch,
        outcome: query.outcome.map(Into::into),
        status: query.status.map(Into::into),
        assignee: query.assignee_id,
        older_than: query
            .older_than_hours
            .map(|hours| Duration::hours(hours.into())),
        overdue: query.overdue,
    };
    let page = state
        .decision_log
        .queue(
            &access,
            &filter,
            PageRequest::new(query.limit, query.offset),
        )
        .await?;
    Ok(Json(QueueResponse {
        items: page.items.into_iter().map(|i| item(&state, i)).collect(),
        total: page.total,
        target_hours: state.decision_log.contact_target().num_hours(),
    }))
}

async fn require_member(state: &AppState, access: &Access, user: Uuid) -> Result<(), ApiError> {
    let members = state.projects.members(access).await?;
    if members.iter().any(|member| member.user_id == user) {
        Ok(())
    } else {
        Err(ApiError::InvalidField {
            field: "assigneeId",
            message: "a request is given to a member of this project".to_owned(),
        })
    }
}

/// How one request is followed up: status, owner, calls (any member). Holds no answer.
#[utoipa::path(
    get,
    path = "/projects/{project_id}/requests/{request_id}/follow-up",
    tag = "intake",
    params(("project_id" = Uuid, Path), ("request_id" = Uuid, Path)),
    responses(
        (status = 200, body = QueueItemResponse),
        (status = 404, description = "No such request (REQUEST_NOT_FOUND)", body = ErrorBody),
    )
)]
pub async fn follow_up(
    State(state): State<AppState>,
    ProjectAccess(access): ProjectAccess,
    RequestId(id): RequestId,
) -> Result<Json<QueueItemResponse>, ApiError> {
    let found = state.decision_log.queue_item(&access, id).await?;
    Ok(Json(item(&state, found)))
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AssignRequest {
    /// The member to give the request to; `null` gives it to nobody.
    pub assignee_id: Option<Uuid>,
}

/// Gives a request to a member of the project, or to nobody (editors and owners). Audited
/// (`intake_request.assigned`).
#[utoipa::path(
    put,
    path = "/projects/{project_id}/requests/{request_id}/assignee",
    tag = "intake",
    params(("project_id" = Uuid, Path), ("request_id" = Uuid, Path)),
    request_body = AssignRequest,
    responses(
        (status = 200, body = QueueItemResponse),
        (status = 400, description = "Not a member of the project (INVALID_REQUEST)", body = ErrorBody),
        (status = 403, description = "Viewers follow requests up only by reading (FORBIDDEN)", body = ErrorBody),
        (status = 404, description = "No such request (REQUEST_NOT_FOUND)", body = ErrorBody),
    )
)]
pub async fn assign(
    State(state): State<AppState>,
    ProjectAccess(access): ProjectAccess,
    RequestId(id): RequestId,
    ApiJson(req): ApiJson<AssignRequest>,
) -> Result<Json<QueueItemResponse>, ApiError> {
    if let Some(user) = req.assignee_id {
        require_member(&state, &access, user).await?;
    }
    let updated = state
        .decision_log
        .assign(&access, id, req.assignee_id)
        .await?;
    Ok(Json(item(&state, updated)))
}

#[derive(Deserialize, ToSchema)]
pub struct StatusRequest {
    pub status: RequestStatus,
}

/// Moves a request on (editors and owners). In verification or sent on opens a file, which
/// keeps the call-back number. Audited (`intake_request.status_changed`).
#[utoipa::path(
    put,
    path = "/projects/{project_id}/requests/{request_id}/status",
    tag = "intake",
    params(("project_id" = Uuid, Path), ("request_id" = Uuid, Path)),
    request_body = StatusRequest,
    responses(
        (status = 200, body = QueueItemResponse),
        (status = 403, description = "Viewers cannot (FORBIDDEN)", body = ErrorBody),
        (status = 404, description = "No such request (REQUEST_NOT_FOUND)", body = ErrorBody),
    )
)]
pub async fn status(
    State(state): State<AppState>,
    ProjectAccess(access): ProjectAccess,
    RequestId(id): RequestId,
    ApiJson(req): ApiJson<StatusRequest>,
) -> Result<Json<QueueItemResponse>, ApiError> {
    let updated = state
        .decision_log
        .set_status(&access, id, req.status.into())
        .await?;
    Ok(Json(item(&state, updated)))
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CallRequest {
    pub outcome: CallOutcomeName,
    /// When the applicant is to be called or seen next.
    pub next_appointment: Option<DateTime<Utc>>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CallResponse {
    pub id: Uuid,
    pub called_at: DateTime<Utc>,
    pub called_by: Uuid,
    pub outcome: CallOutcomeName,
    pub next_appointment: Option<DateTime<Utc>>,
}

impl From<Call> for CallResponse {
    fn from(call: Call) -> Self {
        Self {
            id: call.id,
            called_at: call.called_at,
            called_by: call.called_by,
            outcome: call.outcome.into(),
            next_appointment: call.next_appointment,
        }
    }
}

/// Logs a call to the applicant (editors and owners); the first moves a pre-qualified request
/// to contacted. Audited (`intake_call.logged`).
#[utoipa::path(
    post,
    path = "/projects/{project_id}/requests/{request_id}/calls",
    tag = "intake",
    params(("project_id" = Uuid, Path), ("request_id" = Uuid, Path)),
    request_body = CallRequest,
    responses(
        (status = 201, body = CallResponse),
        (status = 400, description = "Next appointment in the past (INVALID_REQUEST)", body = ErrorBody),
        (status = 403, description = "Viewers cannot (FORBIDDEN)", body = ErrorBody),
        (status = 404, description = "No such request (REQUEST_NOT_FOUND)", body = ErrorBody),
    )
)]
pub async fn log_call(
    State(state): State<AppState>,
    ProjectAccess(access): ProjectAccess,
    RequestId(id): RequestId,
    ApiJson(req): ApiJson<CallRequest>,
) -> Result<(StatusCode, Json<CallResponse>), ApiError> {
    let call = state
        .decision_log
        .log_call(&access, id, req.outcome.into(), req.next_appointment)
        .await?;
    Ok((StatusCode::CREATED, Json(call.into())))
}

/// A request's calls, oldest first (any member).
#[utoipa::path(
    get,
    path = "/projects/{project_id}/requests/{request_id}/calls",
    tag = "intake",
    params(("project_id" = Uuid, Path), ("request_id" = Uuid, Path)),
    responses(
        (status = 200, body = Vec<CallResponse>),
        (status = 404, description = "No such request (REQUEST_NOT_FOUND)", body = ErrorBody),
    )
)]
pub async fn calls(
    State(state): State<AppState>,
    ProjectAccess(access): ProjectAccess,
    RequestId(id): RequestId,
) -> Result<Json<Vec<CallResponse>>, ApiError> {
    let calls = state.decision_log.calls(&access, id).await?;
    Ok(Json(calls.into_iter().map(Into::into).collect()))
}

/// The assignment rule in the `{assignment_rule_id}` path segment.
pub struct AssignmentRuleId(pub Uuid);

impl FromRequestParts<AppState> for AssignmentRuleId {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let Path(params) = Path::<HashMap<String, String>>::from_request_parts(parts, state)
            .await
            .map_err(|_| ApiError::AssignmentRuleNotFound)?;
        params
            .get("assignment_rule_id")
            .and_then(|id| Uuid::parse_str(id).ok())
            .map(Self)
            .ok_or(ApiError::AssignmentRuleNotFound)
    }
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AssignmentRuleResponse {
    pub id: Uuid,
    /// The product it covers; any when absent.
    pub decision_key: Option<String>,
    /// The branch it covers; any when absent.
    pub branch: Option<String>,
    pub assignee_id: Uuid,
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
}

impl From<AssignmentRule> for AssignmentRuleResponse {
    fn from(rule: AssignmentRule) -> Self {
        Self {
            id: rule.id,
            decision_key: rule.decision_key,
            branch: rule.branch,
            assignee_id: rule.assignee_id,
            created_by: rule.created_by,
            created_at: rule.created_at,
        }
    }
}

/// Who new requests go to, by product and branch (any member reads them).
#[utoipa::path(
    get,
    path = "/projects/{project_id}/assignment-rules",
    tag = "intake",
    params(("project_id" = Uuid, Path)),
    responses((status = 200, body = Vec<AssignmentRuleResponse>))
)]
pub async fn rules(
    State(state): State<AppState>,
    ProjectAccess(access): ProjectAccess,
) -> Result<Json<Vec<AssignmentRuleResponse>>, ApiError> {
    let rules = state.decision_log.assignment_rules(&access).await?;
    Ok(Json(rules.into_iter().map(Into::into).collect()))
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AssignmentRuleRequest {
    #[schema(max_length = 200)]
    pub decision_key: Option<String>,
    #[schema(max_length = 200)]
    pub branch: Option<String>,
    pub assignee_id: Uuid,
}

/// Adds a rule (owners): new requests for this product and branch go to a member. The most
/// specific rule wins. Audited (`intake_rule.created`).
#[utoipa::path(
    post,
    path = "/projects/{project_id}/assignment-rules",
    tag = "intake",
    params(("project_id" = Uuid, Path)),
    request_body = AssignmentRuleRequest,
    responses(
        (status = 201, body = AssignmentRuleResponse),
        (status = 400, description = "Not a member, or a name longer than 200 characters (INVALID_REQUEST)", body = ErrorBody),
        (status = 403, description = "Owners only (FORBIDDEN)", body = ErrorBody),
        (status = 409, description = "A rule already covers this product and branch (RULE_TAKEN)", body = ErrorBody),
    )
)]
pub async fn add_rule(
    State(state): State<AppState>,
    ProjectAccess(access): ProjectAccess,
    ApiJson(req): ApiJson<AssignmentRuleRequest>,
) -> Result<(StatusCode, Json<AssignmentRuleResponse>), ApiError> {
    require_member(&state, &access, req.assignee_id).await?;
    let rule = state
        .decision_log
        .add_assignment_rule(
            &access,
            req.decision_key.as_deref(),
            req.branch.as_deref(),
            req.assignee_id,
        )
        .await?;
    Ok((StatusCode::CREATED, Json(rule.into())))
}

/// Removes a rule (owners); requests already given keep their owner. Audited.
#[utoipa::path(
    delete,
    path = "/projects/{project_id}/assignment-rules/{assignment_rule_id}",
    tag = "intake",
    params(("project_id" = Uuid, Path), ("assignment_rule_id" = Uuid, Path)),
    responses(
        (status = 204),
        (status = 403, description = "Owners only (FORBIDDEN)", body = ErrorBody),
        (status = 404, description = "No such rule (ASSIGNMENT_RULE_NOT_FOUND)", body = ErrorBody),
    )
)]
pub async fn remove_rule(
    State(state): State<AppState>,
    ProjectAccess(access): ProjectAccess,
    AssignmentRuleId(id): AssignmentRuleId,
) -> Result<StatusCode, ApiError> {
    state
        .decision_log
        .remove_assignment_rule(&access, id)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
