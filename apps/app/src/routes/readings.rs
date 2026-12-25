//! Documents read section by section before drafting (DNK-122, ADR-015): an editor starts a
//! reading, members follow it and read what each section gave, and an editor corrects and
//! confirms the data, which become the input contract a proposal is drafted with. From a
//! confirmed reading, an editor can ask for a plan (DNK-123): the rules grouped into decisions,
//! each drafted alone into a proposal, and a coverage report.

use crate::error::{ApiError, ErrorBody};
use crate::extract::{ApiJson, ProjectAccess, ReadingId};
use crate::routes::people::{emails, person, PersonRef};
use crate::routes::proposals::{chosen_documents, gather, model};
use crate::AppState;
use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use chrono::{DateTime, Utc};
use donka_authoring::decisions::{self, PlanAsk};
use donka_authoring::proposals::DocumentRef;
use donka_authoring::reading::{self, DataField, SectionRead};
use donka_authoring::readings::{
    PlanOutcome, PlanStatus, PlanSummary, PlannedOutcome, ReadingRecord, Status, StoredPlan,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Deserialize, ToSchema)]
pub struct ReadingRequest {
    /// The library documents to read (their latest versions), 1 to 10.
    pub documents: Vec<Uuid>,
}

/// A plan asked of a confirmed reading (DNK-123).
#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlanRequest {
    /// What to draft, in the editor's words.
    pub request: String,
    /// The key the decisions' keys are made from: one decision keeps it, several add their name.
    pub decision_key: String,
}

#[derive(Deserialize, ToSchema)]
pub struct ConfirmFieldsRequest {
    /// The data, as the editor corrected them: they become the input contract.
    pub fields: Vec<ReadingField>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum ReadingStatus {
    Reading,
    Ready,
    Failed,
    Confirmed,
}

impl From<Status> for ReadingStatus {
    fn from(status: Status) -> Self {
        match status {
            Status::Reading => Self::Reading,
            Status::Ready => Self::Ready,
            Status::Failed => Self::Failed,
            Status::Confirmed => Self::Confirmed,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum FieldType {
    Number,
    Integer,
    String,
    Boolean,
    Date,
}

impl FieldType {
    fn as_str(self) -> &'static str {
        match self {
            Self::Number => "number",
            Self::Integer => "integer",
            Self::String => "string",
            Self::Boolean => "boolean",
            Self::Date => "date",
        }
    }

    fn parse(text: &str) -> Self {
        match text {
            "number" => Self::Number,
            "integer" => Self::Integer,
            "boolean" => Self::Boolean,
            "date" => Self::Date,
            _ => Self::String,
        }
    }
}

/// One piece of data the rules read.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReadingField {
    /// A dotted field name of the request: `applicant.age`.
    pub name: String,
    #[serde(rename = "type")]
    pub kind: FieldType,
    #[serde(default)]
    pub unit: Option<String>,
    /// The values it takes, when the documents list them.
    #[serde(default)]
    pub values: Vec<String>,
    #[serde(default)]
    pub description: String,
    /// The sections that use it, as `document#section`.
    #[serde(default)]
    pub sections: Vec<String>,
}

impl From<DataField> for ReadingField {
    fn from(f: DataField) -> Self {
        Self {
            name: f.name,
            kind: FieldType::parse(&f.kind),
            unit: f.unit,
            values: f.values,
            description: f.description,
            sections: f.sections,
        }
    }
}

impl From<ReadingField> for DataField {
    fn from(f: ReadingField) -> Self {
        Self {
            name: f.name.trim().to_owned(),
            kind: f.kind.as_str().to_owned(),
            unit: f
                .unit
                .map(|u| u.trim().to_owned())
                .filter(|u| !u.is_empty()),
            values: f
                .values
                .into_iter()
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
                .collect(),
            description: f.description.trim().to_owned(),
            sections: f.sections,
        }
    }
}

/// A rule a section states.
#[derive(Serialize, ToSchema)]
pub struct ReadingRule {
    pub condition: String,
    pub action: String,
}

/// What one section gave.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReadingSection {
    /// `document#section`.
    pub reference: String,
    pub heading: Option<String>,
    pub rules: Vec<ReadingRule>,
    /// The data its rules read, by name.
    pub data: Vec<String>,
    /// Too short to hold a rule, so it was not sent to the model.
    pub skipped: bool,
    /// Why the model's answer for it could not be used.
    pub error: Option<String>,
}

impl From<SectionRead> for ReadingSection {
    fn from(s: SectionRead) -> Self {
        Self {
            reference: s.reference,
            heading: s.heading,
            rules: s
                .rules
                .into_iter()
                .map(|r| ReadingRule {
                    condition: r.condition,
                    action: r.action,
                })
                .collect(),
            data: s.data.into_iter().map(|d| d.name).collect(),
            skipped: s.skipped,
            error: s.error,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum PlanState {
    Drafting,
    Ready,
    Failed,
}

/// How one draft of a decision fared on the scenarios of all its drafts.
#[derive(Serialize, ToSchema)]
pub struct PlanDraftScore {
    pub passed: usize,
    pub total: usize,
    /// It loaded and passed its own checks.
    pub valid: bool,
}

/// A gap or an overlap the table checks find in a kept graph (DNK-76).
#[derive(Serialize, ToSchema)]
pub struct PlanFinding {
    /// `gap`, `overlap`, `neverMatches` or `incomplete`.
    pub kind: String,
    pub text: String,
}

/// A decision of the plan: its rules and, once drafted, its proposal.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlanDecision {
    pub key: String,
    pub name: String,
    /// The rules it implements, by their place in the reading (from 0).
    pub rules: Vec<usize>,
    /// The proposal its kept draft became.
    pub proposal_id: Option<Uuid>,
    pub scores: Vec<PlanDraftScore>,
    /// The kept draft's place in `scores`.
    pub kept: usize,
    pub findings: Vec<PlanFinding>,
    /// Why it could not be drafted.
    pub error: Option<String>,
}

/// A conflict or a gap between documents.
#[derive(Serialize, ToSchema)]
pub struct PlanIssue {
    pub text: String,
    /// The rules concerned, by their place in the reading (from 0).
    pub rules: Vec<usize>,
}

/// A rule in the coverage report.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CoveredRule {
    pub condition: String,
    pub action: String,
    /// The decision that took it, by key.
    pub decision: Option<String>,
    /// Its decision's kept draft cites its section.
    pub cited: bool,
}

#[derive(Serialize, ToSchema)]
pub struct CoveredSection {
    /// `document#section`.
    pub reference: String,
    pub heading: Option<String>,
    pub rules: Vec<CoveredRule>,
}

/// A question still open.
#[derive(Serialize, ToSchema)]
pub struct OpenQuestion {
    /// `question` (a draft asked it), `conflict` or `gap` (between documents), or a table check's
    /// finding: `gap`, `overlap`, `neverMatches`, `incomplete`.
    pub kind: String,
    pub text: String,
    /// The decision it is about, by key.
    pub decision: Option<String>,
    /// The sections concerned, as `document#section`.
    pub sources: Vec<String>,
}

/// Which sections became which rules and decisions, which gave none, and what is still open.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlanCoverage {
    pub sections: Vec<CoveredSection>,
    /// Sections that stated no rule.
    pub without_rules: Vec<String>,
    pub questions: Vec<OpenQuestion>,
    /// Sections with a rule, and of those the sections a kept draft cites.
    pub with_rules: usize,
    pub covered: usize,
}

/// The reading's latest plan (DNK-123).
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlanResponse {
    pub status: PlanState,
    pub requested_by: Option<PersonRef>,
    pub requested_at: DateTime<Utc>,
    /// Drafts made of each decision.
    pub drafts: i32,
    /// Decisions found, and drafted so far.
    pub decisions_total: i32,
    pub decisions_drafted: i32,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub seconds: f64,
    pub error: Option<String>,
    pub request: Option<String>,
    pub decision_key: Option<String>,
    /// Once drafted: the decisions, the conflicts and gaps between documents, the rules no
    /// decision took, and the coverage.
    pub decisions: Option<Vec<PlanDecision>>,
    pub conflicts: Option<Vec<PlanIssue>>,
    pub gaps: Option<Vec<PlanIssue>>,
    pub unassigned: Option<Vec<usize>>,
    /// Why the rules were not grouped as the model answered: they then all went to one decision.
    pub grouping_error: Option<String>,
    pub coverage: Option<PlanCoverage>,
}

fn plan_response(
    emails: &HashMap<Uuid, String>,
    summary: PlanSummary,
    stored: Option<StoredPlan>,
) -> PlanResponse {
    let (request, decision_key, outcome) = match stored {
        Some(plan) => (Some(plan.request), Some(plan.base_key), plan.outcome),
        None => (None, None, None),
    };
    let issues = |list: Vec<decisions::Issue>| {
        list.into_iter()
            .map(|i| PlanIssue {
                text: i.text,
                rules: i.rules,
            })
            .collect()
    };
    let mut response = PlanResponse {
        status: match summary.status {
            PlanStatus::Drafting => PlanState::Drafting,
            PlanStatus::Ready => PlanState::Ready,
            PlanStatus::Failed => PlanState::Failed,
        },
        requested_by: person(emails, Some(summary.requested_by)),
        requested_at: summary.requested_at,
        drafts: summary.drafts,
        decisions_total: summary.decisions,
        decisions_drafted: summary.drafted,
        input_tokens: summary.input_tokens,
        output_tokens: summary.output_tokens,
        seconds: summary.seconds,
        error: summary.error,
        request,
        decision_key,
        decisions: None,
        conflicts: None,
        gaps: None,
        unassigned: None,
        grouping_error: None,
        coverage: None,
    };
    if let Some(PlanOutcome {
        grouping,
        decisions,
        coverage,
    }) = outcome
    {
        response.decisions = Some(decisions.into_iter().map(plan_decision).collect());
        response.conflicts = Some(issues(grouping.conflicts));
        response.gaps = Some(issues(grouping.gaps));
        response.unassigned = Some(grouping.unassigned);
        response.grouping_error = grouping.error;
        response.coverage = Some(PlanCoverage {
            sections: coverage
                .sections
                .into_iter()
                .map(|s| CoveredSection {
                    reference: s.reference,
                    heading: s.heading,
                    rules: s
                        .rules
                        .into_iter()
                        .map(|r| CoveredRule {
                            condition: r.condition,
                            action: r.action,
                            decision: r.decision,
                            cited: r.cited,
                        })
                        .collect(),
                })
                .collect(),
            without_rules: coverage.without_rules,
            questions: coverage
                .questions
                .into_iter()
                .map(|q| OpenQuestion {
                    kind: q.kind,
                    text: q.text,
                    decision: q.decision,
                    sources: q.sources,
                })
                .collect(),
            with_rules: coverage.with_rules,
            covered: coverage.covered,
        });
    }
    response
}

fn plan_decision(d: PlannedOutcome) -> PlanDecision {
    PlanDecision {
        key: d.planned.key,
        name: d.planned.name,
        rules: d.planned.rules,
        proposal_id: d.proposal_id,
        scores: d
            .scores
            .into_iter()
            .map(|s| PlanDraftScore {
                passed: s.passed,
                total: s.total,
                valid: s.valid,
            })
            .collect(),
        kept: d.kept,
        findings: d
            .findings
            .into_iter()
            .map(|f| PlanFinding {
                kind: f.kind,
                text: f.text,
            })
            .collect(),
        error: d.error,
    }
}

#[derive(Serialize, ToSchema)]
pub struct ReadingDocument {
    pub id: Uuid,
    pub name: String,
    pub version: i32,
}

/// A reading: how far it has gone and, once read, what it found.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReadingResponse {
    pub id: Uuid,
    pub status: ReadingStatus,
    pub documents: Vec<ReadingDocument>,
    pub requested_by: Option<PersonRef>,
    pub requested_at: DateTime<Utc>,
    pub model: Option<String>,
    pub sections_total: i32,
    pub sections_read: i32,
    /// Rules found, once read.
    pub rules: i32,
    /// Fields in the merged data, once read.
    pub fields: i32,
    /// Calls to the model so far.
    pub calls: i32,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub seconds: f64,
    pub error: Option<String>,
    pub confirmed_by: Option<PersonRef>,
    pub confirmed_at: Option<DateTime<Utc>>,
    /// What each section gave, once read.
    pub sections: Option<Vec<ReadingSection>>,
    /// The data merged across sections, once read.
    pub data: Option<Vec<ReadingField>>,
    /// The data an editor confirmed, and the input contract they make.
    pub confirmed: Option<Vec<ReadingField>>,
    #[schema(value_type = Option<Object>)]
    pub contract: Option<serde_json::Value>,
    /// The latest plan asked of it, once one was (DNK-123); in a list, its state only.
    pub plan: Option<PlanResponse>,
}

async fn response(state: &AppState, record: ReadingRecord) -> Result<ReadingResponse, ApiError> {
    let s = record.summary;
    let emails = emails(
        state,
        [
            Some(s.requested_by),
            s.confirmed_by,
            s.plan.as_ref().map(|p| p.requested_by),
        ],
    )
    .await?;
    let found = record.found;
    Ok(response_with(&emails, s, found))
}

fn response_with(
    emails: &HashMap<Uuid, String>,
    s: donka_authoring::readings::ReadingSummary,
    found: Option<donka_authoring::readings::Found>,
) -> ReadingResponse {
    let (sections, data, confirmed, contract, stored_plan) = match found {
        Some(found) => (
            Some(found.sections.into_iter().map(Into::into).collect()),
            Some(found.data.into_iter().map(Into::into).collect()),
            found
                .confirmed
                .map(|fields| fields.into_iter().map(Into::into).collect()),
            found.contract,
            found.plan,
        ),
        None => (None, None, None, None, None),
    };
    let plan = s
        .plan
        .clone()
        .map(|summary| plan_response(emails, summary, stored_plan));
    ReadingResponse {
        id: s.id,
        status: s.status.into(),
        documents: s
            .documents
            .into_iter()
            .map(|d| ReadingDocument {
                id: d.id,
                name: d.name,
                version: d.version,
            })
            .collect(),
        requested_by: person(emails, Some(s.requested_by)),
        requested_at: s.requested_at,
        model: s.model,
        sections_total: s.sections_total,
        sections_read: s.sections_read,
        rules: s.rules,
        fields: s.fields,
        calls: s.calls,
        input_tokens: s.input_tokens,
        output_tokens: s.output_tokens,
        seconds: s.seconds,
        error: s.error,
        confirmed_by: person(emails, s.confirmed_by),
        confirmed_at: s.confirmed_at,
        sections,
        data,
        confirmed,
        contract,
        plan,
    }
}

/// Reads the documents section by section in the background (editors): each section alone gives
/// the rules it states and the data they use, and the data are merged into one list for an
/// editor to confirm. A manual of any length is read whole; the calls and tokens are counted.
#[utoipa::path(
    post,
    path = "/projects/{project_id}/readings",
    tag = "proposals",
    params(("project_id" = Uuid, Path)),
    request_body = ReadingRequest,
    responses(
        (status = 202, body = ReadingResponse),
        (status = 400, description = "No document, or more than 10 (INVALID_REQUEST)", body = ErrorBody),
        (status = 403, description = "A viewer (FORBIDDEN); authoring is off (MODULE_NOT_LICENSED, MODULE_OFF)", body = ErrorBody),
        (status = 404, description = "A document is not in the library (DOCUMENT_NOT_FOUND)", body = ErrorBody),
        (status = 409, description = "PROJECT_ARCHIVED", body = ErrorBody),
    )
)]
pub async fn start(
    State(state): State<AppState>,
    ProjectAccess(access): ProjectAccess,
    ApiJson(req): ApiJson<ReadingRequest>,
) -> Result<(StatusCode, Json<ReadingResponse>), ApiError> {
    let client = model(&state)?;
    let chosen = chosen_documents(req.documents)?;
    let (documents, sources, _) = gather(&state, &access, chosen).await?;
    let id = state
        .readings
        .request(&access, &documents, sources.len(), &client.settings().model)
        .await?;
    let readings = state.readings.clone();
    tokio::spawn(async move {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let keeper = {
            let readings = readings.clone();
            tokio::spawn(async move {
                while let Some(progress) = rx.recv().await {
                    if let Err(err) = readings.progress(id, progress).await {
                        tracing::warn!(reading = %id, %err, "the reading's progress was not kept");
                    }
                }
            })
        };
        let outcome = reading::read(&client, &sources, &mut |progress| {
            let _ = tx.send(progress);
        })
        .await
        .map_err(|err| err.to_string());
        drop(tx);
        let _ = keeper.await;
        if let Err(err) = &outcome {
            tracing::warn!(reading = %id, %err, "reading failed");
        }
        if let Err(err) = readings.finish(id, outcome).await {
            tracing::error!(reading = %id, %err, "the reading could not be stored");
        }
    });
    let record = state.readings.get(&access, id).await?;
    Ok((StatusCode::ACCEPTED, Json(response(&state, record).await?)))
}

/// The project's readings, newest first, without what they found (any member).
#[utoipa::path(
    get,
    path = "/projects/{project_id}/readings",
    tag = "proposals",
    params(("project_id" = Uuid, Path)),
    responses(
        (status = 200, body = Vec<ReadingResponse>),
        (status = 403, description = "Authoring is off (MODULE_NOT_LICENSED, MODULE_OFF)", body = ErrorBody),
    )
)]
pub async fn list(
    State(state): State<AppState>,
    ProjectAccess(access): ProjectAccess,
) -> Result<Json<Vec<ReadingResponse>>, ApiError> {
    model(&state)?;
    let readings = state.readings.list(&access).await?;
    let emails = emails(
        &state,
        readings.iter().flat_map(|r| {
            [
                Some(r.requested_by),
                r.confirmed_by,
                r.plan.as_ref().map(|p| p.requested_by),
            ]
        }),
    )
    .await?;
    Ok(Json(
        readings
            .into_iter()
            .map(|r| response_with(&emails, r, None))
            .collect(),
    ))
}

/// One reading: how far it has gone and, once read, what each section gave and the data (any
/// member).
#[utoipa::path(
    get,
    path = "/projects/{project_id}/readings/{reading_id}",
    tag = "proposals",
    params(("project_id" = Uuid, Path), ("reading_id" = Uuid, Path)),
    responses(
        (status = 200, body = ReadingResponse),
        (status = 403, description = "Authoring is off (MODULE_NOT_LICENSED, MODULE_OFF)", body = ErrorBody),
        (status = 404, description = "READING_NOT_FOUND", body = ErrorBody),
    )
)]
pub async fn get(
    State(state): State<AppState>,
    ProjectAccess(access): ProjectAccess,
    ReadingId(reading): ReadingId,
) -> Result<Json<ReadingResponse>, ApiError> {
    model(&state)?;
    let record = state.readings.get(&access, reading).await?;
    Ok(Json(response(&state, record).await?))
}

/// Confirms the data, as an editor corrected them (editors): they become the input contract
/// that a proposal asked with this reading is drafted with. Confirming again replaces it.
#[utoipa::path(
    put,
    path = "/projects/{project_id}/readings/{reading_id}/fields",
    tag = "proposals",
    params(("project_id" = Uuid, Path), ("reading_id" = Uuid, Path)),
    request_body = ConfirmFieldsRequest,
    responses(
        (status = 200, body = ReadingResponse),
        (status = 400, description = "A field name, type or duplicate is refused (INVALID_REQUEST)", body = ErrorBody),
        (status = 403, description = "A viewer (FORBIDDEN); authoring is off (MODULE_NOT_LICENSED, MODULE_OFF)", body = ErrorBody),
        (status = 404, description = "READING_NOT_FOUND", body = ErrorBody),
        (status = 409, description = "Still reading, or failed (READING_NOT_READY); PROJECT_ARCHIVED", body = ErrorBody),
    )
)]
pub async fn confirm(
    State(state): State<AppState>,
    ProjectAccess(access): ProjectAccess,
    ReadingId(reading): ReadingId,
    ApiJson(req): ApiJson<ConfirmFieldsRequest>,
) -> Result<Json<ReadingResponse>, ApiError> {
    model(&state)?;
    let fields = req.fields.into_iter().map(Into::into).collect();
    let record = state.readings.confirm(&access, reading, fields).await?;
    Ok(Json(response(&state, record).await?))
}

/// Groups a confirmed reading's rules into decisions and drafts each in the background (editors,
/// DNK-123): the conflicts and gaps between documents are listed, each decision is drafted alone
/// from its rules against the confirmed contract with scenarios at the rules' boundaries
/// (`DONKA_AUTHORING_DRAFTS` drafts, the one passing the most scenarios kept), each kept draft
/// becomes a proposal with the table checks' findings, and a coverage report shows which sections
/// became which rules and which gave none. It replaces the reading's last plan.
#[utoipa::path(
    post,
    path = "/projects/{project_id}/readings/{reading_id}/plan",
    tag = "proposals",
    params(("project_id" = Uuid, Path), ("reading_id" = Uuid, Path)),
    request_body = PlanRequest,
    responses(
        (status = 202, body = ReadingResponse),
        (status = 400, description = "An empty or too long request, or a key that is not a decision key (INVALID_REQUEST)", body = ErrorBody),
        (status = 403, description = "A viewer (FORBIDDEN); authoring is off (MODULE_NOT_LICENSED, MODULE_OFF)", body = ErrorBody),
        (status = 404, description = "READING_NOT_FOUND", body = ErrorBody),
        (status = 409, description = "Not confirmed yet, or a plan is drafting (READING_NOT_READY); PROJECT_ARCHIVED", body = ErrorBody),
    )
)]
pub async fn plan(
    State(state): State<AppState>,
    ProjectAccess(access): ProjectAccess,
    ReadingId(reading): ReadingId,
    ApiJson(req): ApiJson<PlanRequest>,
) -> Result<(StatusCode, Json<ReadingResponse>), ApiError> {
    let client = model(&state)?;
    let base_key = donka_decision::check_key(&req.decision_key)?;
    let drafts = state.authoring_drafts;
    let start = state
        .readings
        .request_plan(
            &access,
            reading,
            &req.request,
            &base_key,
            drafts,
            &client.settings().model,
        )
        .await?;
    let chosen: Vec<Uuid> = start.documents.iter().map(|d| d.id).collect();
    let (_, sources, headings) = match chosen_documents(chosen) {
        Ok(chosen) => gather(&state, &access, chosen).await,
        Err(err) => Err(err),
    }
    .inspect_err(
        |err| tracing::warn!(reading = %reading, ?err, "the plan's documents could not be read"),
    )
    .unwrap_or_default();
    let request = req.request.trim().to_owned();
    let readings = state.readings.clone();
    let proposals = state.proposals.clone();
    let runtime = state.runtime.clone();
    let attempts = state.authoring_attempts;
    tokio::spawn(async move {
        let documents: Vec<DocumentRef> = start.documents.clone();
        // Each decision becomes a proposal as soon as it is drafted, so editors can review the
        // first while the next are drafted.
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<(
            usize,
            usize,
            Result<decisions::DecisionDraft, String>,
        )>();
        let keeper = {
            let readings = readings.clone();
            let proposals = proposals.clone();
            let request = request.clone();
            let model = client.settings().model.clone();
            tokio::spawn(async move {
                let mut made: HashMap<String, Uuid> = HashMap::new();
                while let Some((done, total, outcome)) = rx.recv().await {
                    if let Ok(draft) = outcome {
                        let asked = proposals
                            .request(
                                &access,
                                &draft.planned.key,
                                None,
                                &format!("{request}\n{}", draft.planned.name),
                                &documents,
                                &model,
                                Some(reading),
                            )
                            .await;
                        match asked {
                            Ok(id) => {
                                if let Err(err) = proposals
                                    .finish(id, Ok(draft.drafted), headings.clone())
                                    .await
                                {
                                    tracing::error!(proposal = %id, %err, "a plan's proposal could not be stored");
                                }
                                made.insert(draft.planned.key, id);
                            }
                            Err(err) => {
                                tracing::warn!(reading = %reading, %err, "a plan's proposal could not be recorded");
                            }
                        }
                    }
                    if let Err(err) = readings.plan_progress(reading, done, total).await {
                        tracing::warn!(reading = %reading, %err, "the plan's progress was not kept");
                    }
                }
                made
            })
        };
        let plan = decisions::plan(
            &client,
            runtime.as_ref(),
            &PlanAsk {
                request: &request,
                base_key: &base_key,
                contract: &start.contract,
                attempts,
                drafts,
            },
            &start.sections,
            &sources,
            &mut |done, total, outcome| {
                let _ = tx.send((done, total, outcome.cloned().map_err(|f| f.error.clone())));
            },
        )
        .await;
        drop(tx);
        let made = keeper.await.unwrap_or_default();
        let mut outcomes: Vec<PlannedOutcome> = plan
            .drafts
            .iter()
            .map(|d| PlannedOutcome {
                planned: d.planned.clone(),
                proposal_id: made.get(&d.planned.key).copied(),
                scores: d.scores.clone(),
                kept: d.kept,
                findings: d.findings.clone(),
                error: None,
            })
            .collect();
        outcomes.extend(plan.failed.iter().map(|f| PlannedOutcome {
            planned: f.planned.clone(),
            proposal_id: None,
            scores: Vec::new(),
            kept: 0,
            findings: Vec::new(),
            error: Some(f.error.clone()),
        }));
        // In the order the rules were grouped.
        let order: Vec<&str> = plan
            .grouping
            .decisions
            .iter()
            .map(|d| d.key.as_str())
            .collect();
        outcomes.sort_by_key(|o| order.iter().position(|k| *k == o.planned.key));
        let outcome = if plan.drafts.is_empty() {
            Err(plan
                .failed
                .first()
                .map_or_else(|| "no rule to draft from".to_owned(), |f| f.error.clone()))
        } else {
            Ok(PlanOutcome {
                grouping: plan.grouping.clone(),
                decisions: outcomes,
                coverage: plan.coverage.clone(),
            })
        };
        if let Err(err) = &outcome {
            tracing::warn!(reading = %reading, %err, "the plan drafted nothing");
        }
        if let Err(err) = readings
            .finish_plan(reading, outcome, plan.tokens, plan.elapsed.as_secs_f64())
            .await
        {
            tracing::error!(reading = %reading, %err, "the plan could not be stored");
        }
    });
    let record = state.readings.get(&access, reading).await?;
    Ok((StatusCode::ACCEPTED, Json(response(&state, record).await?)))
}
