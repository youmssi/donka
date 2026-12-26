//! Intake requests (DNK-93): what fieldkit-server sends once the Runtime has answered a form,
//! and the request as a member opens it.

use crate::error::{ApiError, ErrorBody};
use crate::extract::{ApiJson, ProjectAccess, RequestId};
use crate::routes::releases::EnvironmentName;
use crate::AppState;
use axum::extract::State;
use axum::http::{header, HeaderMap, StatusCode};
use axum::Json;
use chrono::{DateTime, Utc};
use donka_decision_log::intake::{Callback, IntakeMode, IntakePayload, Submission};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::ToSchema;
use uuid::Uuid;

/// Who filled the form.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum IntakeModeName {
    /// The applicant, alone.
    SelfService,
    /// A branch agent, with the client.
    Assisted,
}

impl From<IntakeModeName> for IntakeMode {
    fn from(mode: IntakeModeName) -> Self {
        match mode {
            IntakeModeName::SelfService => Self::SelfService,
            IntakeModeName::Assisted => Self::Assisted,
        }
    }
}

impl From<IntakeMode> for IntakeModeName {
    fn from(mode: IntakeMode) -> Self {
        match mode {
            IntakeMode::SelfService => Self::SelfService,
            IntakeMode::Assisted => Self::Assisted,
        }
    }
}

/// The language of the link back, as the form was filled.
#[derive(Debug, Clone, Copy, Default, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum LinkLocale {
    #[default]
    En,
    Fr,
}

/// A request, as fieldkit-server sends it once the Runtime has answered.
#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct IntakeSubmission {
    /// The release that answered (the Runtime's `details.releaseId`).
    pub release_id: Uuid,
    #[schema(max_length = 200)]
    pub decision_key: String,
    /// The decision record of the same evaluation (the Runtime's `X-Decision-Id`).
    pub decision_id: Option<Uuid>,
    /// The code Fieldkit gave the applicant; a request sent again with it is stored once.
    #[schema(max_length = 200)]
    pub reference: String,
    pub mode: IntakeModeName,
    /// The answers, as the Runtime evaluated them.
    pub answers: Value,
    /// What the Runtime answered.
    pub result: Option<Value>,
    /// The consent the applicant gave: when, and the text they read.
    pub consent: Option<Value>,
    /// The agent who filled the form with the client (assisted mode).
    pub agent: Option<Value>,
    /// The language of `link`; English when left out.
    #[serde(default)]
    pub locale: LinkLocale,
    /// The result Fieldkit showed the applicant (DNK-81), for the queue's filters.
    pub outcome: Option<crate::routes::queue::RequestOutcome>,
    /// The branch the applicant chose, when the form asks (DNK-81).
    #[schema(max_length = 200)]
    pub branch: Option<String>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct IntakeReceipt {
    pub id: Uuid,
    /// Where a member opens the request in Studio.
    pub link: String,
}

/// Stores a request sent from Fieldkit (`Authorization: Bearer <decision-log token>`): the
/// release must have been published to the token's environment with this decision. Sent again
/// with the same reference, the stored request is returned.
#[utoipa::path(
    post,
    path = "/intake/requests",
    tag = "intake",
    request_body = IntakeSubmission,
    responses(
        (status = 200, body = IntakeReceipt),
        (status = 400, description = "Missing or too long reference or decision key, answers not an object, more than 256 KiB (INVALID_REQUEST)", body = ErrorBody),
        (status = 401, description = "Missing, unknown or revoked token (INVALID_TOKEN)", body = ErrorBody),
        (status = 409, description = "Another request has this reference (REFERENCE_TAKEN)", body = ErrorBody),
        (status = 422, description = "Release not published to the token's environment with this decision (RELEASE_NOT_PUBLISHED)", body = ErrorBody),
    )
)]
pub async fn receive(
    State(state): State<AppState>,
    headers: HeaderMap,
    ApiJson(req): ApiJson<IntakeSubmission>,
) -> Result<Json<IntakeReceipt>, ApiError> {
    let token = state.decision_log.authenticate(bearer(&headers)?).await?;
    let stored = state
        .decision_log
        .receive_request(
            token,
            Submission {
                release_id: req.release_id,
                decision_key: req.decision_key,
                decision_id: req.decision_id,
                reference: req.reference,
                mode: req.mode.into(),
                payload: IntakePayload {
                    answers: req.answers,
                    result: req.result,
                    consent: req.consent,
                    agent: req.agent,
                    callback: None,
                    verification: None,
                },
                outcome: req.outcome.map(Into::into),
                branch: req.branch,
            },
        )
        .await?;
    let project = state.projects.find(stored.project_id).await?;
    let locale = match req.locale {
        LinkLocale::En => "en",
        LinkLocale::Fr => "fr",
    };
    Ok(Json(IntakeReceipt {
        id: stored.id,
        link: format!(
            "{}/{locale}/projects/request/?p={}&r={}",
            state.public_url.trim_end_matches('/'),
            project.key,
            stored.id
        ),
    }))
}

/// A phone number the applicant left for a call back, after reading the result.
#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct IntakeCallback {
    /// The code Fieldkit gave the applicant with the result.
    #[schema(max_length = 200)]
    pub reference: String,
    /// 6 to 15 digits, an optional leading `+`, and spaces, dots, dashes or brackets.
    pub phone: String,
    /// The consent the applicant gave: `{ "at": <RFC 3339>, "text": { "en": …, "fr": … } }`.
    pub consent: Value,
}

/// Keeps the number an applicant left for a call back (`Authorization: Bearer <decision-log
/// token>` of the request's environment), with the consent they gave. One number per request,
/// within 24 hours of the result; it is erased after `DONKA_INTAKE_CALLBACK_DAYS` unless a file
/// is opened on the request.
#[utoipa::path(
    post,
    path = "/intake/callbacks",
    tag = "intake",
    request_body = IntakeCallback,
    responses(
        (status = 204, description = "The number is kept with the request"),
        (status = 400, description = "Not a phone number, or no consent with its time and text (INVALID_REQUEST)", body = ErrorBody),
        (status = 401, description = "Missing, unknown or revoked token (INVALID_TOKEN)", body = ErrorBody),
        (status = 404, description = "No request with this reference in the token's environment in the last 24 hours (REQUEST_NOT_FOUND)", body = ErrorBody),
        (status = 409, description = "The request already has a number (CALLBACK_TAKEN)", body = ErrorBody),
    )
)]
pub async fn callback(
    State(state): State<AppState>,
    headers: HeaderMap,
    ApiJson(req): ApiJson<IntakeCallback>,
) -> Result<StatusCode, ApiError> {
    let token = state.decision_log.authenticate(bearer(&headers)?).await?;
    state
        .decision_log
        .receive_callback(
            token,
            Callback {
                reference: req.reference,
                phone: req.phone,
                consent: req.consent,
            },
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

fn bearer(headers: &HeaderMap) -> Result<&str, ApiError> {
    headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .map(str::trim)
        .ok_or(ApiError::InvalidLogToken)
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct IntakeRequestResponse {
    pub id: Uuid,
    pub release_id: Uuid,
    pub environment: EnvironmentName,
    pub decision_key: String,
    /// The decision record of the same evaluation, when the Runtime sent one.
    pub decision_id: Option<Uuid>,
    pub reference: String,
    pub mode: IntakeModeName,
    pub received_at: DateTime<Utc>,
    pub answers: Value,
    pub result: Option<Value>,
    pub consent: Option<Value>,
    pub agent: Option<Value>,
    /// The number the applicant left for a call back, with their consent; absent once erased.
    pub callback: Option<Value>,
    /// When the applicant left a call-back number.
    pub callback_at: Option<DateTime<Utc>>,
    /// When it is erased, unless a file is opened first.
    pub callback_erase_at: Option<DateTime<Utc>>,
    /// When it was erased.
    pub callback_erased_at: Option<DateTime<Utc>>,
    /// Its verification at the branch, and how its product is verified (DNK-82).
    pub verification: crate::routes::verification::VerificationResponse,
}

/// One request sent from Fieldkit (any member). Audited (`intake_request.viewed`): it holds
/// the applicant's answers.
#[utoipa::path(
    get,
    path = "/projects/{project_id}/requests/{request_id}",
    tag = "intake",
    params(("project_id" = Uuid, Path), ("request_id" = Uuid, Path)),
    responses(
        (status = 200, body = IntakeRequestResponse),
        (status = 404, description = "Not a member, or no such request in this project (PROJECT_NOT_FOUND, REQUEST_NOT_FOUND)", body = ErrorBody),
    )
)]
pub async fn get(
    State(state): State<AppState>,
    ProjectAccess(access): ProjectAccess,
    RequestId(id): RequestId,
) -> Result<Json<IntakeRequestResponse>, ApiError> {
    let request = state.decision_log.view_request(&access, id).await?;
    let verification = state.decision_log.verification(&access, id).await?;
    let settings = state
        .decision_log
        .verification_settings(&access, &request.summary.decision_key)
        .await?;
    let summary = request.summary;
    Ok(Json(IntakeRequestResponse {
        id: summary.id,
        release_id: summary.release_id,
        environment: summary.environment.0.into(),
        decision_key: summary.decision_key,
        decision_id: summary.decision_id,
        reference: summary.reference,
        mode: summary.mode.into(),
        received_at: summary.received_at,
        answers: request.payload.answers,
        result: request.payload.result,
        consent: request.payload.consent,
        agent: request.payload.agent,
        callback: request.payload.callback,
        callback_at: summary.callback_at,
        callback_erase_at: summary.callback_erase_at,
        callback_erased_at: summary.callback_erased_at,
        verification: crate::routes::verification::response(verification, settings),
    }))
}
