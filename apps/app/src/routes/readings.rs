//! Documents read section by section before drafting (DNK-122, ADR-015): an editor starts a
//! reading, members follow it and read what each section gave, and an editor corrects and
//! confirms the data, which become the input contract a proposal is drafted with.

use crate::error::{ApiError, ErrorBody};
use crate::extract::{ApiJson, ProjectAccess, ReadingId};
use crate::routes::people::{emails, person, PersonRef};
use crate::routes::proposals::{chosen_documents, gather, model};
use crate::AppState;
use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use chrono::{DateTime, Utc};
use donka_authoring::reading::{self, DataField, SectionRead};
use donka_authoring::readings::{ReadingRecord, Status};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Deserialize, ToSchema)]
pub struct ReadingRequest {
    /// The library documents to read (their latest versions), 1 to 10.
    pub documents: Vec<Uuid>,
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
}

async fn response(state: &AppState, record: ReadingRecord) -> Result<ReadingResponse, ApiError> {
    let s = record.summary;
    let emails = emails(state, [Some(s.requested_by), s.confirmed_by]).await?;
    let found = record.found;
    Ok(response_with(&emails, s, found))
}

fn response_with(
    emails: &HashMap<Uuid, String>,
    s: donka_authoring::readings::ReadingSummary,
    found: Option<donka_authoring::readings::Found>,
) -> ReadingResponse {
    let (sections, data, confirmed, contract) = match found {
        Some(found) => (
            Some(found.sections.into_iter().map(Into::into).collect()),
            Some(found.data.into_iter().map(Into::into).collect()),
            found
                .confirmed
                .map(|fields| fields.into_iter().map(Into::into).collect()),
            found.contract,
        ),
        None => (None, None, None, None),
    };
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
        readings
            .iter()
            .flat_map(|r| [Some(r.requested_by), r.confirmed_by]),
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
