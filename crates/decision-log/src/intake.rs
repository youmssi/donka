//! Intake requests (DNK-93): what an applicant, or a branch agent with a client, answered in
//! Fieldkit, with the decision the Runtime made on it.
//!
//! fieldkit-server sends each request with a decision-log token of the environment whose
//! Runtime it calls ([`DecisionLog::authenticate`]). A request is stored only when its release
//! was published to that environment and holds its decision; the answers, the result, the
//! consent and the agent are encrypted like a record. A request sent twice (same reference) is
//! stored once. Members open a request; each opening is audited. The retention purge removes
//! requests with the records.

use crate::{DecisionLog, DecisionLogError, EnvironmentName, FeedToken};
use chrono::{DateTime, Utc};
use donka_audit::{Action, Event};
use donka_project::Access;
use donka_shared::cipher::{CipherError, Sealed};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

/// The longest reference and decision key a request may carry.
pub const MAX_INTAKE_TEXT_CHARS: usize = 200;
/// The most a request's answers, result, consent and agent may weigh together, as JSON.
pub const MAX_INTAKE_BYTES: usize = 256 * 1024;

/// Who filled the form: the applicant alone, or a branch agent with the client.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntakeMode {
    SelfService,
    Assisted,
}

impl IntakeMode {
    fn as_str(self) -> &'static str {
        match self {
            Self::SelfService => "self_service",
            Self::Assisted => "assisted",
        }
    }
}

#[derive(Debug, thiserror::Error)]
#[error("unknown intake mode {0}")]
pub struct UnknownMode(String);

impl TryFrom<String> for IntakeMode {
    type Error = UnknownMode;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        match value.as_str() {
            "self_service" => Ok(Self::SelfService),
            "assisted" => Ok(Self::Assisted),
            _ => Err(UnknownMode(value)),
        }
    }
}

/// What is encrypted with a request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IntakePayload {
    /// The answers, as the Runtime evaluated them.
    pub answers: Value,
    /// What the Runtime answered, when it answered.
    #[serde(default)]
    pub result: Option<Value>,
    /// The consent the applicant gave: when, and the text they read.
    #[serde(default)]
    pub consent: Option<Value>,
    /// The agent who filled the form with the client (assisted mode).
    #[serde(default)]
    pub agent: Option<Value>,
}

/// A request as fieldkit-server sends it.
#[derive(Debug, Clone)]
pub struct Submission {
    pub release_id: Uuid,
    pub decision_key: String,
    /// The decision record the Runtime made of the same evaluation.
    pub decision_id: Option<Uuid>,
    /// The code Fieldkit gave the applicant.
    pub reference: String,
    pub mode: IntakeMode,
    pub payload: IntakePayload,
}

/// Where a request was stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stored {
    pub id: Uuid,
    pub project_id: Uuid,
}

/// A request as a member opens it.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct IntakeSummary {
    pub id: Uuid,
    pub release_id: Uuid,
    #[sqlx(try_from = "String")]
    pub environment: EnvironmentName,
    pub decision_key: String,
    pub decision_id: Option<Uuid>,
    pub reference: String,
    #[sqlx(try_from = "String")]
    pub mode: IntakeMode,
    pub received_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct IntakeRequest {
    pub summary: IntakeSummary,
    pub payload: IntakePayload,
}

#[derive(sqlx::FromRow)]
struct StoredRequest {
    #[sqlx(flatten)]
    summary: IntakeSummary,
    key_id: String,
    nonce: Vec<u8>,
    payload: Vec<u8>,
}

impl DecisionLog {
    /// Stores a request sent with `token`. Its release must have been published to the token's
    /// environment and hold its decision. Sent again with the same reference, the stored one is
    /// returned.
    pub async fn receive_request(
        &self,
        token: FeedToken,
        submission: Submission,
    ) -> Result<Stored, DecisionLogError> {
        let Submission {
            release_id,
            decision_key,
            decision_id,
            reference,
            mode,
            payload,
        } = submission;
        let text_ok =
            |text: &str| !text.trim().is_empty() && text.chars().count() <= MAX_INTAKE_TEXT_CHARS;
        if !text_ok(&reference) || !text_ok(&decision_key) || !payload.answers.is_object() {
            return Err(DecisionLogError::InvalidRequest);
        }
        let plaintext =
            serde_json::to_vec(&payload).map_err(|_| DecisionLogError::InvalidRequest)?;
        if plaintext.len() > MAX_INTAKE_BYTES {
            return Err(DecisionLogError::InvalidRequest);
        }
        let project_id = self
            .releases
            .published_project(release_id, token.environment)
            .await?
            .ok_or(DecisionLogError::UnknownRelease)?;
        if self
            .releases
            .decision_content(project_id, release_id, &decision_key)
            .await?
            .is_none()
        {
            return Err(DecisionLogError::UnknownRelease);
        }
        let id = Uuid::new_v4();
        let sealed = self.cipher.seal(id, &plaintext)?;
        let inserted: Option<Uuid> = sqlx::query_scalar(
            "INSERT INTO intake_requests (id, project_id, release_id, environment, decision_key, \
             decision_id, reference, mode, received_at, token_id, key_id, nonce, payload) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13) \
             ON CONFLICT (reference) DO NOTHING RETURNING id",
        )
        .bind(id)
        .bind(project_id)
        .bind(release_id)
        .bind(token.environment.as_str())
        .bind(&decision_key)
        .bind(decision_id)
        .bind(&reference)
        .bind(mode.as_str())
        .bind(self.clock.now())
        .bind(token.id)
        .bind(&sealed.key_id)
        .bind(&sealed.nonce)
        .bind(&sealed.ciphertext)
        .fetch_optional(&self.pool)
        .await?;
        if inserted.is_some() {
            return Ok(Stored { id, project_id });
        }
        // Sent again: the same request is the stored one; another one may not take its code.
        let (id, stored_project, stored_release): (Uuid, Uuid, Uuid) = sqlx::query_as(
            "SELECT id, project_id, release_id FROM intake_requests WHERE reference = $1",
        )
        .bind(&reference)
        .fetch_one(&self.pool)
        .await?;
        if stored_release != release_id {
            return Err(DecisionLogError::ReferenceTaken);
        }
        Ok(Stored {
            id,
            project_id: stored_project,
        })
    }

    /// Opens a request (any member). It holds personal data, so each opening is audited.
    pub async fn view_request(
        &self,
        access: &Access,
        id: Uuid,
    ) -> Result<IntakeRequest, DecisionLogError> {
        let mut tx = self.pool.begin().await?;
        let stored: StoredRequest = sqlx::query_as(
            "SELECT id, release_id, environment, decision_key, decision_id, reference, mode, \
             received_at, key_id, nonce, payload FROM intake_requests \
             WHERE project_id = $1 AND id = $2",
        )
        .bind(access.project_id())
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(DecisionLogError::RequestNotFound)?;
        donka_audit::record(
            &mut tx,
            Event::new(
                self.clock.now(),
                Some(access.user_id()),
                Action::IntakeRequestViewed,
            )
            .in_project(access.project_id())
            .with_details(json!({
                "requestId": id,
                "decisionKey": stored.summary.decision_key,
                "reference": stored.summary.reference,
            })),
        )
        .await?;
        tx.commit().await?;
        let plaintext = self.cipher.open(
            id,
            &Sealed {
                key_id: stored.key_id,
                nonce: stored.nonce,
                ciphertext: stored.payload,
            },
        )?;
        let payload = serde_json::from_slice(&plaintext).map_err(|_| CipherError::Corrupt)?;
        Ok(IntakeRequest {
            summary: stored.summary,
            payload,
        })
    }
}

/// Removes the requests received before `before`; returns how many went, per project.
pub(crate) async fn purge(
    tx: &mut sqlx::PgConnection,
    before: DateTime<Utc>,
) -> Result<Vec<(Uuid, i64)>, sqlx::Error> {
    sqlx::query_as(
        "WITH gone AS (DELETE FROM intake_requests WHERE received_at < $1 RETURNING project_id) \
         SELECT project_id, count(*) FROM gone GROUP BY project_id",
    )
    .bind(before)
    .fetch_all(tx)
    .await
}
