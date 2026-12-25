//! Decision-log module: every decision a Runtime makes, as the Runtime sends
//! it (DNK-18).
//!
//! A Runtime sends records with a decision-log token an administrator issued
//! for its environment ([`DecisionLog::receive`]). A record is stored only
//! when its release was published to that environment of its project. What
//! can be searched (decision, reference, outcome, time) is stored as is; what
//! the decision read and answered is encrypted ([`cipher`]). Members search
//! the log; opening or replaying a record is audited, since it holds
//! applicants' personal data. Replay re-evaluates a record with its release,
//! connector nodes answering with what they answered at the time. Records
//! older than the retention period are purged, and each purge is audited.
//!
//! fieldkit-server sends the requests it collects with the same tokens ([`intake`]).

use chrono::{DateTime, Datelike, Duration, Utc};
use donka_audit::{Action, Event};
use donka_db::PgPool;
use donka_engine::{contract, Bundle, DecisionRuntime, EvaluateOptions, RuntimeError};
use donka_identity::User;
use donka_project::{Access, ProjectError, Role};
use donka_release::{Environment, ReleaseError, Releases};
use donka_shared::clock::Clock;
use donka_shared::page::{Page, PageRequest};
use donka_shared::secret::{self, IssuedSecret};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;
use uuid::Uuid;

pub mod aggregate;
mod feed;
pub mod intake;
mod people;
pub mod queue;
pub mod report;
pub mod verification;

pub use donka_shared::cipher::{Cipher, CipherError};
use feed::FeedRecord;
pub use feed::{Payload, Rejection, Status, MAX_TEXT_CHARS};
pub use people::{
    Contest, ContestOutcome, ContestStatus, IndexProgress, NewRetentionRule, PersonKey,
    PersonRecord, PersonReport, PersonReportEntry, RetentionRule, MAX_CONTEST_TEXT_CHARS,
    MAX_IDENTIFIER_CHARS, MAX_LEGAL_REFERENCE_CHARS, MAX_OUTCOME_CHARS, MAX_RULE_DESCRIPTION_CHARS,
};

/// Records one batch may hold; the Runtime sends 100 by default.
pub const MAX_BATCH_RECORDS: usize = 1000;
/// How far ahead of Studio's clock a record may be evaluated: Runtime clocks drift a little.
pub const MAX_CLOCK_AHEAD: Duration = Duration::days(1);
/// Months of partitions kept ready beyond the current one (DNK-68).
pub const PARTITIONS_AHEAD: u32 = 3;
pub const MAX_TOKEN_NAME_CHARS: usize = 100;
/// Fields a project may list as never leaving Studio in an explanation.
pub const MAX_REDACTED_FIELDS: usize = 50;
/// Every decision-log token starts with this, so a leaked one is easy to recognise.
const TOKEN_PREFIX: &str = "dnk_log_";

#[derive(Debug, thiserror::Error)]
pub enum DecisionLogError {
    #[error("only administrators can do this")]
    NotAdministrator,
    #[error("token names are 1 to {MAX_TOKEN_NAME_CHARS} characters")]
    InvalidTokenName,
    #[error("token not found")]
    TokenNotFound,
    /// The feed's bearer token is unknown or revoked.
    #[error("invalid decision-log token")]
    InvalidToken,
    #[error("a batch holds at most {MAX_BATCH_RECORDS} records")]
    BatchTooLarge,
    #[error("the outcome field is a dotted path of field names, e.g. decision or result.band")]
    InvalidOutcomeField,
    #[error(
        "redacted fields are at most {MAX_REDACTED_FIELDS} dotted paths, e.g. applicant.nationalId"
    )]
    InvalidRedactedFields,
    #[error("decision record not found")]
    RecordNotFound,
    #[error(
        "a request has a reference and a decision key of 1 to 200 characters, answers as an \
         object, and weighs at most 256 KiB"
    )]
    InvalidRequest,
    /// The request's release was never published to the token's environment, or does not
    /// hold its decision.
    #[error("the release was not published to this environment with this decision")]
    UnknownRelease,
    #[error("another request already has this reference")]
    ReferenceTaken,
    #[error("request not found")]
    RequestNotFound,
    #[error(
        "a call-back has a phone number of 6 to 15 digits, which may start with + and hold \
         spaces, dots, dashes or brackets, and the consent given: when, and the text read"
    )]
    InvalidCallback,
    #[error("this request already has a call-back number")]
    CallbackTaken,
    #[error("a product or branch name is at most 200 characters")]
    InvalidQueueText,
    #[error("the next appointment is in the past")]
    AppointmentInThePast,
    #[error("a rule already covers this product and branch")]
    RuleTaken,
    #[error("assignment rule not found")]
    RuleNotFound,
    #[error(
        "an identifier is 1 to {MAX_IDENTIFIER_CHARS} characters, not only spaces, dashes or dots"
    )]
    InvalidIdentifier,
    /// Anonymising is refused while a documented retention rule runs.
    #[error("a retention rule keeps these records whole until {}: {}", .0.until, .0.description)]
    RetentionRuleRuns(Box<RetentionRule>),
    #[error(
        "a retention rule has a description of 1 to {MAX_RULE_DESCRIPTION_CHARS} characters, \
         a legal reference of at most {MAX_LEGAL_REFERENCE_CHARS} and an end date from today"
    )]
    InvalidRetentionRule,
    #[error("retention rule not found")]
    RetentionRuleNotFound,
    #[error(
        "a reason of 1 to {MAX_CONTEST_TEXT_CHARS} characters is required, and a revised \
         decision names its new outcome (1 to {MAX_OUTCOME_CHARS} characters)"
    )]
    InvalidContest,
    #[error("contest not found")]
    ContestNotFound,
    #[error("this decision already has a contest under review")]
    ContestOpen,
    #[error("this contest has already been reviewed")]
    ContestReviewed,
    #[error(
        "a product's verification lists at most 30 documents, each with a key and a label of 1 to \
         120 characters and no key twice, a gap of 0 to 1000 percent, and decision keys of 1 to \
         200 characters"
    )]
    InvalidVerificationSettings,
    #[error(
        "a customer number is 1 to 64 characters; verified values are an object of at most \
         128 KiB; documents are from the product's checklist, each once; a reason is 1 to 2000 \
         characters"
    )]
    InvalidVerification,
    #[error("no Runtime address is configured for this environment")]
    RuntimeNotConfigured,
    #[error(
        "an owner saves the product's verification settings first, so Studio holds a Runtime token"
    )]
    VerificationTokenMissing,
    #[error("the Runtime refused Studio's token: an owner saves the verification settings again to issue a new one")]
    VerificationTokenRefused,
    #[error("the Runtime does not serve the decision {0}: publish a release that holds it")]
    DecisionNotServed(String),
    #[error("the Runtime could not be reached: {0}")]
    RuntimeUnavailable(String),
    #[error("the Runtime refused the evaluation: {0}")]
    EvaluationRefused(String),
    #[error(
        "this product has no lookup decision: an owner names one in its verification settings"
    )]
    LookupNotConfigured,
    #[error("only a verified request, to review or passed (or in compliance, for owners), can be overridden")]
    NotOverridable,
    #[error("no override waits for a second person")]
    NothingToConfirm,
    #[error("another member confirms the override: not the one who made it")]
    SecondPersonNeeded,
    #[error("the pre-assessment sheet could not be written: {0}")]
    Sheet(String),
    #[error("the record cannot be read: {0}")]
    Unreadable(#[from] CipherError),
    #[error("the system random number generator failed")]
    Random,
    #[error(transparent)]
    Project(#[from] ProjectError),
    #[error(transparent)]
    Release(#[from] ReleaseError),
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// A decision-log token as administrators see it; never its value.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct LogToken {
    pub id: Uuid,
    #[sqlx(try_from = "String")]
    pub environment: EnvironmentName,
    pub name: String,
    pub hint: String,
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
    pub revoked_by: Option<Uuid>,
    pub revoked_at: Option<DateTime<Utc>>,
}

/// An environment read back from the database (always one of the two).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnvironmentName(pub Environment);

#[derive(Debug, thiserror::Error)]
#[error("unknown environment {0}")]
pub struct UnknownEnvironment(String);

impl TryFrom<String> for EnvironmentName {
    type Error = UnknownEnvironment;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Environment::parse(&value)
            .map(Self)
            .ok_or(UnknownEnvironment(value))
    }
}

/// A token just issued: its value is shown this once.
#[derive(Debug, Clone)]
pub struct IssuedLogToken {
    pub token: String,
    pub details: LogToken,
}

/// The token a batch was sent with.
#[derive(Debug, Clone, Copy)]
pub struct FeedToken {
    id: Uuid,
    environment: Environment,
}

/// What became of a batch.
#[derive(Debug, Clone, Default)]
pub struct Receipt {
    /// Stored now or before (a record sent twice is stored once).
    pub accepted: usize,
    pub rejected: Vec<(Uuid, Rejection)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Settings {
    /// The output field whose value is a record's outcome.
    pub outcome_field: Option<String>,
    /// Fields removed from a record before it is sent to be explained
    /// (dotted paths, e.g. `applicant.nationalId`), in the order given.
    pub redacted_fields: Vec<String>,
}

/// A change to the settings; a field left `None` keeps its value.
#[derive(Debug, Clone, Default)]
pub struct SettingsChange {
    /// `Some(None)` removes the outcome field.
    pub outcome_field: Option<Option<String>>,
    pub redacted_fields: Option<Vec<String>>,
}

/// What a search narrows to; every field is optional.
#[derive(Debug, Clone, Default)]
pub struct Filter {
    pub reference: Option<String>,
    pub batch_id: Option<Uuid>,
    pub decision_key: Option<String>,
    pub outcome: Option<String>,
    pub environment: Option<Environment>,
    pub status: Option<Status>,
    pub from: Option<DateTime<Utc>>,
    pub to: Option<DateTime<Utc>>,
}

/// A record as searches list it: nothing the decision read or answered.
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
pub struct RecordSummary {
    pub id: Uuid,
    pub release_id: Uuid,
    #[sqlx(try_from = "String")]
    pub environment: EnvironmentName,
    pub decision_key: String,
    pub reference: Option<String>,
    pub batch_id: Option<Uuid>,
    pub status: Status,
    pub outcome: Option<String>,
    pub evaluated_at: DateTime<Utc>,
    pub duration_us: i64,
}

/// A record opened: its summary, release version and what was encrypted.
#[derive(Debug, Clone)]
pub struct Record {
    pub summary: RecordSummary,
    pub release_version: String,
    pub received_at: DateTime<Utc>,
    /// When the person's fields were removed from it (DNK-75).
    pub anonymised_at: Option<DateTime<Utc>>,
    pub payload: Payload,
}

/// A record evaluated again with its release.
#[derive(Debug, Clone)]
pub struct Replay {
    /// Both succeeded with the same output, or both failed.
    pub identical: bool,
    pub status: Status,
    pub output: Option<Value>,
    pub error: Option<Value>,
}

#[derive(sqlx::FromRow)]
struct StoredRecord {
    #[sqlx(flatten)]
    summary: RecordSummary,
    received_at: DateTime<Utc>,
    anonymised_at: Option<DateTime<Utc>>,
    key_id: String,
    nonce: Vec<u8>,
    payload: Vec<u8>,
}

const SUMMARY_COLUMNS: &str =
    "id, release_id, environment, decision_key, reference, batch_id, status, outcome, evaluated_at, duration_us";
const TOKEN_COLUMNS: &str =
    "id, environment, name, hint, created_by, created_at, revoked_by, revoked_at";

#[derive(Clone)]
pub struct DecisionLog {
    pool: PgPool,
    clock: Arc<dyn Clock>,
    cipher: Arc<Cipher>,
    releases: Releases,
    runtime: Arc<dyn DecisionRuntime>,
    retention: Duration,
    /// Hashes the identifiers people are found by (DNK-75).
    person_key: Arc<PersonKey>,
    /// How long a call-back number is kept when no file is opened (DNK-80).
    callback_delay: Duration,
    /// How long a request may wait for its first call before it is flagged (DNK-81).
    contact_target: Duration,
    /// Where each environment's Runtime answers Studio, for verification (DNK-82).
    runtimes: verification::RuntimeAddresses,
    http: reqwest::Client,
}

impl DecisionLog {
    pub fn new(
        pool: PgPool,
        clock: Arc<dyn Clock>,
        cipher: Arc<Cipher>,
        person_key: Arc<PersonKey>,
        releases: Releases,
        runtime: Arc<dyn DecisionRuntime>,
        retention: Duration,
    ) -> Self {
        Self {
            pool,
            clock,
            cipher,
            releases,
            runtime,
            retention,
            person_key,
            callback_delay: Duration::days(intake::DEFAULT_CALLBACK_DAYS),
            contact_target: Duration::hours(queue::DEFAULT_CONTACT_HOURS),
            runtimes: verification::RuntimeAddresses::default(),
            http: reqwest::Client::new(),
        }
    }

    /// Where each environment's Runtime answers Studio, for verification at the branch
    /// (`DONKA_RUNTIME_URL_STAGING`, `DONKA_RUNTIME_URL_PRODUCTION`, DNK-82).
    #[must_use]
    pub fn with_runtimes(mut self, runtimes: verification::RuntimeAddresses) -> Self {
        self.runtimes = runtimes;
        self
    }

    /// How long a request may wait for its first call (`DONKA_INTAKE_CONTACT_HOURS`, DNK-81).
    #[must_use]
    pub fn with_contact_target(mut self, target: Duration) -> Self {
        self.contact_target = target;
        self
    }

    /// How long a call-back number is kept when no file is opened on its request
    /// (`DONKA_INTAKE_CALLBACK_DAYS`, DNK-80).
    #[must_use]
    pub fn with_callback_delay(mut self, delay: Duration) -> Self {
        self.callback_delay = delay;
        self
    }

    // ----- Tokens (administrators) ------------------------------------------

    /// Every decision-log token, live ones first; never their value.
    pub async fn tokens(&self, actor: &User) -> Result<Vec<LogToken>, DecisionLogError> {
        require_admin(actor)?;
        Ok(sqlx::query_as(sql(format!(
            "SELECT {TOKEN_COLUMNS} FROM decision_log_tokens \
             ORDER BY revoked_at IS NOT NULL, created_at DESC"
        )))
        .fetch_all(&self.pool)
        .await?)
    }

    /// Issues a token a Runtime of `environment` sends its records with. Its
    /// value is returned once; only its hash is kept.
    pub async fn issue_token(
        &self,
        actor: &User,
        environment: Environment,
        name: &str,
    ) -> Result<IssuedLogToken, DecisionLogError> {
        require_admin(actor)?;
        let name = name.trim();
        if name.is_empty() || name.chars().count() > MAX_TOKEN_NAME_CHARS {
            return Err(DecisionLogError::InvalidTokenName);
        }
        let IssuedSecret { token, hash, hint } =
            secret::issue(TOKEN_PREFIX).map_err(|_| DecisionLogError::Random)?;
        let now = self.clock.now();
        let id = Uuid::new_v4();
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO decision_log_tokens (id, environment, name, hash, hint, created_by, created_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(id)
        .bind(environment.as_str())
        .bind(name)
        .bind(&hash)
        .bind(&hint)
        .bind(actor.id)
        .bind(now)
        .execute(&mut *tx)
        .await?;
        donka_audit::record(
            &mut tx,
            Event::new(now, Some(actor.id), Action::DecisionLogTokenIssued)
                .with_details(json!({ "environment": environment.as_str(), "name": name })),
        )
        .await?;
        tx.commit().await?;
        Ok(IssuedLogToken {
            token,
            details: LogToken {
                id,
                environment: EnvironmentName(environment),
                name: name.to_owned(),
                hint,
                created_by: actor.id,
                created_at: now,
                revoked_by: None,
                revoked_at: None,
            },
        })
    }

    /// Revokes a token: batches sent with it are refused from now on.
    pub async fn revoke_token(&self, actor: &User, id: Uuid) -> Result<(), DecisionLogError> {
        require_admin(actor)?;
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        let revoked: Option<(String, String)> = sqlx::query_as(
            "UPDATE decision_log_tokens SET revoked_at = $2, revoked_by = $3 \
             WHERE id = $1 AND revoked_at IS NULL RETURNING environment, name",
        )
        .bind(id)
        .bind(now)
        .bind(actor.id)
        .fetch_optional(&mut *tx)
        .await?;
        let (environment, name) = revoked.ok_or(DecisionLogError::TokenNotFound)?;
        donka_audit::record(
            &mut tx,
            Event::new(now, Some(actor.id), Action::DecisionLogTokenRevoked)
                .with_details(json!({ "environment": environment, "name": name })),
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }

    // ----- Feed (Runtimes) --------------------------------------------------

    /// The live token a Runtime sent, from the `Authorization: Bearer` value.
    pub async fn authenticate(&self, bearer: &str) -> Result<FeedToken, DecisionLogError> {
        let row: Option<(Uuid, String)> = sqlx::query_as(
            "SELECT id, environment FROM decision_log_tokens WHERE hash = $1 AND revoked_at IS NULL",
        )
        .bind(secret::hash(bearer))
        .fetch_optional(&self.pool)
        .await?;
        let (id, environment) = row.ok_or(DecisionLogError::InvalidToken)?;
        let environment = Environment::parse(&environment).ok_or(DecisionLogError::InvalidToken)?;
        Ok(FeedToken { id, environment })
    }

    /// Stores a batch of records sent with `token`. Each record is checked on
    /// its own; those refused are listed with why.
    pub async fn receive(
        &self,
        token: FeedToken,
        records: Vec<Value>,
    ) -> Result<Receipt, DecisionLogError> {
        if records.len() > MAX_BATCH_RECORDS {
            return Err(DecisionLogError::BatchTooLarge);
        }
        let now = self.clock.now();
        let mut receipt = Receipt::default();
        let mut published: HashMap<(Uuid, Uuid), bool> = HashMap::new();
        let mut outcome_fields: HashMap<Uuid, Option<String>> = HashMap::new();
        let mut identifiers = people::ContractFields::new();
        // A record evaluated beyond Studio's clock, or already past retention, is refused: it
        // would land in a month nobody keeps.
        let window = (now - self.retention)..=(now + MAX_CLOCK_AHEAD);
        // Rejections are listed in the order the records came.
        let parsed: Vec<Result<FeedRecord, Option<Uuid>>> = records
            .into_iter()
            .map(|value| match FeedRecord::parse(value) {
                Ok(record) if window.contains(&record.evaluated_at) => Ok(record),
                Ok(record) => Err(Some(record.id)),
                Err(id) => Err(id),
            })
            .collect();
        // Each record's month has its partition before the batch is stored; creating one locks
        // the table, so it happens outside the batch's transaction.
        let months: BTreeSet<DateTime<Utc>> = parsed
            .iter()
            .flatten()
            .map(|record| month_start(record.evaluated_at))
            .collect();
        for month in months {
            self.ensure_partition(month).await?;
        }
        let mut tx = self.pool.begin().await?;
        for record in parsed {
            let record = match record {
                Ok(record) => record,
                Err(Some(id)) => {
                    receipt.rejected.push((id, Rejection::Invalid));
                    continue;
                }
                Err(None) => {
                    tracing::warn!("a decision record without an id was refused");
                    continue;
                }
            };
            if record.environment() != Some(token.environment) {
                receipt
                    .rejected
                    .push((record.id, Rejection::WrongEnvironment));
                continue;
            }
            let key = (record.project_id, record.release_id);
            let known = match published.get(&key) {
                Some(known) => *known,
                None => {
                    let known = self
                        .releases
                        .was_published(record.project_id, record.release_id, token.environment)
                        .await?;
                    published.insert(key, known);
                    known
                }
            };
            if !known {
                receipt
                    .rejected
                    .push((record.id, Rejection::UnknownRelease));
                continue;
            }
            let outcome_field = match outcome_fields.get(&record.project_id) {
                Some(field) => field.clone(),
                None => {
                    let field = stored_settings(&mut tx, record.project_id, false)
                        .await?
                        .outcome_field;
                    outcome_fields.insert(record.project_id, field.clone());
                    field
                }
            };
            let outcome = record.outcome(outcome_field.as_deref());
            let (id, project_id, release_id, environment) = (
                record.id,
                record.project_id,
                record.release_id,
                token.environment,
            );
            let (decision_key, reference, status, evaluated_at, duration_us) = (
                record.decision_key.clone(),
                record.reference.clone(),
                record.status,
                record.evaluated_at,
                i64::try_from(record.duration_us).unwrap_or(i64::MAX),
            );
            let batch_id = record.batch_id;
            let identifier_paths = self
                .contract_fields(
                    &mut identifiers,
                    project_id,
                    release_id,
                    &decision_key,
                    contract::identifier_fields,
                )
                .await?;
            let payload = record.into_payload();
            let plaintext = serde_json::to_vec(&payload).map_err(|_| CipherError::Corrupt)?;
            let sealed = self.cipher.seal(id, &plaintext)?;
            // A record sent twice is stored once, whatever time it carries the second time.
            let inserted = sqlx::query(
                "INSERT INTO decision_records \
                 (id, project_id, release_id, environment, decision_key, reference, batch_id, status, outcome, \
                  evaluated_at, duration_us, received_at, token_id, key_id, nonce, payload) \
                 SELECT $1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16 \
                 WHERE NOT EXISTS (SELECT 1 FROM decision_records WHERE id = $1) \
                 ON CONFLICT (id, evaluated_at) DO NOTHING",
            )
            .bind(id)
            .bind(project_id)
            .bind(release_id)
            .bind(environment.as_str())
            .bind(&decision_key)
            .bind(&reference)
            .bind(batch_id)
            .bind(status)
            .bind(&outcome)
            .bind(evaluated_at)
            .bind(duration_us)
            .bind(now)
            .bind(token.id)
            .bind(&sealed.key_id)
            .bind(&sealed.nonce)
            .bind(&sealed.ciphertext)
            .execute(&mut *tx)
            .await?;
            if inserted.rows_affected() == 1 {
                self.index_person(
                    &mut tx,
                    project_id,
                    (id, evaluated_at),
                    &payload.input,
                    &identifier_paths,
                )
                .await?;
            }
            receipt.accepted += 1;
        }
        tx.commit().await?;
        Ok(receipt)
    }

    // ----- Settings ---------------------------------------------------------

    /// The project's decision-log settings (any member).
    pub async fn settings(&self, access: &Access) -> Result<Settings, DecisionLogError> {
        let mut conn = self.pool.acquire().await?;
        Ok(stored_settings(&mut conn, access.project_id(), false).await?)
    }

    /// Changes the outcome field read from each new record and the fields
    /// removed before a record is explained (owners). Records already stored
    /// keep the outcome they arrived with.
    pub async fn update_settings(
        &self,
        access: &Access,
        change: SettingsChange,
    ) -> Result<Settings, DecisionLogError> {
        check_settings(&change)?;
        let outcome_field = change
            .outcome_field
            .map(|field| field.map(|f| f.trim().to_owned()).filter(|f| !f.is_empty()));
        if let Some(Some(field)) = &outcome_field {
            if !valid_field_path(field) {
                return Err(DecisionLogError::InvalidOutcomeField);
            }
        }
        let redacted_fields = change.redacted_fields.map(normalize_fields).transpose()?;

        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        donka_project::authorize_change(&mut tx, access, Role::Owner).await?;
        let before = stored_settings(&mut tx, access.project_id(), true).await?;
        let after = Settings {
            outcome_field: outcome_field.unwrap_or_else(|| before.outcome_field.clone()),
            redacted_fields: redacted_fields.unwrap_or_else(|| before.redacted_fields.clone()),
        };
        if after == before {
            return Ok(before);
        }
        sqlx::query(
            "INSERT INTO decision_log_settings \
             (project_id, outcome_field, redacted_fields, updated_by, updated_at) \
             VALUES ($1, $2, $3, $4, $5) ON CONFLICT (project_id) DO UPDATE \
             SET outcome_field = $2, redacted_fields = $3, updated_by = $4, updated_at = $5",
        )
        .bind(access.project_id())
        .bind(&after.outcome_field)
        .bind(&after.redacted_fields)
        .bind(access.user_id())
        .bind(now)
        .execute(&mut *tx)
        .await?;
        donka_audit::record(
            &mut tx,
            Event::new(
                now,
                Some(access.user_id()),
                Action::DecisionLogSettingsUpdated,
            )
            .in_project(access.project_id())
            .with_details(json!({
                "from": settings_details(&before),
                "to": settings_details(&after),
            })),
        )
        .await?;
        tx.commit().await?;
        Ok(after)
    }

    // ----- Records (members) ------------------------------------------------

    /// The project's records matching `filter`, newest first (any member).
    /// Lists show nothing the decisions read or answered, so they are not audited.
    pub async fn search(
        &self,
        access: &Access,
        filter: &Filter,
        page: PageRequest,
    ) -> Result<Page<RecordSummary>, DecisionLogError> {
        let mut tx = self.pool.begin().await?;
        // Runtimes keep sending records. Read the page and its total from one snapshot, so a
        // record that arrives between the two reads cannot be counted without being listed.
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
            .execute(&mut *tx)
            .await?;
        let mut query = sqlx::QueryBuilder::new(format!(
            "SELECT {SUMMARY_COLUMNS} FROM decision_records WHERE project_id = "
        ));
        push_filter(&mut query, access, filter);
        query
            .push(" ORDER BY evaluated_at DESC, id DESC LIMIT ")
            .push_bind(page.limit)
            .push(" OFFSET ")
            .push_bind(page.offset);
        let items = query.build_query_as().fetch_all(&mut *tx).await?;

        let mut count =
            sqlx::QueryBuilder::new("SELECT count(*) FROM decision_records WHERE project_id = ");
        push_filter(&mut count, access, filter);
        let (total,): (i64,) = count.build_query_as().fetch_one(&mut *tx).await?;
        tx.commit().await?;
        Ok(Page { items, total })
    }

    /// Opens a record (any member). It holds personal data, so each opening is audited.
    pub async fn view(&self, access: &Access, id: Uuid) -> Result<Record, DecisionLogError> {
        let (record, payload) = self.open(access, id, Action::DecisionRecordViewed).await?;
        let release = self.releases.get(access, record.summary.release_id).await?;
        Ok(Record {
            release_version: release.summary.version.to_string(),
            received_at: record.received_at,
            anonymised_at: record.anonymised_at,
            summary: record.summary,
            payload,
        })
    }

    /// Evaluates a record again with the release that answered it (any
    /// member), connector nodes answering with what they answered then. The
    /// result is compared with the recorded one. Audited like an opening.
    pub async fn replay(&self, access: &Access, id: Uuid) -> Result<Replay, DecisionLogError> {
        let (record, payload) = self
            .open(access, id, Action::DecisionRecordReplayed)
            .await?;
        let contents = self
            .releases
            .contents(access, record.summary.release_id)
            .await?;
        let evaluated = match Bundle::from_json(contents) {
            Ok(bundle) => {
                self.runtime
                    .evaluate(
                        &bundle,
                        &record.summary.decision_key,
                        payload.input.clone(),
                        EvaluateOptions {
                            trace: false,
                            recorded_trace: Some(Arc::new(
                                payload.trace.clone().unwrap_or(Value::Null),
                            )),
                        },
                    )
                    .await
            }
            Err(err) => Err(err),
        };
        let (status, output, error) = match evaluated {
            Ok(evaluation) => (Status::Succeeded, Some(evaluation.result), None),
            Err(err) => (Status::Failed, None, Some(runtime_error(err))),
        };
        let identical = match (record.summary.status, status) {
            (Status::Succeeded, Status::Succeeded) => output == payload.output,
            (Status::Failed, Status::Failed) => true,
            _ => false,
        };
        Ok(Replay {
            identical,
            status,
            output,
            error,
        })
    }

    /// Opens a record to send it to be explained (any member), with the
    /// project's redacted fields removed, and the fields its decision's input contract marks
    /// as personal data (`pii`, DNK-37) without listing them again. Audited before anything
    /// leaves Studio.
    pub async fn explain_source(
        &self,
        access: &Access,
        id: Uuid,
    ) -> Result<Record, DecisionLogError> {
        let (record, payload) = self
            .open(access, id, Action::DecisionRecordExplained)
            .await?;
        let mut conn = self.pool.acquire().await?;
        let settings = stored_settings(&mut conn, access.project_id(), false).await?;
        drop(conn);
        let release = self.releases.get(access, record.summary.release_id).await?;
        let fields = self
            .removed_fields(
                &mut people::ContractFields::new(),
                access.project_id(),
                &record.summary,
                &settings.redacted_fields,
            )
            .await?;
        Ok(Record {
            release_version: release.summary.version.to_string(),
            received_at: record.received_at,
            anonymised_at: record.anonymised_at,
            summary: record.summary,
            payload: redact(payload, &fields),
        })
    }

    /// Loads and decrypts a record, recording `action` for the reader.
    async fn open(
        &self,
        access: &Access,
        id: Uuid,
        action: Action,
    ) -> Result<(StoredRecord, Payload), DecisionLogError> {
        let mut tx = self.pool.begin().await?;
        let record: StoredRecord = sqlx::query_as(sql(format!(
            "SELECT {SUMMARY_COLUMNS}, received_at, anonymised_at, key_id, nonce, payload \
             FROM decision_records WHERE project_id = $1 AND id = $2"
        )))
        .bind(access.project_id())
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(DecisionLogError::RecordNotFound)?;
        donka_audit::record(
            &mut tx,
            Event::new(self.clock.now(), Some(access.user_id()), action)
                .in_project(access.project_id())
                .with_details(json!({
                    "recordId": id,
                    "decisionKey": record.summary.decision_key,
                    "reference": record.summary.reference,
                })),
        )
        .await?;
        tx.commit().await?;
        let payload = self.unseal(
            id,
            donka_shared::cipher::Sealed {
                key_id: record.key_id.clone(),
                nonce: record.nonce.clone(),
                ciphertext: record.payload.clone(),
            },
        )?;
        Ok((record, payload))
    }

    // ----- Retention --------------------------------------------------------

    /// The partition holding records evaluated at `at`, created when missing.
    async fn ensure_partition(&self, at: DateTime<Utc>) -> Result<(), DecisionLogError> {
        sqlx::query("SELECT donka_decision_records_partition($1)")
            .bind(at)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Creates the partitions of the current month and the [`PARTITIONS_AHEAD`] next ones, so
    /// records never wait for one. Run at start and with every purge.
    pub async fn ensure_partitions(&self) -> Result<(), DecisionLogError> {
        let mut month = month_start(self.clock.now());
        for _ in 0..=PARTITIONS_AHEAD {
            self.ensure_partition(month).await?;
            month = next_month(month);
        }
        Ok(())
    }

    /// Removes the records evaluated before the retention period, in one
    /// transaction: months wholly past it go as whole partitions, the rest of
    /// the boundary month record by record. Each project's purge is audited
    /// with how many of its records went. Returns how many went.
    pub async fn purge(&self) -> Result<u64, DecisionLogError> {
        let before = self.clock.now() - self.retention;
        let mut tx = self.pool.begin().await?;
        // The guards let this transaction, and only it, remove records
        // evaluated before `before`, and drop partitions that end by then.
        sqlx::query("SELECT set_config('donka.purge_before', $1, true)")
            .bind(before.to_rfc3339())
            .execute(&mut *tx)
            .await?;
        // Analysis results retain changed record IDs only. Remove those references before a
        // partition is dropped or its boundary records are deleted.
        sqlx::query(
            "DELETE FROM analysis_jobs jobs WHERE jobs.id IN ( \
                 SELECT refs.job_id FROM analysis_job_records refs \
                 JOIN decision_records records ON records.id = refs.record_id \
                    AND records.evaluated_at = refs.evaluated_at \
                 WHERE records.evaluated_at < $1 \
             )",
        )
        .bind(before)
        .execute(&mut *tx)
        .await?;
        // What belongs to the records going goes with them: their people index rows and
        // contests (neither references the partitioned table).
        for table in ["decision_record_people", "decision_contests"] {
            sqlx::query(sql(format!("DELETE FROM {table} WHERE evaluated_at < $1")))
                .bind(before)
                .execute(&mut *tx)
                .await?;
        }
        let expired: Vec<(String, DateTime<Utc>)> = sqlx::query_as(
            "SELECT name, ends_at FROM decision_records_partitions WHERE ends_at <= $1 ORDER BY ends_at",
        )
        .bind(before)
        .fetch_all(&mut *tx)
        .await?;
        let mut removed: BTreeMap<Uuid, u64> = BTreeMap::new();
        if let Some((_, last_end)) = expired.last() {
            // Counted through the table: only the expired months' partitions are read.
            let counts: Vec<(Uuid, i64)> = sqlx::query_as(
                "SELECT project_id, count(*) FROM decision_records WHERE evaluated_at < $1 \
                 GROUP BY project_id",
            )
            .bind(last_end)
            .fetch_all(&mut *tx)
            .await?;
            for (project, records) in counts {
                *removed.entry(project).or_default() += u64::try_from(records).unwrap_or(0);
            }
        }
        for (partition, _) in &expired {
            sqlx::query("SELECT donka_drop_decision_records_partition($1)")
                .bind(partition)
                .execute(&mut *tx)
                .await?;
        }
        // What is left of the boundary month, record by record.
        let deleted: Vec<(Uuid, i64)> = sqlx::query_as(
            "WITH gone AS (DELETE FROM decision_records WHERE evaluated_at < $1 RETURNING project_id) \
             SELECT project_id, count(*) FROM gone GROUP BY project_id",
        )
        .bind(before)
        .fetch_all(&mut *tx)
        .await?;
        for (project, records) in deleted {
            *removed.entry(project).or_default() += u64::try_from(records).unwrap_or(0);
        }
        // Requests sent from Fieldkit go with the records of their time (DNK-93).
        let mut requests: BTreeMap<Uuid, u64> = BTreeMap::new();
        for (project, count) in intake::purge(&mut tx, before).await? {
            requests.insert(project, u64::try_from(count).unwrap_or(0));
            removed.entry(project).or_default();
        }
        let mut purged = 0;
        for (project, records) in removed {
            donka_audit::record(
                &mut tx,
                Event::new(self.clock.now(), None, Action::DecisionLogPurged)
                    .in_project(project)
                    .with_details(json!({
                        "before": before,
                        "records": records,
                        "requests": requests.get(&project).copied().unwrap_or(0),
                        "retentionDays": self.retention.num_days(),
                    })),
            )
            .await?;
            purged += records;
        }
        tx.commit().await?;
        Ok(purged)
    }
}

/// The first instant of `at`'s month, in UTC: partitions are UTC months.
fn month_start(at: DateTime<Utc>) -> DateTime<Utc> {
    let date = at.date_naive();
    date.with_day(1)
        .and_then(|first| first.and_hms_opt(0, 0, 0))
        .map_or(at, |midnight| midnight.and_utc())
}

/// The first instant of the month after `month`'s.
fn next_month(month: DateTime<Utc>) -> DateTime<Utc> {
    month_start(month_start(month) + Duration::days(32))
}

// ----- Key rotation (DNK-40) -----------------------------------------------

/// Records still sealed with a key other than the current one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyUsage {
    pub key_id: String,
    pub records: i64,
    /// Whether `DONKA_DECISION_LOG_PREVIOUS_KEYS` holds this key.
    pub configured: bool,
}

/// What re-sealing reads of a request sent from Fieldkit.
/// A Runtime token Studio verifies requests with, as sealed (DNK-82).
#[derive(sqlx::FromRow)]
struct SealedToken {
    token_id: Uuid,
    project_id: Uuid,
    key_id: String,
    nonce: Vec<u8>,
    sealed: Vec<u8>,
}

#[derive(sqlx::FromRow)]
struct SealedRequest {
    id: Uuid,
    project_id: Uuid,
    key_id: String,
    nonce: Vec<u8>,
    payload: Vec<u8>,
}

/// What re-sealing reads of a record.
#[derive(sqlx::FromRow)]
struct SealedRow {
    id: Uuid,
    evaluated_at: DateTime<Utc>,
    project_id: Uuid,
    key_id: String,
    nonce: Vec<u8>,
    payload: Vec<u8>,
}

impl DecisionLog {
    /// The id of the key new records are sealed with.
    pub fn key_id(&self) -> &str {
        self.cipher.key_id()
    }

    /// For each key other than the current one, configured or still sealing
    /// records, how many records it seals.
    pub async fn previous_key_usage(&self) -> Result<Vec<KeyUsage>, DecisionLogError> {
        // The keys in use, one index probe per key (a skip scan): the table can
        // hold years of records and this runs at every start.
        let keys: Vec<String> = sqlx::query_scalar(
            "WITH RECURSIVE used(key_id) AS ( \
                 SELECT min(key_id) FROM decision_records \
                 UNION ALL \
                 SELECT (SELECT min(key_id) FROM decision_records WHERE key_id > used.key_id) \
                 FROM used WHERE used.key_id IS NOT NULL \
             ) SELECT key_id FROM used WHERE key_id IS NOT NULL \
             UNION SELECT DISTINCT key_id FROM intake_requests \
             UNION SELECT DISTINCT key_id FROM verification_tokens",
        )
        .fetch_all(&self.pool)
        .await?;
        let mut rows = Vec::new();
        for key_id in keys.into_iter().filter(|key| key != self.cipher.key_id()) {
            // Requests sent from Fieldkit (DNK-93) are sealed with the same keys.
            let records: i64 = sqlx::query_scalar(
                "SELECT (SELECT count(*) FROM decision_records WHERE key_id = $1) \
                      + (SELECT count(*) FROM intake_requests WHERE key_id = $1) \
                      + (SELECT count(*) FROM verification_tokens WHERE key_id = $1)",
            )
            .bind(&key_id)
            .fetch_one(&self.pool)
            .await?;
            rows.push((key_id, records));
        }
        let configured = self.cipher.previous_key_ids();
        let mut usage: Vec<KeyUsage> = rows
            .into_iter()
            .map(|(key_id, records)| KeyUsage {
                configured: configured.contains(&key_id),
                key_id,
                records,
            })
            .collect();
        // A previous key no record uses any more can be removed.
        for key_id in configured {
            if !usage.iter().any(|key| key.key_id == key_id) {
                usage.push(KeyUsage {
                    key_id,
                    records: 0,
                    configured: true,
                });
            }
        }
        usage.sort_by(|a, b| a.key_id.cmp(&b.key_id));
        Ok(usage)
    }

    /// Re-seals up to `limit` records sealed with one of the previous keys with the
    /// current one, in one transaction that also records, per project, how many were
    /// re-sealed. Returns how many; zero once none is left. Stopping between
    /// batches loses nothing: the next call starts with the records left.
    pub async fn reseal_batch(&self, limit: i64) -> Result<u64, DecisionLogError> {
        let mut tx = self.pool.begin().await?;
        // The guard on decision_records lets this transaction, and only it,
        // replace a record's key, nonce and payload.
        sqlx::query("SELECT set_config('donka.reseal', 'on', true)")
            .execute(&mut *tx)
            .await?;
        let rows: Vec<SealedRow> = sqlx::query_as(
            // Through the (key_id, id) index: each batch reads only records
            // still to re-seal, however many came before.
            "SELECT id, evaluated_at, project_id, key_id, nonce, payload FROM decision_records \
             WHERE key_id = ANY($1) ORDER BY key_id, id LIMIT $2 FOR UPDATE SKIP LOCKED",
        )
        .bind(self.cipher.previous_key_ids())
        .bind(limit)
        .fetch_all(&mut *tx)
        .await?;

        let mut projects: BTreeMap<Uuid, (u64, BTreeSet<String>)> = BTreeMap::new();
        for row in rows {
            let (id, key_id) = (row.id, row.key_id);
            let plaintext = self.cipher.open(
                id,
                &donka_shared::cipher::Sealed {
                    key_id: key_id.clone(),
                    nonce: row.nonce,
                    ciphertext: row.payload,
                },
            )?;
            let sealed = self.cipher.seal(id, &plaintext)?;
            sqlx::query(
                // The evaluation time names the record's partition.
                "UPDATE decision_records SET key_id = $3, nonce = $4, payload = $5 \
                 WHERE id = $1 AND evaluated_at = $2",
            )
            .bind(id)
            .bind(row.evaluated_at)
            .bind(&sealed.key_id)
            .bind(&sealed.nonce)
            .bind(&sealed.ciphertext)
            .execute(&mut *tx)
            .await?;
            let entry = projects.entry(row.project_id).or_default();
            entry.0 += 1;
            entry.1.insert(key_id);
        }
        // Then requests sent from Fieldkit (DNK-93), within what is left of the batch.
        let left =
            limit - i64::try_from(projects.values().map(|p| p.0).sum::<u64>()).unwrap_or(limit);
        let requests: Vec<SealedRequest> = sqlx::query_as(
            "SELECT id, project_id, key_id, nonce, payload FROM intake_requests \
             WHERE key_id = ANY($1) ORDER BY key_id, id LIMIT $2 FOR UPDATE SKIP LOCKED",
        )
        .bind(self.cipher.previous_key_ids())
        .bind(left.max(0))
        .fetch_all(&mut *tx)
        .await?;
        for SealedRequest {
            id,
            project_id,
            key_id,
            nonce,
            payload: ciphertext,
        } in requests
        {
            let plaintext = self.cipher.open(
                id,
                &donka_shared::cipher::Sealed {
                    key_id: key_id.clone(),
                    nonce,
                    ciphertext,
                },
            )?;
            let sealed = self.cipher.seal(id, &plaintext)?;
            sqlx::query(
                "UPDATE intake_requests SET key_id = $2, nonce = $3, payload = $4 WHERE id = $1",
            )
            .bind(id)
            .bind(&sealed.key_id)
            .bind(&sealed.nonce)
            .bind(&sealed.ciphertext)
            .execute(&mut *tx)
            .await?;
            let entry = projects.entry(project_id).or_default();
            entry.0 += 1;
            entry.1.insert(key_id);
        }

        // Then the Runtime tokens Studio verifies requests with (DNK-82), sealed with the same keys.
        let left =
            limit - i64::try_from(projects.values().map(|p| p.0).sum::<u64>()).unwrap_or(limit);
        let tokens: Vec<SealedToken> = sqlx::query_as(
            "SELECT token_id, project_id, key_id, nonce, sealed FROM verification_tokens \
             WHERE key_id = ANY($1) ORDER BY key_id, token_id LIMIT $2 FOR UPDATE SKIP LOCKED",
        )
        .bind(self.cipher.previous_key_ids())
        .bind(left.max(0))
        .fetch_all(&mut *tx)
        .await?;
        for SealedToken {
            token_id,
            project_id,
            key_id,
            nonce,
            sealed: ciphertext,
        } in tokens
        {
            let plaintext = self.cipher.open(
                token_id,
                &donka_shared::cipher::Sealed {
                    key_id: key_id.clone(),
                    nonce,
                    ciphertext,
                },
            )?;
            let sealed = self.cipher.seal(token_id, &plaintext)?;
            sqlx::query(
                "UPDATE verification_tokens SET key_id = $2, nonce = $3, sealed = $4 \
                 WHERE token_id = $1",
            )
            .bind(token_id)
            .bind(&sealed.key_id)
            .bind(&sealed.nonce)
            .bind(&sealed.ciphertext)
            .execute(&mut *tx)
            .await?;
            let entry = projects.entry(project_id).or_default();
            entry.0 += 1;
            entry.1.insert(key_id);
        }

        let mut resealed = 0;
        for (project, (records, from)) in projects {
            donka_audit::record(
                &mut tx,
                Event::new(self.clock.now(), None, Action::DecisionLogResealed)
                    .in_project(project)
                    .with_details(json!({
                        "records": records,
                        "fromKeys": from,
                        "toKey": self.cipher.key_id(),
                    })),
            )
            .await?;
            resealed += records;
        }
        tx.commit().await?;
        Ok(resealed)
    }
}

/// Checks a settings change as [`DecisionLog::update_settings`] will.
pub fn check_settings(change: &SettingsChange) -> Result<(), DecisionLogError> {
    if let Some(Some(field)) = &change.outcome_field {
        let field = field.trim();
        if !field.is_empty() && !valid_field_path(field) {
            return Err(DecisionLogError::InvalidOutcomeField);
        }
    }
    if let Some(fields) = &change.redacted_fields {
        normalize_fields(fields.clone())?;
    }
    Ok(())
}

/// ` <project id> AND …` for each filter that is set.
fn push_filter(query: &mut sqlx::QueryBuilder<sqlx::Postgres>, access: &Access, filter: &Filter) {
    query.push_bind(access.project_id());
    if let Some(reference) = &filter.reference {
        query.push(" AND reference = ").push_bind(reference.clone());
    }
    if let Some(batch_id) = filter.batch_id {
        query.push(" AND batch_id = ").push_bind(batch_id);
    }
    if let Some(key) = &filter.decision_key {
        query.push(" AND decision_key = ").push_bind(key.clone());
    }
    if let Some(outcome) = &filter.outcome {
        query.push(" AND outcome = ").push_bind(outcome.clone());
    }
    if let Some(environment) = filter.environment {
        query
            .push(" AND environment = ")
            .push_bind(environment.as_str());
    }
    if let Some(status) = filter.status {
        query.push(" AND status = ").push_bind(status);
    }
    if let Some(from) = filter.from {
        query.push(" AND evaluated_at >= ").push_bind(from);
    }
    if let Some(to) = filter.to {
        query.push(" AND evaluated_at < ").push_bind(to);
    }
}

fn require_admin(actor: &User) -> Result<(), DecisionLogError> {
    if actor.is_admin {
        Ok(())
    } else {
        Err(DecisionLogError::NotAdministrator)
    }
}

/// `decision`, `result.band`: field names joined by dots.
fn valid_field_path(path: &str) -> bool {
    path.chars().count() <= MAX_TEXT_CHARS
        && path.split('.').all(|part| {
            part.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
}

/// The project's settings; `lock` holds them for the transaction's update.
async fn stored_settings(
    conn: &mut sqlx::PgConnection,
    project: Uuid,
    lock: bool,
) -> Result<Settings, sqlx::Error> {
    let row: Option<(Option<String>, Vec<String>)> = sqlx::query_as(sql(format!(
        "SELECT outcome_field, redacted_fields FROM decision_log_settings WHERE project_id = $1{}",
        if lock { " FOR UPDATE" } else { "" }
    )))
    .bind(project)
    .fetch_optional(conn)
    .await?;
    Ok(row
        .map(|(outcome_field, redacted_fields)| Settings {
            outcome_field,
            redacted_fields,
        })
        .unwrap_or_default())
}

fn settings_details(settings: &Settings) -> Value {
    json!({
        "outcomeField": settings.outcome_field,
        "redactedFields": settings.redacted_fields,
    })
}

/// Trims, checks and removes duplicates, keeping the order given.
fn normalize_fields(fields: Vec<String>) -> Result<Vec<String>, DecisionLogError> {
    let mut kept: Vec<String> = Vec::new();
    for field in fields {
        let field = field.trim().to_owned();
        if field.is_empty() || !valid_field_path(&field) {
            return Err(DecisionLogError::InvalidRedactedFields);
        }
        if !kept.contains(&field) {
            kept.push(field);
        }
    }
    if kept.len() > MAX_REDACTED_FIELDS {
        return Err(DecisionLogError::InvalidRedactedFields);
    }
    Ok(kept)
}

/// The payload without the `fields` (dotted paths): removed from what the
/// decision read and answered, and from what each node of the trace received
/// and returned. Values the engine traced under an expression naming a field
/// (a decision table's `reference_map`) go too.
pub fn redact(payload: Payload, fields: &[String]) -> Payload {
    if fields.is_empty() {
        return payload;
    }
    let paths: Vec<Vec<&str>> = fields.iter().map(|f| f.split('.').collect()).collect();
    let strip = |mut value: Value| {
        for path in &paths {
            remove_path(&mut value, path);
        }
        value
    };
    let trace = payload.trace.map(|mut trace| {
        if let Some(nodes) = trace.as_object_mut() {
            for node in nodes.values_mut() {
                for key in ["input", "output", "traceData"] {
                    if let Some(part) = node.get_mut(key) {
                        *part = strip(part.take());
                    }
                }
                if let Some(map) = node
                    .pointer_mut("/traceData/reference_map")
                    .and_then(Value::as_object_mut)
                {
                    map.retain(|expression, _| !names_field(expression, fields));
                }
            }
        }
        trace
    });
    Payload {
        input: strip(payload.input),
        output: payload.output.map(strip),
        error: payload.error,
        trace,
    }
}

fn remove_path(value: &mut Value, path: &[&str]) {
    match value {
        // A path through a list applies to each of its items.
        Value::Array(items) => {
            for item in items {
                remove_path(item, path);
            }
        }
        Value::Object(object) => match path {
            [] => {}
            [last] => {
                object.remove(*last);
            }
            [first, rest @ ..] => {
                if let Some(child) = object.get_mut(*first) {
                    remove_path(child, rest);
                }
            }
        },
        _ => {}
    }
}

/// Whether an expression is a redacted field or something inside it.
fn names_field(expression: &str, fields: &[String]) -> bool {
    let expression = expression.trim();
    fields.iter().any(|field| {
        expression == field
            || expression
                .strip_prefix(field.as_str())
                .is_some_and(|rest| rest.starts_with(['.', '[']))
    })
}

/// A replay's failure as the record shows one: the engine's own error document.
fn runtime_error(err: RuntimeError) -> Value {
    match err {
        RuntimeError::Evaluation { details } => details,
        other => json!({ "message": other.to_string() }),
    }
}

pub(crate) fn sql(text: String) -> sqlx::AssertSqlSafe<String> {
    sqlx::AssertSqlSafe(text)
}

#[cfg(test)]
mod tests;
