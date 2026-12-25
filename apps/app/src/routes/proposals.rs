//! Proposals from the authoring assistant (DNK-111, ADR-013). An editor chooses documents and
//! asks for a new decision or a change to one; the model drafts a proposal in the background,
//! Studio checks it (the JDM schema and the contract, the engine, its scenarios, its sources) and
//! sends what fails back to the model. The editor then reads the proposal, its sources and its
//! checks, and accepts all or part of it into the draft, or discards it. Nothing reaches the
//! draft before that, and releases and approvals are unchanged.

use crate::error::{ApiError, ErrorBody};
use crate::extract::{ApiJson, ProjectAccess, ProposalId};
use crate::routes::decisions::{conflict_or, graph_schema};
use crate::routes::people::{emails, known_person, person, PersonRef};
use crate::routes::scenarios::object_schema;
use crate::AppState;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::Json;
use chrono::{DateTime, Utc};
use donka_authoring::proposal::{self, Ask, Source};
use donka_authoring::proposals::{
    Body, DocumentRef, ProposalRecord, ProposalSummary, Status, Taken, MAX_DOCUMENTS,
};
use donka_decision::{Match, ScenarioFields};
use donka_licence::Module;
use donka_shared::page::PageRequest;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProposalRequest {
    /// What the editor asks, in their words.
    pub request: String,
    /// The decision to change, or the key of a new one.
    pub decision_key: String,
    /// The library documents to draft from (their latest versions), 1 to 10; with a reading,
    /// its documents when none are named.
    #[serde(default)]
    pub documents: Vec<Uuid>,
    /// A confirmed reading (DNK-122): the proposal is drafted with the data an editor agreed as
    /// its input contract and the rules found section by section.
    #[serde(default)]
    pub reading_id: Option<Uuid>,
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AcceptProposalRequest {
    /// Take the proposed graph, its input contract included.
    #[serde(default)]
    pub graph: bool,
    /// The proposed scenarios to add, by their place in `proposal.scenarios`.
    #[serde(default)]
    pub scenarios: Vec<usize>,
    /// The draft's revision as the editor saw it; required to change an existing decision's
    /// graph, so a save made since is never overwritten (`409 DECISION_CONFLICT`).
    pub revision: Option<i32>,
}

#[derive(Deserialize, IntoParams)]
#[serde(rename_all = "camelCase")]
pub struct ListParams {
    /// Only the proposals for this decision key.
    pub decision_key: Option<String>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum ProposalStatus {
    Drafting,
    Ready,
    Failed,
    Accepted,
    Discarded,
}

impl From<Status> for ProposalStatus {
    fn from(status: Status) -> Self {
        match status {
            Status::Drafting => Self::Drafting,
            Status::Ready => Self::Ready,
            Status::Failed => Self::Failed,
            Status::Accepted => Self::Accepted,
            Status::Discarded => Self::Discarded,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct ProposalDocument {
    pub id: Uuid,
    pub name: String,
    pub version: i32,
}

#[derive(Serialize, ToSchema)]
pub struct ProposalTaken {
    pub graph: bool,
    pub scenarios: Vec<usize>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProposalSummaryResponse {
    pub id: Uuid,
    pub decision_key: String,
    /// The decision it changes, or the one created when it was accepted.
    pub decision_id: Option<Uuid>,
    pub status: ProposalStatus,
    pub requested_by: PersonRef,
    pub requested_at: DateTime<Utc>,
    pub documents: Vec<ProposalDocument>,
    pub model: Option<String>,
    /// Proposals the model was asked for, corrections included.
    pub attempts: i32,
    /// Whether the last proposal passed every check; absent until drafted.
    pub passed: Option<bool>,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub seconds: f64,
    /// Why no proposal came back, when it failed.
    pub error: Option<String>,
    /// What was accepted, once accepted.
    pub taken: Option<ProposalTaken>,
    pub decided_by: Option<PersonRef>,
    pub decided_at: Option<DateTime<Utc>>,
}

#[derive(Serialize, ToSchema)]
pub struct ProposedScenarioResponse {
    pub name: String,
    #[schema(schema_with = object_schema)]
    pub input: Value,
    /// Fields the output must have; others are free.
    #[schema(schema_with = object_schema)]
    pub expected: Value,
}

#[derive(Serialize, ToSchema)]
pub struct ProposalCitation {
    /// `document#section`, as the model cites it.
    pub reference: String,
    /// The section's heading, when the reference names a section the model was given.
    pub heading: Option<String>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProposalChangeResponse {
    /// What changed: a node, the contract, a rule.
    pub target: String,
    pub description: String,
    pub sources: Vec<ProposalCitation>,
    /// It cites no section the model was given: the model's assumption.
    pub assumption: bool,
}

#[derive(Serialize, ToSchema)]
pub struct ProposalQuestion {
    pub text: String,
    pub sources: Vec<ProposalCitation>,
}

#[derive(Serialize, ToSchema)]
pub struct ProposalScenarioCheck {
    pub name: String,
    pub passed: bool,
    /// The fields that differ, or the engine's error.
    pub problems: Vec<String>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProposalChecks {
    /// Why the graph or its contract was refused; absent when it loads.
    pub graph: Option<String>,
    pub scenarios: Vec<ProposalScenarioCheck>,
    /// Cited references that name no section the model was given.
    pub unknown_sources: Vec<String>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProposalBodyResponse {
    pub summary: String,
    /// The proposed decision graph (JDM), its input node holding the contract and form hints.
    #[schema(schema_with = graph_schema)]
    pub graph: Value,
    pub scenarios: Vec<ProposedScenarioResponse>,
    pub changes: Vec<ProposalChangeResponse>,
    /// Requirements the documents leave missing or contradict.
    pub questions: Vec<ProposalQuestion>,
    /// The checks of the proposal shown, after any correction.
    pub checks: ProposalChecks,
    /// Whether the first proposal passed, before any correction.
    pub passed_first: bool,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProposalResponse {
    #[serde(flatten)]
    pub summary: ProposalSummaryResponse,
    pub request: String,
    /// Absent while drafting and when drafting failed.
    pub proposal: Option<ProposalBodyResponse>,
}

fn citations(references: &[String], headings: &BTreeMap<String, String>) -> Vec<ProposalCitation> {
    references
        .iter()
        .map(|reference| ProposalCitation {
            reference: reference.clone(),
            heading: headings.get(reference).cloned(),
        })
        .collect()
}

fn body(drafted: Body) -> ProposalBodyResponse {
    let Body {
        proposal,
        checks,
        first_checks,
        citations: headings,
    } = drafted;
    ProposalBodyResponse {
        summary: proposal.summary,
        graph: proposal.graph,
        scenarios: proposal
            .scenarios
            .into_iter()
            .map(|s| ProposedScenarioResponse {
                name: s.name,
                input: s.input,
                expected: s.expected,
            })
            .collect(),
        changes: proposal
            .changes
            .into_iter()
            .map(|c| ProposalChangeResponse {
                assumption: !c.sources.iter().any(|r| headings.contains_key(r)),
                sources: citations(&c.sources, &headings),
                target: c.target,
                description: c.description,
            })
            .collect(),
        questions: proposal
            .questions
            .into_iter()
            .map(|q| ProposalQuestion {
                sources: citations(&q.sources, &headings),
                text: q.text,
            })
            .collect(),
        passed_first: first_checks.passed() && first_checks.unknown_sources.is_empty(),
        checks: ProposalChecks {
            graph: checks.graph,
            scenarios: checks
                .scenarios
                .into_iter()
                .map(|s| ProposalScenarioCheck {
                    name: s.name,
                    passed: s.passed,
                    problems: s.problems,
                })
                .collect(),
            unknown_sources: checks.unknown_sources,
        },
    }
}

fn summary(emails: &HashMap<Uuid, String>, p: ProposalSummary) -> ProposalSummaryResponse {
    ProposalSummaryResponse {
        id: p.id,
        decision_key: p.decision_key,
        decision_id: p.decision_id,
        status: p.status.into(),
        requested_by: known_person(emails, p.requested_by),
        requested_at: p.requested_at,
        documents: p
            .documents
            .into_iter()
            .map(|d| ProposalDocument {
                id: d.id,
                name: d.name,
                version: d.version,
            })
            .collect(),
        model: p.model,
        attempts: p.attempts,
        passed: p.passed,
        input_tokens: p.input_tokens,
        output_tokens: p.output_tokens,
        seconds: p.seconds,
        error: p.error,
        taken: p.taken.map(|t| ProposalTaken {
            graph: t.graph,
            scenarios: t.scenarios,
        }),
        decided_by: person(emails, p.decided_by),
        decided_at: p.decided_at,
    }
}

async fn full(state: &AppState, record: ProposalRecord) -> Result<ProposalResponse, ApiError> {
    let emails = emails(
        state,
        [Some(record.summary.requested_by), record.summary.decided_by],
    )
    .await?;
    Ok(ProposalResponse {
        summary: summary(&emails, record.summary),
        request: record.request,
        proposal: record.drafted.map(body),
    })
}

/// Authoring is on: licensed, turned on, and a model configured.
pub(crate) fn model(state: &AppState) -> Result<donka_model::Client, ApiError> {
    state.licensing.require(Module::Authoring)?;
    state
        .authoring
        .clone()
        .ok_or(ApiError::ModuleOff(Module::Authoring))
}

/// The project's proposals, newest first (any member).
#[utoipa::path(
    get,
    path = "/projects/{project_id}/proposals",
    tag = "proposals",
    params(("project_id" = Uuid, Path), ListParams),
    responses(
        (status = 200, body = Vec<ProposalSummaryResponse>),
        (status = 403, description = "Authoring is off (MODULE_NOT_LICENSED, MODULE_OFF)", body = ErrorBody),
        (status = 404, description = "Not a member (PROJECT_NOT_FOUND)", body = ErrorBody),
    )
)]
pub async fn list(
    State(state): State<AppState>,
    ProjectAccess(access): ProjectAccess,
    Query(params): Query<ListParams>,
) -> Result<Json<Vec<ProposalSummaryResponse>>, ApiError> {
    model(&state)?;
    let items = state
        .proposals
        .list(&access, params.decision_key.as_deref())
        .await?;
    let emails = emails(
        &state,
        items
            .iter()
            .flat_map(|p| [Some(p.requested_by), p.decided_by]),
    )
    .await?;
    Ok(Json(
        items.into_iter().map(|p| summary(&emails, p)).collect(),
    ))
}

/// Asks the assistant for a proposal (editors): a new decision when no decision has the key, a
/// change to it otherwise. The answer comes back at once with the proposal drafting; read it
/// again until it is ready or failed. The documents' sections are sent to the configured model.
#[utoipa::path(
    post,
    path = "/projects/{project_id}/proposals",
    tag = "proposals",
    params(("project_id" = Uuid, Path)),
    request_body = ProposalRequest,
    responses(
        (status = 202, description = "Drafting", body = ProposalResponse),
        (status = 400, description = "An empty or long request, an invalid key, or 0 or more than 10 documents (INVALID_REQUEST, INVALID_KEY)", body = ErrorBody),
        (status = 403, description = "A viewer (FORBIDDEN); authoring is off (MODULE_NOT_LICENSED, MODULE_OFF)", body = ErrorBody),
        (status = 404, description = "A document is not in the library (DOCUMENT_NOT_FOUND)", body = ErrorBody),
        (status = 409, description = "PROJECT_ARCHIVED", body = ErrorBody),
    )
)]
pub async fn request(
    State(state): State<AppState>,
    ProjectAccess(access): ProjectAccess,
    ApiJson(req): ApiJson<ProposalRequest>,
) -> Result<(StatusCode, Json<ProposalResponse>), ApiError> {
    let client = model(&state)?;
    let mut documents = req.documents;
    let agreed = match req.reading_id {
        Some(reading) => {
            let agreed = state.readings.agreed(&access, reading).await?;
            if documents.is_empty() {
                let record = state.readings.get(&access, reading).await?;
                documents = record.summary.documents.iter().map(|d| d.id).collect();
            }
            Some((reading, agreed))
        }
        None => None,
    };
    let record = start(
        &state,
        &access,
        &client,
        &req.decision_key,
        &req.request,
        documents,
        agreed,
    )
    .await?;
    Ok((StatusCode::ACCEPTED, Json(full(&state, record).await?)))
}

/// Records a request for a proposal and drafts it in the background (editors): the documents'
/// latest sections go to the model with the decision's current graph when it exists. Shared by
/// the proposals route and the conversation (DNK-112), so a change asked in either is checked the
/// same way. The answer is the request as it was recorded, read before drafting starts, so it
/// always says `drafting` however fast the model is.
pub(crate) async fn start(
    state: &AppState,
    access: &donka_project::Access,
    client: &donka_model::Client,
    decision_key: &str,
    request: &str,
    documents: Vec<Uuid>,
    agreed: Option<(Uuid, donka_authoring::reading::Agreed)>,
) -> Result<ProposalRecord, ApiError> {
    let key = donka_decision::check_key(decision_key)?;
    let chosen = chosen_documents(documents)?;
    let existing = state
        .decisions
        .list(access)
        .await?
        .into_iter()
        .find(|d| d.key == key);
    let current = match &existing {
        Some(summary) => Some(state.decisions.get(access, summary.id).await?.content),
        None => None,
    };
    let (documents, sources, headings) = gather(state, access, chosen).await?;
    let reading_id = agreed.as_ref().map(|(id, _)| *id);
    let id = state
        .proposals
        .request(
            access,
            &key,
            existing.as_ref().map(|d| d.id),
            request,
            &documents,
            &client.settings().model,
            reading_id,
        )
        .await?;
    let ask = Ask {
        agreed: agreed.map(|(_, agreed)| agreed),
        request: request.trim().to_owned(),
        decision_key: key,
        current,
    };
    let record = state.proposals.get(access, id).await?;
    let proposals = state.proposals.clone();
    let runtime = state.runtime.clone();
    let attempts = state.authoring_attempts;
    let client = client.clone();
    tokio::spawn(async move {
        let outcome = proposal::draft(&client, runtime.as_ref(), &ask, &sources, attempts)
            .await
            .map_err(|err| err.to_string());
        if let Err(err) = &outcome {
            tracing::warn!(proposal = %id, %err, "drafting failed");
        }
        if let Err(err) = proposals.finish(id, outcome, headings).await {
            tracing::error!(proposal = %id, %err, "the proposal could not be stored");
        }
    });
    Ok(record)
}

/// The documents asked for, each once, 1 to 10.
pub(crate) fn chosen_documents(documents: Vec<Uuid>) -> Result<Vec<Uuid>, ApiError> {
    let mut chosen: Vec<Uuid> = Vec::new();
    for id in documents {
        if !chosen.contains(&id) {
            chosen.push(id);
        }
    }
    if chosen.is_empty() || chosen.len() > MAX_DOCUMENTS {
        return Err(donka_authoring::ProposalsError::InvalidDocuments.into());
    }
    Ok(chosen)
}

/// The latest sections of each document, as the model reads them, and each section's heading
/// by reference.
pub(crate) async fn gather(
    state: &AppState,
    access: &donka_project::Access,
    chosen: Vec<Uuid>,
) -> Result<(Vec<DocumentRef>, Vec<Source>, BTreeMap<String, String>), ApiError> {
    let mut documents = Vec::new();
    let mut sources = Vec::new();
    let mut headings = BTreeMap::new();
    for id in chosen {
        let (name, version, sections) = state.library.latest_sections(access, id).await?;
        for section in sections {
            let source = Source {
                document: name.clone(),
                section,
            };
            headings.insert(
                source.reference(),
                source.section.heading.clone().unwrap_or_default(),
            );
            sources.push(source);
        }
        documents.push(DocumentRef { id, name, version });
    }
    Ok((documents, sources, headings))
}

/// One proposal: the request, and once drafted the proposal, its sources and its checks (any
/// member).
#[utoipa::path(
    get,
    path = "/projects/{project_id}/proposals/{proposal_id}",
    tag = "proposals",
    params(("project_id" = Uuid, Path), ("proposal_id" = Uuid, Path)),
    responses(
        (status = 200, body = ProposalResponse),
        (status = 403, description = "Authoring is off (MODULE_NOT_LICENSED, MODULE_OFF)", body = ErrorBody),
        (status = 404, description = "PROPOSAL_NOT_FOUND", body = ErrorBody),
    )
)]
pub async fn get(
    State(state): State<AppState>,
    ProjectAccess(access): ProjectAccess,
    ProposalId(id): ProposalId,
) -> Result<Json<ProposalResponse>, ApiError> {
    model(&state)?;
    let record = state.proposals.get(&access, id).await?;
    Ok(Json(full(&state, record).await?))
}

/// Takes all or part of a ready proposal into the decision (editors): its graph saved as the
/// draft, as an edit of theirs, and the chosen scenarios added. A new decision is created with
/// the graph. Audited with the proposal, its sources and its checks.
#[utoipa::path(
    post,
    path = "/projects/{project_id}/proposals/{proposal_id}/accept",
    tag = "proposals",
    params(("project_id" = Uuid, Path), ("proposal_id" = Uuid, Path)),
    request_body = AcceptProposalRequest,
    responses(
        (status = 200, body = ProposalResponse),
        (status = 400, description = "Nothing chosen, an unknown scenario, a missing revision, or scenarios without the graph of a new decision (INVALID_REQUEST)", body = ErrorBody),
        (status = 403, description = "A viewer (FORBIDDEN); authoring is off (MODULE_NOT_LICENSED, MODULE_OFF)", body = ErrorBody),
        (status = 404, description = "PROPOSAL_NOT_FOUND", body = ErrorBody),
        (status = 409, description = "Not ready (PROPOSAL_NOT_READY); saved since (DECISION_CONFLICT); the key was taken meanwhile (DECISION_KEY_TAKEN)", body = ErrorBody),
        (status = 422, description = "The graph is not a decision model (INVALID_DECISION)", body = ErrorBody),
    )
)]
pub async fn accept(
    State(state): State<AppState>,
    ProjectAccess(access): ProjectAccess,
    ProposalId(id): ProposalId,
    ApiJson(req): ApiJson<AcceptProposalRequest>,
) -> Result<Json<ProposalResponse>, ApiError> {
    model(&state)?;
    let record = state.proposals.get(&access, id).await?;
    if record.summary.status != Status::Ready {
        return Err(ApiError::ProposalNotReady(record.summary.status.as_str()));
    }
    let Some(drafted) = record.drafted else {
        return Err(ApiError::ProposalNotReady(Status::Failed.as_str()));
    };
    let mut scenarios: Vec<usize> = Vec::new();
    for index in req.scenarios {
        if index >= drafted.proposal.scenarios.len() {
            return Err(invalid(
                "scenarios",
                "One of the scenarios is not in the proposal.",
            ));
        }
        if !scenarios.contains(&index) {
            scenarios.push(index);
        }
    }
    if !req.graph && scenarios.is_empty() {
        return Err(invalid("graph", "Choose the graph, scenarios, or both."));
    }
    let key = record.summary.decision_key.clone();
    let existing = state
        .decisions
        .list(&access)
        .await?
        .into_iter()
        .find(|d| d.key == key);
    let decision_id = match (&existing, req.graph) {
        (Some(decision), true) => {
            let revision = req
                .revision
                .ok_or_else(|| invalid("revision", "Send the draft's revision to change it."))?;
            let saved = state
                .decisions
                .save_draft(
                    &access,
                    decision.id,
                    drafted.proposal.graph.clone(),
                    revision,
                )
                .await;
            conflict_or(&state, saved).await?;
            decision.id
        }
        (Some(decision), false) => decision.id,
        (None, true) => {
            state
                .decisions
                .create(&access, &key, Some(drafted.proposal.graph.clone()))
                .await?
                .summary
                .id
        }
        (None, false) => {
            return Err(invalid(
                "graph",
                "A new decision needs the proposed graph before its scenarios.",
            ))
        }
    };
    if !scenarios.is_empty() {
        let mut taken_names: HashSet<String> = state
            .decisions
            .scenarios(
                &access,
                Some(decision_id),
                PageRequest {
                    limit: 1000,
                    offset: 0,
                },
            )
            .await?
            .items
            .into_iter()
            .map(|s| s.name.to_lowercase())
            .collect();
        for index in &scenarios {
            let proposed = &drafted.proposal.scenarios[*index];
            let name = unique(&proposed.name, &taken_names);
            taken_names.insert(name.to_lowercase());
            state
                .decisions
                .create_scenario(
                    &access,
                    decision_id,
                    ScenarioFields {
                        name,
                        input: proposed.input.clone(),
                        expected: proposed.expected.clone(),
                        match_mode: Match::Partial,
                    },
                )
                .await?;
        }
    }
    state
        .proposals
        .decide(
            &access,
            id,
            Some(Taken {
                graph: req.graph,
                scenarios,
            }),
            Some(decision_id),
        )
        .await?;
    let record = state.proposals.get(&access, id).await?;
    Ok(Json(full(&state, record).await?))
}

/// Discards a ready proposal (editors); nothing in the decision changes. Audited.
#[utoipa::path(
    post,
    path = "/projects/{project_id}/proposals/{proposal_id}/discard",
    tag = "proposals",
    params(("project_id" = Uuid, Path), ("proposal_id" = Uuid, Path)),
    responses(
        (status = 200, body = ProposalResponse),
        (status = 403, description = "A viewer (FORBIDDEN); authoring is off (MODULE_NOT_LICENSED, MODULE_OFF)", body = ErrorBody),
        (status = 404, description = "PROPOSAL_NOT_FOUND", body = ErrorBody),
        (status = 409, description = "Not ready (PROPOSAL_NOT_READY)", body = ErrorBody),
    )
)]
pub async fn discard(
    State(state): State<AppState>,
    ProjectAccess(access): ProjectAccess,
    ProposalId(id): ProposalId,
) -> Result<Json<ProposalResponse>, ApiError> {
    model(&state)?;
    state.proposals.decide(&access, id, None, None).await?;
    let record = state.proposals.get(&access, id).await?;
    Ok(Json(full(&state, record).await?))
}

fn invalid(field: &'static str, message: &str) -> ApiError {
    ApiError::InvalidField {
        field,
        message: message.to_owned(),
    }
}

/// `name`, or `name (2)`, `name (3)`… when a scenario of the decision already has it.
fn unique(name: &str, taken: &HashSet<String>) -> String {
    let name: String = name
        .trim()
        .chars()
        .take(donka_decision::MAX_SCENARIO_NAME_CHARS - 5)
        .collect();
    let name = if name.is_empty() {
        "Proposed scenario".to_owned()
    } else {
        name
    };
    if !taken.contains(&name.to_lowercase()) {
        return name;
    }
    (2..)
        .map(|n| format!("{name} ({n})"))
        .find(|candidate| !taken.contains(&candidate.to_lowercase()))
        .unwrap_or(name)
}
