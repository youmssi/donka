//! Readings of documents, section by section (DNK-122, ADR-015): requested by an editor, read
//! in the background with their progress kept, then corrected and confirmed by an editor. The
//! confirmed data become the input contract a proposal is drafted with.
//!
//! What each section gave and the data quote the library's documents, so they are sealed
//! together; the state, the documents' names and the counts are in clear.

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
        }
    }
}

const COLUMNS: &str = "id, status, documents, requested_by, requested_at, model, sections_total, \
     sections_read, rules, fields, calls, input_tokens, output_tokens, seconds, error, \
     confirmed_by, confirmed_at";

fn count(n: impl TryInto<i32>) -> i32 {
    n.try_into().unwrap_or(i32::MAX)
}

fn tokens(n: u64) -> i64 {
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
        .bind(tokens(progress.tokens.input))
        .bind(tokens(progress.tokens.output))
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
                .bind(tokens(reading.tokens.input))
                .bind(tokens(reading.tokens.output))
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

    /// Readings left running when Studio stopped are marked failed; it returns how many.
    pub async fn interrupted(&self) -> Result<u64, ReadingsError> {
        Ok(sqlx::query(
            "UPDATE authoring_readings SET status = 'failed', \
             error = 'Studio restarted while reading; read again' WHERE status = 'reading'",
        )
        .execute(&self.pool)
        .await?
        .rows_affected())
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
