//! Intake requests (DNK-93): what an applicant, or a branch agent with a client, answered in
//! Fieldkit, with the decision the Runtime made on it.
//!
//! fieldkit-server sends each request with a decision-log token of the environment whose
//! Runtime it calls ([`DecisionLog::authenticate`]). A request is stored only when its release
//! was published to that environment and holds its decision; the answers, the result, the
//! consent and the agent are encrypted like a record. A request sent twice (same reference) is
//! stored once. Members open a request; each opening is audited. The retention purge removes
//! requests with the records.
//!
//! After the result, an applicant may leave a phone number for a call back (DNK-80). It is
//! stored only with the consent they gave, sealed in the request's payload, and erased after a
//! delay unless branch staff opened a file on the request.

use crate::{DecisionLog, DecisionLogError, EnvironmentName, FeedToken};
use chrono::{DateTime, Utc};
use donka_audit::{Action, Event};
use donka_project::Access;
use donka_shared::cipher::{CipherError, Sealed};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use uuid::Uuid;

/// The longest reference and decision key a request may carry.
pub const MAX_INTAKE_TEXT_CHARS: usize = 200;
/// The most a request's answers, result, consent and agent may weigh together, as JSON.
pub const MAX_INTAKE_BYTES: usize = 256 * 1024;
/// How long a call-back number is kept when no file is opened, unless configured.
pub const DEFAULT_CALLBACK_DAYS: i64 = 30;
/// How long after the result an applicant may still leave a call-back number.
pub const CALLBACK_WINDOW_HOURS: i64 = 24;
/// The longest consent text kept with a call-back number, per language.
const MAX_CONSENT_TEXT_CHARS: usize = 2000;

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
    /// The number the applicant left for a call back, with the consent they gave (DNK-80);
    /// gone once erased.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub callback: Option<Value>,
    /// What an officer verified at the branch (DNK-82).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verification: Option<crate::verification::VerificationRecord>,
}

/// A phone number an applicant left for a call back, as fieldkit-server sends it.
#[derive(Debug, Clone)]
pub struct Callback {
    /// The code Fieldkit gave the applicant with the result.
    pub reference: String,
    pub phone: String,
    /// The consent the applicant gave: `{ "at": …, "text": { "en": …, "fr": … } }`.
    pub consent: Value,
}

/// Whether `phone` reads as a phone number: 6 to 15 digits, an optional leading `+`, and
/// spaces, dots, dashes or brackets between them.
pub fn is_phone(phone: &str) -> bool {
    let phone = phone.trim();
    let rest = phone.strip_prefix('+').unwrap_or(phone);
    let digits = rest.chars().filter(char::is_ascii_digit).count();
    (6..=15).contains(&digits)
        && rest
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, ' ' | '.' | '-' | '(' | ')'))
}

/// Whether `consent` says when it was given and what was read.
fn is_consent(consent: &Value) -> bool {
    let at = consent
        .get("at")
        .and_then(Value::as_str)
        .is_some_and(|at| DateTime::parse_from_rfc3339(at).is_ok());
    let text = consent.get("text").and_then(Value::as_object);
    let read = text.is_some_and(|text| {
        text.values()
            .any(|t| t.as_str().is_some_and(|t| !t.trim().is_empty()))
            && text.values().all(|t| {
                t.as_str()
                    .is_some_and(|t| t.chars().count() <= MAX_CONSENT_TEXT_CHARS)
            })
    });
    at && read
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
    /// The result Fieldkit showed (DNK-81), kept in clear for the queue's filters.
    pub outcome: Option<crate::queue::Outcome>,
    /// The branch the applicant chose, when the form asks (DNK-81).
    pub branch: Option<String>,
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
    /// When the applicant left a call-back number (DNK-80).
    pub callback_at: Option<DateTime<Utc>>,
    /// When it is erased, unless a file is opened first.
    pub callback_erase_at: Option<DateTime<Utc>>,
    /// When it was erased.
    pub callback_erased_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone)]
pub struct IntakeRequest {
    pub summary: IntakeSummary,
    pub payload: IntakePayload,
}

#[derive(sqlx::FromRow)]
struct CallbackRow {
    id: Uuid,
    environment: String,
    received_at: DateTime<Utc>,
    callback_at: Option<DateTime<Utc>>,
    key_id: String,
    nonce: Vec<u8>,
    payload: Vec<u8>,
}

#[derive(sqlx::FromRow)]
struct ErasedRow {
    id: Uuid,
    project_id: Uuid,
    key_id: String,
    nonce: Vec<u8>,
    payload: Vec<u8>,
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
            outcome,
            branch,
        } = submission;
        let branch = branch
            .map(|branch| branch.trim().to_owned())
            .filter(|branch| !branch.is_empty());
        let text_ok =
            |text: &str| !text.trim().is_empty() && text.chars().count() <= MAX_INTAKE_TEXT_CHARS;
        if !text_ok(&reference)
            || !text_ok(&decision_key)
            || branch.as_deref().is_some_and(|branch| !text_ok(branch))
            || !payload.answers.is_object()
        {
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
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        // A rule gives the request its owner as it arrives (DNK-81).
        let assignee =
            crate::queue::assignee_for(&mut tx, project_id, &decision_key, branch.as_deref())
                .await?;
        let inserted: Option<Uuid> = sqlx::query_scalar(
            "INSERT INTO intake_requests (id, project_id, release_id, environment, decision_key, \
             decision_id, reference, mode, received_at, token_id, key_id, nonce, payload, \
             outcome, branch, assignee_id, assigned_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17) \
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
        .bind(now)
        .bind(token.id)
        .bind(&sealed.key_id)
        .bind(&sealed.nonce)
        .bind(&sealed.ciphertext)
        .bind(outcome.map(crate::queue::Outcome::as_str))
        .bind(&branch)
        .bind(assignee)
        .bind(assignee.map(|_| now))
        .fetch_optional(&mut *tx)
        .await?;
        tx.commit().await?;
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
             received_at, callback_at, callback_erase_at, callback_erased_at, key_id, nonce, \
             payload FROM intake_requests \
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

    /// Keeps the number an applicant left for a call back on their request, with the consent
    /// they gave (DNK-80), sent with a token of the request's environment. Only one number per
    /// request, within [`CALLBACK_WINDOW_HOURS`] of the result; it is erased after the
    /// configured delay unless a file is opened on the request.
    pub async fn receive_callback(
        &self,
        token: FeedToken,
        callback: Callback,
    ) -> Result<(), DecisionLogError> {
        let Callback {
            reference,
            phone,
            consent,
        } = callback;
        if !is_phone(&phone) || !is_consent(&consent) {
            return Err(DecisionLogError::InvalidCallback);
        }
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        let row: Option<CallbackRow> = sqlx::query_as(
            "SELECT id, environment, received_at, callback_at, key_id, nonce, payload \
             FROM intake_requests WHERE reference = $1 FOR UPDATE",
        )
        .bind(reference.trim())
        .fetch_optional(&mut *tx)
        .await?;
        // Another environment's request, or one too old, is not this applicant's to call back.
        let row = row
            .filter(|row| {
                row.environment == token.environment.as_str()
                    && now - row.received_at <= chrono::Duration::hours(CALLBACK_WINDOW_HOURS)
            })
            .ok_or(DecisionLogError::RequestNotFound)?;
        if row.callback_at.is_some() {
            return Err(DecisionLogError::CallbackTaken);
        }
        let mut payload = self.open_payload(row.id, row.key_id, row.nonce, row.payload)?;
        payload.callback = Some(json!({ "phone": phone.trim(), "consent": consent }));
        let sealed = self.seal_payload(row.id, &payload)?;
        sqlx::query(
            "UPDATE intake_requests SET key_id = $2, nonce = $3, payload = $4, callback_at = $5, \
             callback_erase_at = $6 WHERE id = $1",
        )
        .bind(row.id)
        .bind(&sealed.key_id)
        .bind(&sealed.nonce)
        .bind(&sealed.ciphertext)
        .bind(now)
        .bind(now + self.callback_delay)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Erases the call-back numbers whose delay has passed on requests no file was opened on,
    /// audited per project with how many went. Returns how many.
    pub async fn erase_callbacks(&self) -> Result<u64, DecisionLogError> {
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        let rows: Vec<ErasedRow> = sqlx::query_as(
            "SELECT id, project_id, key_id, nonce, payload FROM intake_requests \
             WHERE callback_erase_at <= $1 AND file_opened_at IS NULL \
             ORDER BY callback_erase_at FOR UPDATE SKIP LOCKED",
        )
        .bind(now)
        .fetch_all(&mut *tx)
        .await?;
        let mut erased: BTreeMap<Uuid, u64> = BTreeMap::new();
        for row in rows {
            let mut payload = self.open_payload(row.id, row.key_id, row.nonce, row.payload)?;
            payload.callback = None;
            let sealed = self.seal_payload(row.id, &payload)?;
            sqlx::query(
                "UPDATE intake_requests SET key_id = $2, nonce = $3, payload = $4, \
                 callback_erase_at = NULL, callback_erased_at = $5 WHERE id = $1",
            )
            .bind(row.id)
            .bind(&sealed.key_id)
            .bind(&sealed.nonce)
            .bind(&sealed.ciphertext)
            .bind(now)
            .execute(&mut *tx)
            .await?;
            *erased.entry(row.project_id).or_default() += 1;
        }
        let mut total = 0;
        for (project, count) in erased {
            donka_audit::record(
                &mut tx,
                Event::new(now, None, Action::IntakeCallbacksErased)
                    .in_project(project)
                    .with_details(json!({
                        "requests": count,
                        "delayDays": self.callback_delay.num_days(),
                    })),
            )
            .await?;
            total += count;
        }
        tx.commit().await?;
        Ok(total)
    }

    pub(crate) fn open_payload(
        &self,
        id: Uuid,
        key_id: String,
        nonce: Vec<u8>,
        ciphertext: Vec<u8>,
    ) -> Result<IntakePayload, DecisionLogError> {
        let plaintext = self.cipher.open(
            id,
            &Sealed {
                key_id,
                nonce,
                ciphertext,
            },
        )?;
        Ok(serde_json::from_slice(&plaintext).map_err(|_| CipherError::Corrupt)?)
    }

    pub(crate) fn seal_payload(
        &self,
        id: Uuid,
        payload: &IntakePayload,
    ) -> Result<Sealed, DecisionLogError> {
        let plaintext =
            serde_json::to_vec(payload).map_err(|_| DecisionLogError::InvalidRequest)?;
        Ok(self.cipher.seal(id, &plaintext)?)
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
