//! The proposals the assistant drafts (DNK-111, ADR-013): requested by an editor, drafted in the
//! background, then accepted in whole or in part into a decision's draft, or discarded.
//!
//! Nothing reaches a draft until an editor accepts; the route applies what they took through the
//! decisions' own service, then [`Proposals::decide`] records it. The request, the proposal and
//! its checks are sealed together, since they quote the library's documents.

use crate::proposal::{Checks, Drafted, Proposal};
use chrono::{DateTime, Utc};
use donka_audit::{Action, Event};
use donka_db::PgPool;
use donka_project::{authorize_change, Access, ProjectError, Role};
use donka_shared::cipher::{Cipher, CipherError, Sealed};
use donka_shared::clock::Clock;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::Arc;
use uuid::Uuid;

/// The longest request an editor writes.
pub const MAX_REQUEST_CHARS: usize = 4000;
/// The most documents one proposal is drafted from.
pub const MAX_DOCUMENTS: usize = 10;

#[derive(Debug, thiserror::Error)]
pub enum ProposalsError {
    #[error(transparent)]
    Project(#[from] ProjectError),
    #[error("a request is 1 to {MAX_REQUEST_CHARS} characters")]
    InvalidRequest,
    #[error("choose 1 to {MAX_DOCUMENTS} documents")]
    InvalidDocuments,
    #[error("proposal not found")]
    NotFound,
    /// Only a ready proposal is accepted or discarded.
    #[error("the proposal is {0}")]
    NotReady(Status),
    #[error("the proposal could not be sealed or opened")]
    Cipher(#[from] CipherError),
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Drafting,
    Ready,
    Failed,
    Accepted,
    Discarded,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Drafting => "drafting",
            Self::Ready => "ready",
            Self::Failed => "failed",
            Self::Accepted => "accepted",
            Self::Discarded => "discarded",
        }
    }

    fn parse(text: &str) -> Self {
        match text {
            "ready" => Self::Ready,
            "failed" => Self::Failed,
            "accepted" => Self::Accepted,
            "discarded" => Self::Discarded,
            _ => Self::Drafting,
        }
    }
}

impl std::fmt::Display for Status {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A document version a proposal was drafted from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DocumentRef {
    pub id: Uuid,
    pub name: String,
    pub version: i32,
}

/// What an editor took from a proposal.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Taken {
    /// The graph, its input contract included.
    pub graph: bool,
    /// The proposed scenarios kept, by their place in the proposal.
    pub scenarios: Vec<usize>,
}

/// A proposal in a list.
#[derive(Debug, Clone)]
pub struct ProposalSummary {
    pub id: Uuid,
    pub decision_key: String,
    pub decision_id: Option<Uuid>,
    pub status: Status,
    pub requested_by: Uuid,
    pub requested_at: DateTime<Utc>,
    pub documents: Vec<DocumentRef>,
    pub model: Option<String>,
    pub attempts: i32,
    /// Whether its checks passed, once drafted.
    pub passed: Option<bool>,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub seconds: f64,
    pub error: Option<String>,
    pub taken: Option<Taken>,
    pub decided_by: Option<Uuid>,
    pub decided_at: Option<DateTime<Utc>>,
}

/// A proposal with what it holds.
#[derive(Debug, Clone)]
pub struct ProposalRecord {
    pub summary: ProposalSummary,
    pub request: String,
    /// Absent while drafting or when drafting failed.
    pub drafted: Option<Body>,
}

/// The sealed part of a drafted proposal.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Body {
    pub proposal: Proposal,
    pub checks: Checks,
    pub first_checks: Checks,
    /// Each section the model was given, by reference (`document#section`), with its heading.
    #[serde(default)]
    pub citations: BTreeMap<String, String>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Payload {
    request: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    drafted: Option<Body>,
}

#[derive(sqlx::FromRow)]
struct Row {
    id: Uuid,
    decision_key: String,
    decision_id: Option<Uuid>,
    status: String,
    requested_by: Uuid,
    requested_at: DateTime<Utc>,
    documents: Value,
    model: Option<String>,
    attempts: i32,
    passed: Option<bool>,
    input_tokens: i64,
    output_tokens: i64,
    seconds: f64,
    error: Option<String>,
    accepted: Option<Value>,
    decided_by: Option<Uuid>,
    decided_at: Option<DateTime<Utc>>,
}

impl From<Row> for ProposalSummary {
    fn from(row: Row) -> Self {
        Self {
            id: row.id,
            decision_key: row.decision_key,
            decision_id: row.decision_id,
            status: Status::parse(&row.status),
            requested_by: row.requested_by,
            requested_at: row.requested_at,
            documents: serde_json::from_value(row.documents).unwrap_or_default(),
            model: row.model,
            attempts: row.attempts,
            passed: row.passed,
            input_tokens: row.input_tokens,
            output_tokens: row.output_tokens,
            seconds: row.seconds,
            error: row.error,
            taken: row.accepted.and_then(|v| serde_json::from_value(v).ok()),
            decided_by: row.decided_by,
            decided_at: row.decided_at,
        }
    }
}

const COLUMNS: &str = "id, decision_key, decision_id, status, requested_by, requested_at, documents, \
     model, attempts, passed, input_tokens, output_tokens, seconds, error, accepted, decided_by, decided_at";

#[derive(Clone)]
pub struct Proposals {
    pool: PgPool,
    clock: Arc<dyn Clock>,
    cipher: Arc<Cipher>,
}

impl Proposals {
    pub fn new(pool: PgPool, clock: Arc<dyn Clock>, cipher: Arc<Cipher>) -> Self {
        Self {
            pool,
            clock,
            cipher,
        }
    }

    /// Records a request to draft (editors): the proposal starts as drafting. Audited, with the
    /// document versions it reads, since they leave Studio for the model, and the reading it is
    /// drafted with (DNK-122).
    #[allow(clippy::too_many_arguments)]
    pub async fn request(
        &self,
        access: &Access,
        decision_key: &str,
        decision_id: Option<Uuid>,
        request: &str,
        documents: &[DocumentRef],
        model: &str,
        reading_id: Option<Uuid>,
    ) -> Result<Uuid, ProposalsError> {
        let request = request.trim();
        if request.is_empty() || request.chars().count() > MAX_REQUEST_CHARS {
            return Err(ProposalsError::InvalidRequest);
        }
        if documents.is_empty() || documents.len() > MAX_DOCUMENTS {
            return Err(ProposalsError::InvalidDocuments);
        }
        let id = Uuid::new_v4();
        let now = self.clock.now();
        let sealed = self.seal(
            id,
            &Payload {
                request: request.to_owned(),
                drafted: None,
            },
        )?;
        let mut tx = self.pool.begin().await?;
        authorize_change(&mut tx, access, Role::Editor).await?;
        sqlx::query(
            "INSERT INTO authoring_proposals (id, project_id, decision_key, decision_id, status, \
             documents, requested_by, requested_at, model, key_id, nonce, payload, reading_id) \
             VALUES ($1, $2, $3, $4, 'drafting', $5, $6, $7, $8, $9, $10, $11, $12)",
        )
        .bind(id)
        .bind(access.project_id())
        .bind(decision_key)
        .bind(decision_id)
        .bind(json!(documents))
        .bind(access.user_id())
        .bind(now)
        .bind(model)
        .bind(&sealed.key_id)
        .bind(&sealed.nonce)
        .bind(&sealed.ciphertext)
        .bind(reading_id)
        .execute(&mut *tx)
        .await?;
        donka_audit::record(
            &mut tx,
            Event::new(now, Some(access.user_id()), Action::ProposalRequested)
                .in_project(access.project_id())
                .with_details(json!({
                    "proposalId": id,
                    "decisionKey": decision_key,
                    "documents": documents,
                    "model": model,
                    "readingId": reading_id,
                })),
        )
        .await?;
        tx.commit().await?;
        Ok(id)
    }

    /// Stores what drafting gave: the proposal and its checks, or why there is none.
    pub async fn finish(
        &self,
        id: Uuid,
        outcome: Result<Drafted, String>,
        citations: BTreeMap<String, String>,
    ) -> Result<(), ProposalsError> {
        let mut tx = self.pool.begin().await?;
        let stored: Option<StoredPayload> = sqlx::query_as(
            "SELECT key_id, nonce, payload FROM authoring_proposals \
             WHERE id = $1 AND status = 'drafting' FOR UPDATE",
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(stored) = stored else {
            return Ok(());
        };
        let mut payload = self.open(id, stored)?;
        match outcome {
            Ok(drafted) => {
                let passed = drafted.checks.passed() && drafted.checks.unknown_sources.is_empty();
                payload.drafted = Some(Body {
                    proposal: drafted.proposal,
                    checks: drafted.checks,
                    first_checks: drafted.first_checks,
                    citations,
                });
                let sealed = self.seal(id, &payload)?;
                sqlx::query(
                    "UPDATE authoring_proposals SET status = 'ready', model = $2, attempts = $3, \
                     passed = $4, input_tokens = $5, output_tokens = $6, seconds = $7, \
                     key_id = $8, nonce = $9, payload = $10 WHERE id = $1",
                )
                .bind(id)
                .bind(&drafted.model)
                .bind(i32::try_from(drafted.attempts).unwrap_or(i32::MAX))
                .bind(passed)
                .bind(i64::try_from(drafted.tokens.input).unwrap_or(i64::MAX))
                .bind(i64::try_from(drafted.tokens.output).unwrap_or(i64::MAX))
                .bind(drafted.elapsed.as_secs_f64())
                .bind(&sealed.key_id)
                .bind(&sealed.nonce)
                .bind(&sealed.ciphertext)
                .execute(&mut *tx)
                .await?;
            }
            Err(error) => {
                sqlx::query(
                    "UPDATE authoring_proposals SET status = 'failed', error = $2 WHERE id = $1",
                )
                .bind(id)
                .bind(error.chars().take(1000).collect::<String>())
                .execute(&mut *tx)
                .await?;
            }
        }
        tx.commit().await?;
        Ok(())
    }

    /// Proposals left drafting when Studio stopped are marked failed; it returns how many.
    pub async fn interrupted(&self) -> Result<u64, ProposalsError> {
        Ok(sqlx::query(
            "UPDATE authoring_proposals SET status = 'failed', \
             error = 'Studio restarted while drafting; ask again' WHERE status = 'drafting'",
        )
        .execute(&self.pool)
        .await?
        .rows_affected())
    }

    /// The project's proposals, newest first, or one decision key's (any member).
    pub async fn list(
        &self,
        access: &Access,
        decision_key: Option<&str>,
    ) -> Result<Vec<ProposalSummary>, ProposalsError> {
        let rows: Vec<Row> = sqlx::query_as(sql(format!(
            "SELECT {COLUMNS} FROM authoring_proposals WHERE project_id = $1 \
             AND ($2::text IS NULL OR decision_key = $2) ORDER BY requested_at DESC, id LIMIT 100"
        )))
        .bind(access.project_id())
        .bind(decision_key)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(Into::into).collect())
    }

    /// One proposal with its request, and once drafted its proposal and checks (any member).
    pub async fn get(&self, access: &Access, id: Uuid) -> Result<ProposalRecord, ProposalsError> {
        let (row, stored) = self.fetch(&self.pool, access, id).await?;
        let payload = self.open(id, stored)?;
        Ok(ProposalRecord {
            summary: row.into(),
            request: payload.request,
            drafted: payload.drafted,
        })
    }

    /// Records an editor's decision on a ready proposal: what they took (`Some`, applied to the
    /// draft beforehand) or a discard (`None`). Audited, with the checks and the sources of what
    /// was taken.
    pub async fn decide(
        &self,
        access: &Access,
        id: Uuid,
        taken: Option<Taken>,
        decision_id: Option<Uuid>,
    ) -> Result<ProposalSummary, ProposalsError> {
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        authorize_change(&mut tx, access, Role::Editor).await?;
        let (row, stored) = self.fetch(&mut *tx, access, id).await?;
        let status = Status::parse(&row.status);
        if status != Status::Ready {
            return Err(ProposalsError::NotReady(status));
        }
        let payload = self.open(id, stored)?;
        let (new_status, action) = match &taken {
            Some(_) => (Status::Accepted, Action::ProposalAccepted),
            None => (Status::Discarded, Action::ProposalDiscarded),
        };
        let mut details = json!({
            "proposalId": id,
            "decisionKey": row.decision_key,
        });
        if let (Some(taken), Some(body)) = (&taken, &payload.drafted) {
            let scenarios: Vec<&str> = taken
                .scenarios
                .iter()
                .filter_map(|i| body.proposal.scenarios.get(*i))
                .map(|s| s.name.as_str())
                .collect();
            let sources: Vec<&String> = if taken.graph {
                body.proposal
                    .changes
                    .iter()
                    .flat_map(|c| &c.sources)
                    .collect()
            } else {
                Vec::new()
            };
            details["decisionId"] = json!(decision_id);
            details["graph"] = json!(taken.graph);
            details["scenarios"] = json!(scenarios);
            details["sources"] = json!(sources);
            details["assumptions"] = json!(if taken.graph {
                body.checks.assumptions.clone()
            } else {
                Vec::new()
            });
            details["checksPassed"] = json!(row.passed);
        }
        sqlx::query(
            "UPDATE authoring_proposals SET status = $2, accepted = $3, decided_by = $4, \
             decided_at = $5, decision_id = coalesce($6, decision_id) WHERE id = $1",
        )
        .bind(id)
        .bind(new_status.as_str())
        .bind(taken.as_ref().map(|t| json!(t)))
        .bind(access.user_id())
        .bind(now)
        .bind(decision_id)
        .execute(&mut *tx)
        .await?;
        donka_audit::record(
            &mut tx,
            Event::new(now, Some(access.user_id()), action)
                .in_project(access.project_id())
                .with_details(details),
        )
        .await?;
        let (row, _) = self.fetch(&mut *tx, access, id).await?;
        tx.commit().await?;
        Ok(row.into())
    }

    async fn fetch<'e, E>(
        &self,
        executor: E,
        access: &Access,
        id: Uuid,
    ) -> Result<(Row, StoredPayload), ProposalsError>
    where
        E: sqlx::PgExecutor<'e>,
    {
        let found: Option<RowWithPayload> = sqlx::query_as(sql(format!(
            "SELECT {COLUMNS}, key_id, nonce, payload FROM authoring_proposals \
             WHERE project_id = $1 AND id = $2"
        )))
        .bind(access.project_id())
        .bind(id)
        .fetch_optional(executor)
        .await?;
        let found = found.ok_or(ProposalsError::NotFound)?;
        Ok((found.row, found.stored))
    }

    fn seal(&self, id: Uuid, payload: &Payload) -> Result<Sealed, ProposalsError> {
        let bytes = serde_json::to_vec(payload).map_err(|_| CipherError::Corrupt)?;
        Ok(self.cipher.seal(id, &bytes)?)
    }

    fn open(&self, id: Uuid, stored: StoredPayload) -> Result<Payload, ProposalsError> {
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
