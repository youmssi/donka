//! Verification at the branch (DNK-82): how each product's requests are verified, and a
//! request's verification as an officer works through it.
//!
//! The environment's Runtime evaluates the lookup, the screening and the verified values with
//! a token Studio issues when an owner saves the settings: Studio itself calls no outside service.
//! What was verified is sealed with the request and comes back with it
//! (`GET /projects/{project_id}/requests/{request_id}`, audited).

use crate::error::{ApiError, ErrorBody};
use crate::extract::{ApiJson, ProjectAccess, RequestId};
use crate::routes::decision_log::ExplainLanguage;
use crate::routes::queue::RequestOutcome;
use crate::AppState;
use axum::extract::{Query, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use axum::Json;
use chrono::{DateTime, NaiveDate, Utc};
use donka_decision_log::verification::{
    ChecklistItem, DocumentCheck, Gap, Verification, VerificationSettings, VerificationState,
};
use donka_identity::Locale;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

/// One document a product asks for.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ChecklistItemBody {
    /// A short name, e.g. `payslip`; 1 to 120 characters, once per product.
    #[schema(max_length = 120)]
    pub key: String,
    /// What the officer reads; 1 to 120 characters.
    #[schema(max_length = 120)]
    pub label: String,
    /// Without it, the request goes to review.
    #[serde(default)]
    pub required: bool,
    /// The officer records its expiry date; an expired one counts as missing.
    #[serde(default)]
    pub expires: bool,
}

impl From<ChecklistItem> for ChecklistItemBody {
    fn from(item: ChecklistItem) -> Self {
        Self {
            key: item.key,
            label: item.label,
            required: item.required,
            expires: item.expires,
        }
    }
}

impl From<ChecklistItemBody> for ChecklistItem {
    fn from(item: ChecklistItemBody) -> Self {
        Self {
            key: item.key,
            label: item.label,
            required: item.required,
            expires: item.expires,
        }
    }
}

/// How a product's requests are verified.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct VerificationSettingsResponse {
    pub decision_key: String,
    pub checklist: Vec<ChecklistItemBody>,
    /// A declared number further than this from the verified one, in percent, sends the
    /// request to review.
    pub gap_percent: i32,
    /// An override waits for a second person.
    pub second_person: bool,
    /// The decision that finds a customer in the core banking system by customer number.
    pub lookup_decision: Option<String>,
    /// The decision that screens the applicant before the evaluation; it answers `hit: true`
    /// on a match.
    pub screening_decision: Option<String>,
    /// When an owner last saved them; absent for the defaults.
    pub updated_at: Option<DateTime<Utc>>,
}

impl From<VerificationSettings> for VerificationSettingsResponse {
    fn from(settings: VerificationSettings) -> Self {
        Self {
            decision_key: settings.decision_key,
            checklist: settings.checklist.into_iter().map(Into::into).collect(),
            gap_percent: settings.gap_percent,
            second_person: settings.second_person,
            lookup_decision: settings.lookup_decision,
            screening_decision: settings.screening_decision,
            updated_at: settings.updated_at,
        }
    }
}

/// The products whose verification an owner set (any member).
#[utoipa::path(
    get,
    path = "/projects/{project_id}/verification-settings",
    tag = "verification",
    params(("project_id" = Uuid, Path)),
    responses((status = 200, body = Vec<VerificationSettingsResponse>))
)]
pub async fn settings(
    State(state): State<AppState>,
    ProjectAccess(access): ProjectAccess,
) -> Result<Json<Vec<VerificationSettingsResponse>>, ApiError> {
    let list = state
        .decision_log
        .verification_settings_list(&access)
        .await?;
    Ok(Json(list.into_iter().map(Into::into).collect()))
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct VerificationSettingsRequest {
    /// The product: the decision key the requests are for.
    #[schema(max_length = 200)]
    pub decision_key: String,
    #[serde(default)]
    pub checklist: Vec<ChecklistItemBody>,
    /// 0 to 1000; 10 by default.
    #[serde(default = "default_gap")]
    pub gap_percent: i32,
    #[serde(default)]
    pub second_person: bool,
    #[schema(max_length = 200)]
    pub lookup_decision: Option<String>,
    #[schema(max_length = 200)]
    pub screening_decision: Option<String>,
}

fn default_gap() -> i32 {
    donka_decision_log::verification::DEFAULT_GAP_PERCENT
}

/// Saves how a product's requests are verified (owners). The first save for a project issues
/// the Runtime token Studio calls each configured environment's Runtime with
/// (`Studio verification`, listed with the project's tokens), and re-publishes the environment so
/// its Runtime accepts it. Audited (`verification_settings.changed`).
#[utoipa::path(
    put,
    path = "/projects/{project_id}/verification-settings",
    tag = "verification",
    params(("project_id" = Uuid, Path)),
    request_body = VerificationSettingsRequest,
    responses(
        (status = 200, body = VerificationSettingsResponse),
        (status = 400, description = "Too many documents, a key twice, a gap out of range (INVALID_REQUEST)", body = ErrorBody),
        (status = 403, description = "Owners only (FORBIDDEN)", body = ErrorBody),
    )
)]
pub async fn save_settings(
    State(state): State<AppState>,
    ProjectAccess(access): ProjectAccess,
    ApiJson(req): ApiJson<VerificationSettingsRequest>,
) -> Result<Json<VerificationSettingsResponse>, ApiError> {
    let saved = state
        .decision_log
        .save_verification_settings(
            &access,
            VerificationSettings {
                decision_key: req.decision_key,
                checklist: req.checklist.into_iter().map(Into::into).collect(),
                gap_percent: req.gap_percent,
                second_person: req.second_person,
                lookup_decision: req.lookup_decision,
                screening_decision: req.screening_decision,
                updated_at: None,
            },
        )
        .await?;
    Ok(Json(saved.into()))
}

/// Where a request's verification stands.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum VerificationStateName {
    /// A gap above the allowed one, or a document missing or expired.
    Review,
    Passed,
    /// The screening found a match; the applicant is not told.
    Compliance,
    /// An override waits for a second person.
    PendingConfirmation,
    Overridden,
}

impl From<VerificationState> for VerificationStateName {
    fn from(state: VerificationState) -> Self {
        match state {
            VerificationState::Review => Self::Review,
            VerificationState::Passed => Self::Passed,
            VerificationState::Compliance => Self::Compliance,
            VerificationState::PendingConfirmation => Self::PendingConfirmation,
            VerificationState::Overridden => Self::Overridden,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DocumentCheckBody {
    /// A key of the product's checklist.
    pub key: String,
    pub received: bool,
    pub expires_on: Option<NaiveDate>,
}

impl From<DocumentCheck> for DocumentCheckBody {
    fn from(doc: DocumentCheck) -> Self {
        Self {
            key: doc.key,
            received: doc.received,
            expires_on: doc.expires_on,
        }
    }
}

#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct GapResponse {
    /// The field, as a dotted path.
    pub path: String,
    pub declared: Value,
    pub verified: Value,
    /// How far apart two numbers are, in percent of the declared one.
    pub percent: Option<f64>,
    /// Further apart than the product allows.
    pub exceeds: bool,
}

impl From<Gap> for GapResponse {
    fn from(gap: Gap) -> Self {
        Self {
            path: gap.path,
            declared: gap.declared,
            verified: gap.verified,
            percent: gap.percent,
            exceeds: gap.exceeds,
        }
    }
}

/// A request's verification: where it stands and what was verified.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct VerificationResponse {
    /// Absent until the release evaluated verified values.
    pub state: Option<VerificationStateName>,
    pub verified_at: Option<DateTime<Utc>>,
    pub verified_by: Option<Uuid>,
    pub customer_number: Option<String>,
    /// What the core banking system answered for the customer.
    pub lookup: Option<Value>,
    pub verified: Option<Value>,
    pub documents: Vec<DocumentCheckBody>,
    /// The documents asked for that are missing or expired.
    pub missing_documents: Vec<String>,
    /// What the screening decision answered.
    pub screening: Option<Value>,
    /// What the release answered on the verified values.
    pub result: Option<Value>,
    /// The release the Runtime evaluated them with.
    pub release_id: Option<String>,
    pub gaps: Vec<GapResponse>,
    pub override_outcome: Option<RequestOutcome>,
    pub override_reason: Option<String>,
    pub override_by: Option<Uuid>,
    pub override_at: Option<DateTime<Utc>>,
    pub override_confirmed_by: Option<Uuid>,
    pub override_confirmed_at: Option<DateTime<Utc>>,
    /// How the product is verified.
    pub settings: VerificationSettingsResponse,
}

pub fn response(
    verification: Verification,
    settings: VerificationSettings,
) -> VerificationResponse {
    let record = verification.record;
    VerificationResponse {
        state: verification.state.map(Into::into),
        verified_at: verification.verified_at,
        verified_by: verification.verified_by,
        customer_number: record.customer_number,
        lookup: record.lookup,
        verified: record.verified,
        documents: record.documents.into_iter().map(Into::into).collect(),
        missing_documents: verification.missing_documents,
        screening: record.screening,
        result: record.result,
        release_id: record.release_id,
        gaps: record.gaps.into_iter().map(Into::into).collect(),
        override_outcome: verification.override_outcome.map(Into::into),
        override_reason: record.override_reason,
        override_by: verification.override_by,
        override_at: verification.override_at,
        override_confirmed_by: verification.override_confirmed_by,
        override_confirmed_at: verification.override_confirmed_at,
        settings: settings.into(),
    }
}

async fn respond(
    state: &AppState,
    access: &donka_project::Access,
    verification: Verification,
    id: Uuid,
) -> Result<Json<VerificationResponse>, ApiError> {
    let key = state
        .decision_log
        .queue_item(access, id)
        .await?
        .decision_key;
    let settings = state
        .decision_log
        .verification_settings(access, &key)
        .await?;
    Ok(Json(response(verification, settings)))
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct LookupRequest {
    #[schema(max_length = 64)]
    pub customer_number: String,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct LookupResponse {
    pub found: bool,
    /// The fields the core banking system answered, shaped like the request's answers.
    pub fields: Value,
}

/// Finds the applicant in the core banking system by customer number, through the product's
/// lookup decision on the request's environment's Runtime (editors and owners). Audited
/// without the number (`intake_customer.looked_up`).
#[utoipa::path(
    post,
    path = "/projects/{project_id}/requests/{request_id}/verification/lookup",
    tag = "verification",
    params(("project_id" = Uuid, Path), ("request_id" = Uuid, Path)),
    request_body = LookupRequest,
    responses(
        (status = 200, body = LookupResponse),
        (status = 400, description = "No customer number, or longer than 64 characters (INVALID_REQUEST)", body = ErrorBody),
        (status = 403, description = "Viewers cannot (FORBIDDEN)", body = ErrorBody),
        (status = 404, description = "No such request (REQUEST_NOT_FOUND)", body = ErrorBody),
        (status = 409, description = "No lookup decision, no Runtime address, no token yet, or the decision not served (LOOKUP_NOT_CONFIGURED, RUNTIME_NOT_CONFIGURED, VERIFICATION_TOKEN_MISSING, VERIFICATION_TOKEN_REFUSED, DECISION_NOT_SERVED)", body = ErrorBody),
        (status = 502, description = "The Runtime could not be reached (RUNTIME_UNAVAILABLE)", body = ErrorBody),
    )
)]
pub async fn lookup(
    State(state): State<AppState>,
    ProjectAccess(access): ProjectAccess,
    RequestId(id): RequestId,
    ApiJson(req): ApiJson<LookupRequest>,
) -> Result<Json<LookupResponse>, ApiError> {
    let lookup = state
        .decision_log
        .look_up_customer(&access, id, &req.customer_number)
        .await?;
    Ok(Json(LookupResponse {
        found: lookup.found,
        fields: lookup.fields,
    }))
}

/// Records the documents the request has, with their expiry dates (editors and owners).
/// Audited (`intake_documents.recorded`).
#[utoipa::path(
    put,
    path = "/projects/{project_id}/requests/{request_id}/verification/documents",
    tag = "verification",
    params(("project_id" = Uuid, Path), ("request_id" = Uuid, Path)),
    request_body = Vec<DocumentCheckBody>,
    responses(
        (status = 200, body = VerificationResponse),
        (status = 400, description = "A document not in the checklist, or twice (INVALID_REQUEST)", body = ErrorBody),
        (status = 403, description = "Viewers cannot (FORBIDDEN)", body = ErrorBody),
        (status = 404, description = "No such request (REQUEST_NOT_FOUND)", body = ErrorBody),
    )
)]
pub async fn documents(
    State(state): State<AppState>,
    ProjectAccess(access): ProjectAccess,
    RequestId(id): RequestId,
    ApiJson(req): ApiJson<Vec<DocumentCheckBody>>,
) -> Result<Json<VerificationResponse>, ApiError> {
    let documents = req
        .into_iter()
        .map(|doc| DocumentCheck {
            key: doc.key,
            received: doc.received,
            expires_on: doc.expires_on,
        })
        .collect();
    let verification = state
        .decision_log
        .record_documents(&access, id, documents)
        .await?;
    respond(&state, &access, verification, id).await
}

#[derive(Deserialize, ToSchema)]
pub struct VerifyRequest {
    /// The values the officer verified, shaped like the request's answers.
    pub verified: Value,
}

/// Screens the applicant and evaluates the verified values on the request's environment's
/// Runtime (editors and owners). A screening match sends the request to compliance without
/// evaluating it; otherwise gaps above the product's threshold, or documents missing or
/// expired, send it to review. The request moves to in verification. Audited
/// (`intake_request.verified`, or `intake_request.screening_hit`).
#[utoipa::path(
    post,
    path = "/projects/{project_id}/requests/{request_id}/verification",
    tag = "verification",
    params(("project_id" = Uuid, Path), ("request_id" = Uuid, Path)),
    request_body = VerifyRequest,
    responses(
        (status = 200, body = VerificationResponse),
        (status = 400, description = "Verified values not an object, or more than 128 KiB (INVALID_REQUEST)", body = ErrorBody),
        (status = 403, description = "Viewers cannot (FORBIDDEN)", body = ErrorBody),
        (status = 404, description = "No such request (REQUEST_NOT_FOUND)", body = ErrorBody),
        (status = 409, description = "No Runtime address, no token yet, or a decision not served (RUNTIME_NOT_CONFIGURED, VERIFICATION_TOKEN_MISSING, VERIFICATION_TOKEN_REFUSED, DECISION_NOT_SERVED)", body = ErrorBody),
        (status = 422, description = "The Runtime refused the values (EVALUATION_REFUSED)", body = ErrorBody),
        (status = 502, description = "The Runtime could not be reached (RUNTIME_UNAVAILABLE)", body = ErrorBody),
    )
)]
pub async fn verify(
    State(state): State<AppState>,
    ProjectAccess(access): ProjectAccess,
    RequestId(id): RequestId,
    ApiJson(req): ApiJson<VerifyRequest>,
) -> Result<Json<VerificationResponse>, ApiError> {
    let verification = state.decision_log.verify(&access, id, req.verified).await?;
    respond(&state, &access, verification, id).await
}

#[derive(Deserialize, ToSchema)]
pub struct OverrideRequest {
    /// The result the officer keeps instead of the verified one.
    pub outcome: RequestOutcome,
    /// Why; 1 to 2000 characters.
    #[schema(max_length = 2000)]
    pub reason: String,
}

/// Overrides the verified result, with a reason (editors and owners; only owners override a
/// screening match). When the product asks for a second person, it waits for another member
/// to confirm it. Audited (`intake_request.overridden`).
#[utoipa::path(
    post,
    path = "/projects/{project_id}/requests/{request_id}/verification/override",
    tag = "verification",
    params(("project_id" = Uuid, Path), ("request_id" = Uuid, Path)),
    request_body = OverrideRequest,
    responses(
        (status = 200, body = VerificationResponse),
        (status = 400, description = "No reason, or longer than 2000 characters (INVALID_REQUEST)", body = ErrorBody),
        (status = 403, description = "Viewers cannot; only owners override a screening match (FORBIDDEN)", body = ErrorBody),
        (status = 404, description = "No such request (REQUEST_NOT_FOUND)", body = ErrorBody),
        (status = 409, description = "Not verified yet, or an override already made (NOT_OVERRIDABLE)", body = ErrorBody),
    )
)]
pub async fn override_result(
    State(state): State<AppState>,
    ProjectAccess(access): ProjectAccess,
    RequestId(id): RequestId,
    ApiJson(req): ApiJson<OverrideRequest>,
) -> Result<Json<VerificationResponse>, ApiError> {
    let verification = state
        .decision_log
        .override_verification(&access, id, req.outcome.into(), &req.reason)
        .await?;
    respond(&state, &access, verification, id).await
}

/// Confirms an override that waits for a second person (editors and owners, not the one who
/// made it). Audited (`intake_override.confirmed`).
#[utoipa::path(
    post,
    path = "/projects/{project_id}/requests/{request_id}/verification/confirm",
    tag = "verification",
    params(("project_id" = Uuid, Path), ("request_id" = Uuid, Path)),
    responses(
        (status = 200, body = VerificationResponse),
        (status = 403, description = "Viewers cannot (FORBIDDEN)", body = ErrorBody),
        (status = 404, description = "No such request (REQUEST_NOT_FOUND)", body = ErrorBody),
        (status = 409, description = "No override waits, or the same member (NOTHING_TO_CONFIRM, SECOND_PERSON_NEEDED)", body = ErrorBody),
    )
)]
pub async fn confirm(
    State(state): State<AppState>,
    ProjectAccess(access): ProjectAccess,
    RequestId(id): RequestId,
) -> Result<Json<VerificationResponse>, ApiError> {
    let verification = state.decision_log.confirm_override(&access, id).await?;
    respond(&state, &access, verification, id).await
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SheetQuery {
    /// The sheet's language; English by default.
    pub language: Option<ExplainLanguage>,
}

/// The request's pre-assessment sheet, as a PDF (any member): the declared and verified data,
/// the gaps, the screening, the result per criterion, the releases and the documents. Audited
/// (`intake_sheet.exported`).
#[utoipa::path(
    get,
    path = "/projects/{project_id}/requests/{request_id}/verification/sheet",
    tag = "verification",
    params(("project_id" = Uuid, Path), ("request_id" = Uuid, Path), SheetQuery),
    responses(
        (status = 200, description = "The sheet, `pre-assessment-<reference>.pdf`", content_type = "application/pdf"),
        (status = 404, description = "No such request (REQUEST_NOT_FOUND)", body = ErrorBody),
    )
)]
pub async fn sheet(
    State(state): State<AppState>,
    ProjectAccess(access): ProjectAccess,
    RequestId(id): RequestId,
    Query(query): Query<SheetQuery>,
) -> Result<Response, ApiError> {
    let locale = match query.language {
        Some(ExplainLanguage::Fr) => Locale::Fr,
        _ => Locale::En,
    };
    let reference = state.decision_log.queue_item(&access, id).await?.reference;
    let pdf = state
        .decision_log
        .pre_assessment_sheet(&access, id, locale)
        .await?;
    let name: String = reference
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    Ok((
        [
            (header::CONTENT_TYPE, "application/pdf".to_owned()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"pre-assessment-{name}.pdf\""),
            ),
        ],
        pdf,
    )
        .into_response())
}
