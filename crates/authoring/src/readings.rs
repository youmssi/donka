//! Readings of documents, section by section (DNK-122, ADR-015): requested by an editor, read
//! in the background with their progress kept, then corrected and confirmed by an editor. The
//! confirmed data become the input contract a proposal is drafted with.
//!
//! What each section gave and the data quote the library's documents, so they are sealed
//! together; the state, the documents' names and the counts are in clear.
//!
//! A confirmed reading also keeps its latest plan (DNK-123): its rules grouped into decisions,
//! each drafted alone into a proposal, and the coverage report. The plan's findings are sealed
//! with the rest; its state and counts are in clear.

use crate::decisions::{Coverage, DraftScore, Finding, Grouping, PlannedDecision};
use crate::proposals::{DocumentRef, MAX_DOCUMENTS};
use crate::reading::{
    check_fields, contract, Agreed, DataField, FieldsError, Progress, Reading, SectionRead,
};
use chrono::{DateTime, Utc};
use donka_audit::{Action, Event};
use donka_db::PgPool;
use donka_project::{authorize_change, Access, ProjectError, Role};
use donka_shared::cipher::{Cipher, CipherError, Sealed};
use donka_shared::clock::Clock;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::Arc;
use uuid::Uuid;

#[derive(Debug, thiserror::Error)]
pub enum ReadingsError {
    #[error(transparent)]
    Project(#[from] ProjectError),
    #[error("choose 1 to {MAX_DOCUMENTS} documents")]
    InvalidDocuments,
    #[error(transparent)]
    InvalidFields(#[from] FieldsError),
    #[error("reading not found")]
    NotFound,
    /// Only a read (or confirmed) reading is confirmed, and only a confirmed one drafts.
    #[error("the reading is {0}")]
    NotReady(Status),
    /// A plan is being drafted from it: the data are not changed, nor another plan asked, meanwhile.
    #[error("a plan is being drafted from the reading")]
    Planning,
    #[error("the plan's request is empty or too long")]
    InvalidRequest,
    #[error("the reading could not be sealed or opened")]
    Cipher(#[from] CipherError),
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Reading,
    Ready,
    Failed,
    Confirmed,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Reading => "reading",
            Self::Ready => "ready",
            Self::Failed => "failed",
            Self::Confirmed => "confirmed",
        }
    }

    fn parse(text: &str) -> Self {
        match text {
            "ready" => Self::Ready,
            "failed" => Self::Failed,
            "confirmed" => Self::Confirmed,
            _ => Self::Reading,
        }
    }
}

impl std::fmt::Display for Status {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A reading in a list, and how far it has gone.
#[derive(Debug, Clone)]
pub struct ReadingSummary {
    pub id: Uuid,
    pub status: Status,
    pub documents: Vec<DocumentRef>,
    pub requested_by: Uuid,
    pub requested_at: DateTime<Utc>,
    pub model: Option<String>,
    pub sections_total: i32,
    pub sections_read: i32,
    pub rules: i32,
    pub fields: i32,
    pub calls: i32,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub seconds: f64,
    pub error: Option<String>,
    pub confirmed_by: Option<Uuid>,
    pub confirmed_at: Option<DateTime<Utc>>,
    /// The latest plan's state, when one was asked (DNK-123).
    pub plan: Option<PlanSummary>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlanStatus {
    Drafting,
    Ready,
    Failed,
}

impl PlanStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Drafting => "drafting",
            Self::Ready => "ready",
            Self::Failed => "failed",
        }
    }

    fn parse(text: &str) -> Self {
        match text {
            "ready" => Self::Ready,
            "failed" => Self::Failed,
            _ => Self::Drafting,
        }
    }
}

/// How far a plan has gone.
#[derive(Debug, Clone)]
pub struct PlanSummary {
    pub status: PlanStatus,
    pub requested_by: Uuid,
    pub requested_at: DateTime<Utc>,
    pub drafts: i32,
    /// Decisions the rules were grouped into, once grouped.
    pub decisions: i32,
    /// Of those, drafted (or failed) so far.
    pub drafted: i32,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub seconds: f64,
    pub error: Option<String>,
}

/// A decision of a plan, once drafted: its kept draft is the proposal `proposal_id`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedOutcome {
    #[serde(flatten)]
    pub planned: PlannedDecision,
    #[serde(default)]
    pub proposal_id: Option<Uuid>,
    #[serde(default)]
    pub scores: Vec<DraftScore>,
    #[serde(default)]
    pub kept: usize,
    #[serde(default)]
    pub findings: Vec<Finding>,
    /// Why it could not be drafted.
    #[serde(default)]
    pub error: Option<String>,
}

/// What a plan found.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanOutcome {
    pub grouping: Grouping,
    pub decisions: Vec<PlannedOutcome>,
    pub coverage: Coverage,
}

/// The sealed part of a plan: what was asked and, once drafted, what it found.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredPlan {
    pub request: String,
    pub base_key: String,
    #[serde(default)]
    pub outcome: Option<PlanOutcome>,
}

/// What a plan is asked with, once checked.
#[derive(Debug, Clone)]
pub struct PlanStart {
    pub sections: Vec<SectionRead>,
    pub contract: Value,
    pub documents: Vec<DocumentRef>,
}

/// The sealed part: what each section gave, the data merged, and once confirmed what an editor
/// confirmed and the contract it makes.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    pub sections: Vec<SectionRead>,
    pub data: Vec<DataField>,
    #[serde(default)]
    pub confirmed: Option<Vec<DataField>>,
    #[serde(default)]
    pub contract: Option<Value>,
    /// The latest plan (DNK-123).
    #[serde(default)]
    pub plan: Option<StoredPlan>,
}

impl Found {
    /// What a proposal is drafted with, once confirmed.
    pub fn agreed(&self) -> Option<Agreed> {
        self.contract.clone().map(|contract| Agreed {
            contract,
            rules: self.sections.iter().flat_map(|s| s.rules.clone()).collect(),
        })
    }
}

/// A reading with what it found (absent while reading or when it failed).
#[derive(Debug, Clone)]
pub struct ReadingRecord {
    pub summary: ReadingSummary,
    pub found: Option<Found>,
}

#[derive(sqlx::FromRow)]
struct Row {
    id: Uuid,
    status: String,
    documents: Value,
    requested_by: Uuid,
    requested_at: DateTime<Utc>,
    model: Option<String>,
    sections_total: i32,
    sections_read: i32,
    rules: i32,
    fields: i32,
    calls: i32,
    input_tokens: i64,
    output_tokens: i64,
    seconds: f64,
    error: Option<String>,
    confirmed_by: Option<Uuid>,
    confirmed_at: Option<DateTime<Utc>>,
    plan_status: Option<String>,
    plan_requested_by: Option<Uuid>,
    plan_requested_at: Option<DateTime<Utc>>,
    plan_drafts: i32,
    plan_decisions: i32,
    plan_drafted: i32,
    plan_input_tokens: i64,
    plan_output_tokens: i64,
    plan_seconds: f64,
    plan_error: Option<String>,
}

impl From<Row> for ReadingSummary {
    fn from(row: Row) -> Self {
        Self {
            id: row.id,
            status: Status::parse(&row.status),
            documents: serde_json::from_value(row.documents).unwrap_or_default(),
            requested_by: row.requested_by,
            requested_at: row.requested_at,
            model: row.model,
            sections_total: row.sections_total,
            sections_read: row.sections_read,
            rules: row.rules,
            fields: row.fields,
            calls: row.calls,
            input_tokens: row.input_tokens,
            output_tokens: row.output_tokens,
            seconds: row.seconds,
            error: row.error,
            confirmed_by: row.confirmed_by,
            confirmed_at: row.confirmed_at,
            plan: match (
                row.plan_status,
                row.plan_requested_by,
                row.plan_requested_at,
            ) {
                (Some(status), Some(requested_by), Some(requested_at)) => Some(PlanSummary {
                    status: PlanStatus::parse(&status),
                    requested_by,
                    requested_at,
                    drafts: row.plan_drafts,
                    decisions: row.plan_decisions,
                    drafted: row.plan_drafted,
                    input_tokens: row.plan_input_tokens,
                    output_tokens: row.plan_output_tokens,
                    seconds: row.plan_seconds,
                    error: row.plan_error,
                }),
                _ => None,
            },
        }
    }
}

const COLUMNS: &str = "id, status, documents, requested_by, requested_at, model, sections_total, \
     sections_read, rules, fields, calls, input_tokens, output_tokens, seconds, error, \
     confirmed_by, confirmed_at, plan_status, plan_requested_by, plan_requested_at, plan_drafts, \
     plan_decisions, plan_drafted, plan_input_tokens, plan_output_tokens, plan_seconds, plan_error";

fn count(n: impl TryInto<i32>) -> i32 {
    n.try_into().unwrap_or(i32::MAX)
}

fn tokens_of(n: u64) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

#[derive(Clone)]
pub struct Readings {
    pool: PgPool,
    clock: Arc<dyn Clock>,
    cipher: Arc<Cipher>,
}

impl Readings {
    pub fn new(pool: PgPool, clock: Arc<dyn Clock>, cipher: Arc<Cipher>) -> Self {
        Self {
            pool,
            clock,
            cipher,
        }
    }

    /// Records a request to read (editors): the reading starts. Audited, with the document
    /// versions it reads, since they leave Studio for the model.
    pub async fn request(
        &self,
        access: &Access,
        documents: &[DocumentRef],
        sections: usize,
        model: &str,
    ) -> Result<Uuid, ReadingsError> {
        if documents.is_empty() || documents.len() > MAX_DOCUMENTS {
            return Err(ReadingsError::InvalidDocuments);
        }
        let id = Uuid::new_v4();
        let now = self.clock.now();
        let sealed = self.seal(id, &Found::default())?;
        let mut tx = self.pool.begin().await?;
        authorize_change(&mut tx, access, Role::Editor).await?;
        sqlx::query(
            "INSERT INTO authoring_readings (id, project_id, status, documents, requested_by, \
             requested_at, model, sections_total, key_id, nonce, payload) \
             VALUES ($1, $2, 'reading', $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(id)
        .bind(access.project_id())
        .bind(json!(documents))
        .bind(access.user_id())
        .bind(now)
        .bind(model)
        .bind(count(sections))
        .bind(&sealed.key_id)
        .bind(&sealed.nonce)
        .bind(&sealed.ciphertext)
        .execute(&mut *tx)
        .await?;
        donka_audit::record(
            &mut tx,
            Event::new(now, Some(access.user_id()), Action::ReadingRequested)
                .in_project(access.project_id())
                .with_details(json!({
                    "readingId": id,
                    "documents": documents,
                    "sections": sections,
                    "model": model,
                })),
        )
        .await?;
        tx.commit().await?;
        Ok(id)
    }

    /// Keeps how far a reading has gone, for the people watching it.
    pub async fn progress(&self, id: Uuid, progress: Progress) -> Result<(), ReadingsError> {
        sqlx::query(
            "UPDATE authoring_readings SET sections_read = $2, calls = $3, input_tokens = $4, \
             output_tokens = $5 WHERE id = $1 AND status = 'reading'",
        )
        .bind(id)
        .bind(count(progress.read))
        .bind(count(progress.calls))
        .bind(tokens_of(progress.tokens.input))
        .bind(tokens_of(progress.tokens.output))
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Stores what the reading found, or why it stopped.
    pub async fn finish(
        &self,
        id: Uuid,
        outcome: Result<Reading, String>,
    ) -> Result<(), ReadingsError> {
        match outcome {
            Ok(reading) => {
                let found = Found {
                    sections: reading.sections.clone(),
                    data: reading.data.clone(),
                    confirmed: None,
                    contract: None,
                    plan: None,
                };
                let sealed = self.seal(id, &found)?;
                sqlx::query(
                    "UPDATE authoring_readings SET status = 'ready', model = $2, sections_read = $3, \
                     rules = $4, fields = $5, calls = $6, input_tokens = $7, output_tokens = $8, \
                     seconds = $9, key_id = $10, nonce = $11, payload = $12 \
                     WHERE id = $1 AND status = 'reading'",
                )
                .bind(id)
                .bind(&reading.model)
                .bind(count(reading.sections.len()))
                .bind(count(reading.rules().count()))
                .bind(count(reading.data.len()))
                .bind(count(reading.calls))
                .bind(tokens_of(reading.tokens.input))
                .bind(tokens_of(reading.tokens.output))
                .bind(reading.elapsed.as_secs_f64())
                .bind(&sealed.key_id)
                .bind(&sealed.nonce)
                .bind(&sealed.ciphertext)
                .execute(&self.pool)
                .await?;
            }
            Err(error) => {
                sqlx::query(
                    "UPDATE authoring_readings SET status = 'failed', error = $2 \
                     WHERE id = $1 AND status = 'reading'",
                )
                .bind(id)
                .bind(error.chars().take(1000).collect::<String>())
                .execute(&self.pool)
                .await?;
            }
        }
        Ok(())
    }

    /// Readings and plans left running when Studio stopped are marked failed; it returns how
    /// many.
    pub async fn interrupted(&self) -> Result<u64, ReadingsError> {
        let readings = sqlx::query(
            "UPDATE authoring_readings SET status = 'failed', \
             error = 'Studio restarted while reading; read again' WHERE status = 'reading'",
        )
        .execute(&self.pool)
        .await?
        .rows_affected();
        let plans = sqlx::query(
            "UPDATE authoring_readings SET plan_status = 'failed', \
             plan_error = 'Studio restarted while drafting; ask again' \
             WHERE plan_status = 'drafting'",
        )
        .execute(&self.pool)
        .await?
        .rows_affected();
        Ok(readings + plans)
    }

    /// Records a request for a plan (editors, DNK-123): only from a confirmed reading, and not
    /// while another is drafting. It replaces the reading's last plan. Audited, with the
    /// documents, since they leave Studio for the model.
    pub async fn request_plan(
        &self,
        access: &Access,
        id: Uuid,
        request: &str,
        base_key: &str,
        drafts: u32,
        model: &str,
    ) -> Result<PlanStart, ReadingsError> {
        let request = request.trim();
        if request.is_empty() || request.chars().count() > crate::proposals::MAX_REQUEST_CHARS {
            return Err(ReadingsError::InvalidRequest);
        }
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        authorize_change(&mut tx, access, Role::Editor).await?;
        let (row, stored) = self.fetch_locked(&mut tx, access, id).await?;
        let status = Status::parse(&row.status);
        if status != Status::Confirmed {
            return Err(ReadingsError::NotReady(status));
        }
        if row.plan_status.as_deref() == Some("drafting") {
            return Err(ReadingsError::Planning);
        }
        let summary: ReadingSummary = row.into();
        let mut found = self.open(id, stored)?;
        let contract = found
            .contract
            .clone()
            .ok_or(ReadingsError::NotReady(Status::Ready))?;
        found.plan = Some(StoredPlan {
            request: request.to_owned(),
            base_key: base_key.to_owned(),
            outcome: None,
        });
        let sealed = self.seal(id, &found)?;
        sqlx::query(
            "UPDATE authoring_readings SET plan_status = 'drafting', plan_requested_by = $2, \
             plan_requested_at = $3, plan_drafts = $4, plan_decisions = 0, plan_drafted = 0, \
             plan_input_tokens = 0, plan_output_tokens = 0, plan_seconds = 0, plan_error = NULL, \
             key_id = $5, nonce = $6, payload = $7 WHERE id = $1",
        )
        .bind(id)
        .bind(access.user_id())
        .bind(now)
        .bind(count(drafts))
        .bind(&sealed.key_id)
        .bind(&sealed.nonce)
        .bind(&sealed.ciphertext)
        .execute(&mut *tx)
        .await?;
        donka_audit::record(
            &mut tx,
            Event::new(now, Some(access.user_id()), Action::ReadingPlanned)
                .in_project(access.project_id())
                .with_details(json!({
                    "readingId": id,
                    "decisionKey": base_key,
                    "documents": summary.documents,
                    "drafts": drafts,
                    "model": model,
                })),
        )
        .await?;
        tx.commit().await?;
        Ok(PlanStart {
            sections: found.sections,
            contract,
            documents: summary.documents,
        })
    }

    /// Keeps how far a plan has gone: decisions found, and drafted so far.
    pub async fn plan_progress(
        &self,
        id: Uuid,
        drafted: usize,
        decisions: usize,
    ) -> Result<(), ReadingsError> {
        sqlx::query(
            "UPDATE authoring_readings SET plan_drafted = $2, plan_decisions = $3 \
             WHERE id = $1 AND plan_status = 'drafting'",
        )
        .bind(id)
        .bind(count(drafted))
        .bind(count(decisions))
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Stores what the plan found, or why it stopped, with what it cost.
    pub async fn finish_plan(
        &self,
        id: Uuid,
        outcome: Result<PlanOutcome, String>,
        tokens: donka_model::Tokens,
        seconds: f64,
    ) -> Result<(), ReadingsError> {
        let mut tx = self.pool.begin().await?;
        let stored: Option<StoredPayload> = sqlx::query_as(
            "SELECT key_id, nonce, payload FROM authoring_readings \
             WHERE id = $1 AND plan_status = 'drafting' FOR UPDATE",
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(stored) = stored else {
            return Ok(());
        };
        match outcome {
            Ok(outcome) => {
                let mut found = self.open(id, stored)?;
                let decisions = outcome.decisions.len();
                if let Some(plan) = found.plan.as_mut() {
                    plan.outcome = Some(outcome);
                }
                let sealed = self.seal(id, &found)?;
                sqlx::query(
                    "UPDATE authoring_readings SET plan_status = 'ready', plan_decisions = $2, \
                     plan_drafted = $2, plan_input_tokens = $3, plan_output_tokens = $4, \
                     plan_seconds = $5, key_id = $6, nonce = $7, payload = $8 WHERE id = $1",
                )
                .bind(id)
                .bind(count(decisions))
                .bind(tokens_of(tokens.input))
                .bind(tokens_of(tokens.output))
                .bind(seconds)
                .bind(&sealed.key_id)
                .bind(&sealed.nonce)
                .bind(&sealed.ciphertext)
                .execute(&mut *tx)
                .await?;
            }
            Err(error) => {
                sqlx::query(
                    "UPDATE authoring_readings SET plan_status = 'failed', plan_error = $2, \
                     plan_input_tokens = $3, plan_output_tokens = $4, plan_seconds = $5 \
                     WHERE id = $1",
                )
                .bind(id)
                .bind(error.chars().take(1000).collect::<String>())
                .bind(tokens_of(tokens.input))
                .bind(tokens_of(tokens.output))
                .bind(seconds)
                .execute(&mut *tx)
                .await?;
            }
        }
        tx.commit().await?;
        Ok(())
    }

    /// The project's readings, newest first (any member).
    pub async fn list(&self, access: &Access) -> Result<Vec<ReadingSummary>, ReadingsError> {
        let rows: Vec<Row> = sqlx::query_as(sql(format!(
            "SELECT {COLUMNS} FROM authoring_readings WHERE project_id = $1 \
             ORDER BY requested_at DESC, id LIMIT 50"
        )))
        .bind(access.project_id())
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(Into::into).collect())
    }

    /// One reading and, once read, what it found (any member).
    pub async fn get(&self, access: &Access, id: Uuid) -> Result<ReadingRecord, ReadingsError> {
        let (row, stored) = self.fetch(&self.pool, access, id).await?;
        let summary: ReadingSummary = row.into();
        let found = match summary.status {
            Status::Ready | Status::Confirmed => Some(self.open(id, stored)?),
            Status::Reading | Status::Failed => None,
        };
        Ok(ReadingRecord { summary, found })
    }

    /// An editor confirms the data, as they corrected them: they become the input contract.
    /// Confirming again replaces it. Audited, with the field names and the sections they come
    /// from.
    pub async fn confirm(
        &self,
        access: &Access,
        id: Uuid,
        fields: Vec<DataField>,
    ) -> Result<ReadingRecord, ReadingsError> {
        check_fields(&fields)?;
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        authorize_change(&mut tx, access, Role::Editor).await?;
        let (row, stored) = self.fetch(&mut *tx, access, id).await?;
        let status = Status::parse(&row.status);
        if !matches!(status, Status::Ready | Status::Confirmed) {
            return Err(ReadingsError::NotReady(status));
        }
        if row.plan_status.as_deref() == Some("drafting") {
            return Err(ReadingsError::Planning);
        }
        let mut found = self.open(id, stored)?;
        let names: Vec<&str> = fields.iter().map(|f| f.name.as_str()).collect();
        let details = json!({
            "readingId": id,
            "fields": names,
            "sections": fields.iter().map(|f| f.sections.clone()).collect::<Vec<_>>(),
        });
        found.contract = Some(contract(&fields));
        found.confirmed = Some(fields);
        let sealed = self.seal(id, &found)?;
        sqlx::query(
            "UPDATE authoring_readings SET status = 'confirmed', confirmed_by = $2, \
             confirmed_at = $3, key_id = $4, nonce = $5, payload = $6 WHERE id = $1",
        )
        .bind(id)
        .bind(access.user_id())
        .bind(now)
        .bind(&sealed.key_id)
        .bind(&sealed.nonce)
        .bind(&sealed.ciphertext)
        .execute(&mut *tx)
        .await?;
        donka_audit::record(
            &mut tx,
            Event::new(now, Some(access.user_id()), Action::ReadingConfirmed)
                .in_project(access.project_id())
                .with_details(details),
        )
        .await?;
        let (row, _) = self.fetch(&mut *tx, access, id).await?;
        tx.commit().await?;
        Ok(ReadingRecord {
            summary: row.into(),
            found: Some(found),
        })
    }

    /// What a confirmed reading gives a proposal: the contract and the rules found.
    pub async fn agreed(&self, access: &Access, id: Uuid) -> Result<Agreed, ReadingsError> {
        let record = self.get(access, id).await?;
        if record.summary.status != Status::Confirmed {
            return Err(ReadingsError::NotReady(record.summary.status));
        }
        record
            .found
            .and_then(|found| found.agreed())
            .ok_or(ReadingsError::NotReady(Status::Ready))
    }

    async fn fetch<'e, E>(
        &self,
        executor: E,
        access: &Access,
        id: Uuid,
    ) -> Result<(Row, StoredPayload), ReadingsError>
    where
        E: sqlx::PgExecutor<'e>,
    {
        let found: Option<RowWithPayload> = sqlx::query_as(sql(format!(
            "SELECT {COLUMNS}, key_id, nonce, payload FROM authoring_readings \
             WHERE project_id = $1 AND id = $2"
        )))
        .bind(access.project_id())
        .bind(id)
        .fetch_optional(executor)
        .await?;
        let found = found.ok_or(ReadingsError::NotFound)?;
        Ok((found.row, found.stored))
    }

    async fn fetch_locked(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        access: &Access,
        id: Uuid,
    ) -> Result<(Row, StoredPayload), ReadingsError> {
        let found: Option<RowWithPayload> = sqlx::query_as(sql(format!(
            "SELECT {COLUMNS}, key_id, nonce, payload FROM authoring_readings \
             WHERE project_id = $1 AND id = $2 FOR UPDATE"
        )))
        .bind(access.project_id())
        .bind(id)
        .fetch_optional(&mut **tx)
        .await?;
        let found = found.ok_or(ReadingsError::NotFound)?;
        Ok((found.row, found.stored))
    }

    fn seal(&self, id: Uuid, found: &Found) -> Result<Sealed, ReadingsError> {
        let bytes = serde_json::to_vec(found).map_err(|_| CipherError::Corrupt)?;
        Ok(self.cipher.seal(id, &bytes)?)
    }

    fn open(&self, id: Uuid, stored: StoredPayload) -> Result<Found, ReadingsError> {
        let plaintext = self.cipher.open(
            id,
            &Sealed {
                key_id: stored.key_id,
                nonce: stored.nonce,
                ciphertext: stored.payload,
            },
        )?;
        Ok(serde_json::from_slice(&plaintext).map_err(|_| CipherError::Corrupt)?)
    }
}

#[derive(sqlx::FromRow)]
struct StoredPayload {
    key_id: String,
    nonce: Vec<u8>,
    payload: Vec<u8>,
}

#[derive(sqlx::FromRow)]
struct RowWithPayload {
    #[sqlx(flatten)]
    row: Row,
    #[sqlx(flatten)]
    stored: StoredPayload,
}

/// The queries here are built from constants only.
fn sql(text: String) -> sqlx::AssertSqlSafe<String> {
    sqlx::AssertSqlSafe(text)
}
