//! Verification at the branch (DNK-82): once an applicant comes in, an officer checks their
//! documents and the core banking data, and the release decides again on the verified values.
//!
//! Studio never calls an outside service itself: the environment's Runtime does, as it does for
//! every decision, with the connectors and secrets it holds. An owner names, per product
//! (decision key), the decision that finds a customer by customer number, the decision that
//! screens the applicant (sanctions, politically exposed persons), the documents asked for, the
//! gap that sends a request to review and whether an override needs a second person. Saving the
//! settings issues the Runtime token Studio calls the Runtime with, sealed like a record.
//!
//! What was verified (the customer number, the core banking answer, the verified values, the
//! documents, the screening, the verified result, the gaps and the override's reason) is sealed
//! in the request's payload with its answers; only where the verification stands is in clear.
//! A screening match stops the evaluation and sends the request to compliance: nothing is ever
//! sent back to the applicant, so they are not told.

use crate::intake::IntakePayload;
use crate::queue::Outcome;
use crate::{DecisionLog, DecisionLogError, EnvironmentName};
use chrono::{DateTime, NaiveDate, Utc};
use donka_audit::{Action, Event};
use donka_identity::Locale;
use donka_project::{Access, Role};
use donka_release::Environment;
use donka_shared::cipher::{CipherError, Sealed};
use donka_shared::pdf::{date, Pdf, Style};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::fmt;
use std::time::Duration;
use uuid::Uuid;

/// The most documents a product's checklist may list.
pub const MAX_CHECKLIST_ITEMS: usize = 30;
/// The longest document key and label.
pub const MAX_LABEL_CHARS: usize = 120;
/// The longest override reason.
pub const MAX_REASON_CHARS: usize = 2000;
/// The longest customer number.
pub const MAX_CUSTOMER_NUMBER_CHARS: usize = 64;
/// The most the verified values may weigh, as JSON.
pub const MAX_VERIFIED_BYTES: usize = 128 * 1024;
/// The gap that sends a request to review, unless an owner sets another.
pub const DEFAULT_GAP_PERCENT: i32 = 10;
/// How long Studio waits for the Runtime.
pub const RUNTIME_TIMEOUT: Duration = Duration::from_secs(20);
/// The name the Runtime token Studio calls the Runtime with is listed under.
pub const TOKEN_NAME: &str = "Studio verification";

/// Where each environment's Runtime answers, as Studio reaches it
/// (`DONKA_RUNTIME_URL_STAGING`, `DONKA_RUNTIME_URL_PRODUCTION`).
#[derive(Debug, Clone, Default)]
pub struct RuntimeAddresses {
    staging: Option<String>,
    production: Option<String>,
}

impl RuntimeAddresses {
    pub fn new(staging: Option<String>, production: Option<String>) -> Self {
        let clean = |url: Option<String>| {
            url.map(|url| url.trim().trim_end_matches('/').to_owned())
                .filter(|url| !url.is_empty())
        };
        Self {
            staging: clean(staging),
            production: clean(production),
        }
    }

    pub fn get(&self, environment: Environment) -> Option<&str> {
        match environment {
            Environment::Staging => self.staging.as_deref(),
            Environment::Production => self.production.as_deref(),
        }
    }

    fn configured(&self) -> impl Iterator<Item = Environment> + '_ {
        [Environment::Staging, Environment::Production]
            .into_iter()
            .filter(|environment| self.get(*environment).is_some())
    }
}

/// One document a product asks for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChecklistItem {
    /// A short name the officer's record refers to, e.g. `payslip`.
    pub key: String,
    /// What the officer reads, e.g. "Last three payslips".
    pub label: String,
    /// Without it, the request goes to review.
    #[serde(default)]
    pub required: bool,
    /// It has an expiry date, which the officer records; an expired one counts as missing.
    #[serde(default)]
    pub expires: bool,
}

/// How a product's requests are verified.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerificationSettings {
    pub decision_key: String,
    pub checklist: Vec<ChecklistItem>,
    /// A declared number further than this from the verified one, in percent, is a gap that
    /// sends the request to review.
    pub gap_percent: i32,
    /// An override needs a second person.
    pub second_person: bool,
    /// The decision that finds a customer in the core banking system by customer number.
    pub lookup_decision: Option<String>,
    /// The decision that screens the applicant before the evaluation.
    pub screening_decision: Option<String>,
    /// When an owner last saved them; `None` for the defaults.
    pub updated_at: Option<DateTime<Utc>>,
}

impl VerificationSettings {
    fn defaults(decision_key: &str) -> Self {
        Self {
            decision_key: decision_key.to_owned(),
            checklist: Vec::new(),
            gap_percent: DEFAULT_GAP_PERCENT,
            second_person: false,
            lookup_decision: None,
            screening_decision: None,
            updated_at: None,
        }
    }
}

#[derive(sqlx::FromRow)]
struct SettingsRow {
    decision_key: String,
    checklist: sqlx::types::Json<Vec<ChecklistItem>>,
    gap_percent: i32,
    second_person: bool,
    lookup_decision: Option<String>,
    screening_decision: Option<String>,
    updated_at: DateTime<Utc>,
}

impl From<SettingsRow> for VerificationSettings {
    fn from(row: SettingsRow) -> Self {
        Self {
            decision_key: row.decision_key,
            checklist: row.checklist.0,
            gap_percent: row.gap_percent,
            second_person: row.second_person,
            lookup_decision: row.lookup_decision,
            screening_decision: row.screening_decision,
            updated_at: Some(row.updated_at),
        }
    }
}

macro_rules! text_enum {
    ($(#[$meta:meta])* $name:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum $name { $($variant),+ }

        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            pub fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $text),+ }
            }

            pub fn parse(text: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|value| value.as_str() == text)
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.as_str())
            }
        }
    };
}

text_enum! {
    /// Where a request's verification stands.
    VerificationState {
        Review => "review",
        Passed => "passed",
        Compliance => "compliance",
        PendingConfirmation => "pending_confirmation",
        Overridden => "overridden",
    }
}

/// What the officer recorded about one document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentCheck {
    pub key: String,
    pub received: bool,
    #[serde(default)]
    pub expires_on: Option<NaiveDate>,
}

/// A field whose verified value differs from the declared one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Gap {
    /// The field, as a dotted path, e.g. `applicant.monthlyIncome`.
    pub path: String,
    pub declared: Value,
    pub verified: Value,
    /// How far apart two numbers are, in percent of the declared one; `None` for other values.
    pub percent: Option<f64>,
    /// Further apart than the product allows: the request goes to review.
    pub exceeds: bool,
}

/// What is sealed with a request once an officer starts verifying it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VerificationRecord {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub customer_number: Option<String>,
    /// What the core banking system answered for the customer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lookup: Option<Value>,
    /// The values the officer verified, as the release reads them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verified: Option<Value>,
    #[serde(default)]
    pub documents: Vec<DocumentCheck>,
    /// What the screening decision answered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screening: Option<Value>,
    /// What the release answered on the verified values.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    /// The release the Runtime evaluated them with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_id: Option<String>,
    #[serde(default)]
    pub gaps: Vec<Gap>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub override_reason: Option<String>,
}

/// A request's verification, as a member opens the request.
#[derive(Debug, Clone, PartialEq)]
pub struct Verification {
    pub state: Option<VerificationState>,
    pub verified_at: Option<DateTime<Utc>>,
    pub verified_by: Option<Uuid>,
    pub override_outcome: Option<Outcome>,
    pub override_by: Option<Uuid>,
    pub override_at: Option<DateTime<Utc>>,
    pub override_confirmed_by: Option<Uuid>,
    pub override_confirmed_at: Option<DateTime<Utc>>,
    pub record: VerificationRecord,
    /// The documents asked for that are missing or expired.
    pub missing_documents: Vec<String>,
}

/// What the core banking system answered for a customer number.
#[derive(Debug, Clone, PartialEq)]
pub struct Lookup {
    /// Whether the decision found the customer (it answered fields).
    pub found: bool,
    /// The fields it answered, shaped like the request's answers, to prefill the verified values.
    pub fields: Value,
}

#[derive(sqlx::FromRow)]
struct VerificationRow {
    project_id: Uuid,
    reference: String,
    decision_key: String,
    release_id: Uuid,
    environment: String,
    received_at: DateTime<Utc>,
    verification_state: Option<String>,
    verified_at: Option<DateTime<Utc>>,
    verified_by: Option<Uuid>,
    override_outcome: Option<String>,
    override_by: Option<Uuid>,
    override_at: Option<DateTime<Utc>>,
    override_confirmed_by: Option<Uuid>,
    override_confirmed_at: Option<DateTime<Utc>>,
    key_id: String,
    nonce: Vec<u8>,
    payload: Vec<u8>,
}

const VERIFICATION_COLUMNS: &str = "project_id, reference, decision_key, release_id, environment, \
     received_at, verification_state, verified_at, verified_by, override_outcome, override_by, \
     override_at, override_confirmed_by, override_confirmed_at, key_id, nonce, payload";

/// Whether `key` reads as a decision key: 1 to 200 characters, not only spaces.
fn decision_key_ok(key: &str) -> bool {
    !key.trim().is_empty() && key.chars().count() <= 200 && !key.contains(['?', '#'])
}

fn label_ok(text: &str) -> bool {
    !text.trim().is_empty() && text.chars().count() <= MAX_LABEL_CHARS
}

/// Checks settings as [`DecisionLog::save_verification_settings`] will.
pub fn check_settings(settings: &VerificationSettings) -> Result<(), DecisionLogError> {
    let keys: BTreeSet<&str> = settings
        .checklist
        .iter()
        .map(|item| item.key.trim())
        .collect();
    let ok = decision_key_ok(&settings.decision_key)
        && (0..=1000).contains(&settings.gap_percent)
        && settings.checklist.len() <= MAX_CHECKLIST_ITEMS
        && keys.len() == settings.checklist.len()
        && settings
            .checklist
            .iter()
            .all(|item| label_ok(&item.key) && label_ok(&item.label))
        && settings
            .lookup_decision
            .as_deref()
            .is_none_or(decision_key_ok)
        && settings
            .screening_decision
            .as_deref()
            .is_none_or(decision_key_ok);
    if ok {
        Ok(())
    } else {
        Err(DecisionLogError::InvalidVerificationSettings)
    }
}

/// The fields whose verified value differs from the declared one. Only fields the applicant
/// declared and the officer verified count; a number further than `gap_percent` from the
/// declared one, or any other value that differs, exceeds the gap allowed.
pub fn gaps(declared: &Value, verified: &Value, gap_percent: i32) -> Vec<Gap> {
    fn walk(declared: &Value, verified: &Value, path: &str, limit: f64, out: &mut Vec<Gap>) {
        if let (Value::Object(declared), Value::Object(verified)) = (declared, verified) {
            for (key, value) in declared {
                let path = if path.is_empty() {
                    key.clone()
                } else {
                    format!("{path}.{key}")
                };
                if let Some(other) = verified.get(key) {
                    walk(value, other, &path, limit, out);
                }
            }
            return;
        }
        if declared == verified {
            return;
        }
        let (percent, exceeds) = match (declared.as_f64(), verified.as_f64()) {
            (Some(d), Some(v)) if (d - v).abs() < f64::EPSILON => return,
            (Some(d), Some(v)) => {
                let percent = if d == 0.0 {
                    f64::INFINITY
                } else {
                    ((v - d) / d).abs() * 100.0
                };
                (
                    percent
                        .is_finite()
                        .then_some((percent * 10.0).round() / 10.0),
                    percent > limit,
                )
            }
            _ => (None, true),
        };
        out.push(Gap {
            path: path.to_owned(),
            declared: declared.clone(),
            verified: verified.clone(),
            percent,
            exceeds,
        });
    }
    let mut out = Vec::new();
    walk(declared, verified, "", f64::from(gap_percent), &mut out);
    out
}

/// The documents asked for that are missing, or past their expiry date on `today`.
pub fn missing_documents(
    checklist: &[ChecklistItem],
    documents: &[DocumentCheck],
    today: NaiveDate,
) -> Vec<String> {
    checklist
        .iter()
        .filter(|item| item.required)
        .filter(|item| {
            let held = documents.iter().find(|doc| doc.key == item.key);
            !held.is_some_and(|doc| {
                doc.received && (!item.expires || doc.expires_on.is_some_and(|on| on >= today))
            })
        })
        .map(|item| item.key.clone())
        .collect()
}

/// Whether the screening decision found a match: it answers `hit: true`.
fn screening_hit(result: &Value) -> bool {
    result.get("hit").and_then(Value::as_bool).unwrap_or(false)
}

/// The fields a lookup answered, without its `found` flag; found when any remains.
fn lookup_fields(result: &Value) -> Lookup {
    let mut fields = result.clone();
    let flag = fields
        .as_object_mut()
        .and_then(|fields| fields.remove("found"))
        .and_then(|found| found.as_bool());
    let has_fields = fields.as_object().is_some_and(|fields| !fields.is_empty());
    Lookup {
        found: flag.unwrap_or(has_fields) && has_fields,
        fields,
    }
}

impl DecisionLog {
    // ----- Settings (owners) ------------------------------------------------------------

    /// Every product's settings an owner saved (any member).
    pub async fn verification_settings_list(
        &self,
        access: &Access,
    ) -> Result<Vec<VerificationSettings>, DecisionLogError> {
        let rows: Vec<SettingsRow> = sqlx::query_as(
            "SELECT decision_key, checklist, gap_percent, second_person, lookup_decision, \
             screening_decision, updated_at FROM verification_settings WHERE project_id = $1 \
             ORDER BY decision_key",
        )
        .bind(access.project_id())
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(Into::into).collect())
    }

    /// A product's settings, or the defaults when no owner saved any (any member).
    pub async fn verification_settings(
        &self,
        access: &Access,
        decision_key: &str,
    ) -> Result<VerificationSettings, DecisionLogError> {
        let row: Option<SettingsRow> = sqlx::query_as(
            "SELECT decision_key, checklist, gap_percent, second_person, lookup_decision, \
             screening_decision, updated_at FROM verification_settings \
             WHERE project_id = $1 AND decision_key = $2",
        )
        .bind(access.project_id())
        .bind(decision_key)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map_or_else(|| VerificationSettings::defaults(decision_key), Into::into))
    }

    /// Saves a product's settings (owners), and issues the Runtime token Studio calls each
    /// configured environment's Runtime with when it has none, or only a revoked one. Audited.
    pub async fn save_verification_settings(
        &self,
        access: &Access,
        settings: VerificationSettings,
    ) -> Result<VerificationSettings, DecisionLogError> {
        access.require(Role::Owner)?;
        let settings = VerificationSettings {
            decision_key: settings.decision_key.trim().to_owned(),
            checklist: settings
                .checklist
                .into_iter()
                .map(|item| ChecklistItem {
                    key: item.key.trim().to_owned(),
                    label: item.label.trim().to_owned(),
                    ..item
                })
                .collect(),
            lookup_decision: settings
                .lookup_decision
                .map(|key| key.trim().to_owned())
                .filter(|key| !key.is_empty()),
            screening_decision: settings
                .screening_decision
                .map(|key| key.trim().to_owned())
                .filter(|key| !key.is_empty()),
            ..settings
        };
        check_settings(&settings)?;
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        let row: SettingsRow = sqlx::query_as(
            "INSERT INTO verification_settings (project_id, decision_key, checklist, gap_percent, \
             second_person, lookup_decision, screening_decision, updated_by, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) \
             ON CONFLICT (project_id, decision_key) DO UPDATE SET checklist = $3, \
             gap_percent = $4, second_person = $5, lookup_decision = $6, \
             screening_decision = $7, updated_by = $8, updated_at = $9 \
             RETURNING decision_key, checklist, gap_percent, second_person, lookup_decision, \
             screening_decision, updated_at",
        )
        .bind(access.project_id())
        .bind(&settings.decision_key)
        .bind(sqlx::types::Json(&settings.checklist))
        .bind(settings.gap_percent)
        .bind(settings.second_person)
        .bind(&settings.lookup_decision)
        .bind(&settings.screening_decision)
        .bind(access.user_id())
        .bind(now)
        .fetch_one(&mut *tx)
        .await?;
        donka_audit::record(
            &mut tx,
            Event::new(
                now,
                Some(access.user_id()),
                Action::VerificationSettingsChanged,
            )
            .in_project(access.project_id())
            .with_details(json!({
                "decisionKey": settings.decision_key,
                "documents": settings.checklist.len(),
                "gapPercent": settings.gap_percent,
                "secondPerson": settings.second_person,
                "lookupDecision": settings.lookup_decision,
                "screeningDecision": settings.screening_decision,
            })),
        )
        .await?;
        tx.commit().await?;
        for environment in self.runtimes.configured().collect::<Vec<_>>() {
            if self
                .verification_token(access.project_id(), environment)
                .await?
                .is_none()
            {
                let issued = self
                    .releases
                    .issue_token(access, environment, TOKEN_NAME)
                    .await?;
                let sealed = self
                    .cipher
                    .seal(issued.details.id, issued.token.as_bytes())?;
                sqlx::query(
                    "INSERT INTO verification_tokens (project_id, environment, token_id, key_id, \
                     nonce, sealed) VALUES ($1, $2, $3, $4, $5, $6) \
                     ON CONFLICT (project_id, environment) DO UPDATE SET token_id = $3, \
                     key_id = $4, nonce = $5, sealed = $6",
                )
                .bind(access.project_id())
                .bind(environment.as_str())
                .bind(issued.details.id)
                .bind(&sealed.key_id)
                .bind(&sealed.nonce)
                .bind(&sealed.ciphertext)
                .execute(&self.pool)
                .await?;
            }
        }
        Ok(row.into())
    }

    /// The live token Studio calls `environment`'s Runtime with for a project, if any.
    async fn verification_token(
        &self,
        project_id: Uuid,
        environment: Environment,
    ) -> Result<Option<String>, DecisionLogError> {
        let row: Option<(Uuid, String, Vec<u8>, Vec<u8>)> = sqlx::query_as(
            "SELECT v.token_id, v.key_id, v.nonce, v.sealed FROM verification_tokens v \
             JOIN runtime_tokens t ON t.id = v.token_id \
             WHERE v.project_id = $1 AND v.environment = $2 AND t.revoked_at IS NULL",
        )
        .bind(project_id)
        .bind(environment.as_str())
        .fetch_optional(&self.pool)
        .await?;
        let Some((token_id, key_id, nonce, ciphertext)) = row else {
            return Ok(None);
        };
        let plaintext = self.cipher.open(
            token_id,
            &Sealed {
                key_id,
                nonce,
                ciphertext,
            },
        )?;
        Ok(Some(
            String::from_utf8(plaintext).map_err(|_| CipherError::Corrupt)?,
        ))
    }

    // ----- A request's verification (editors and owners) -------------------------------------

    async fn load(
        &self,
        tx: &mut sqlx::PgConnection,
        access: &Access,
        id: Uuid,
    ) -> Result<(VerificationRow, IntakePayload), DecisionLogError> {
        let row: VerificationRow = sqlx::query_as(crate::sql(format!(
            "SELECT {VERIFICATION_COLUMNS} FROM intake_requests \
             WHERE project_id = $1 AND id = $2 FOR UPDATE"
        )))
        .bind(access.project_id())
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(DecisionLogError::RequestNotFound)?;
        let payload = self.open_payload(
            id,
            row.key_id.clone(),
            row.nonce.clone(),
            row.payload.clone(),
        )?;
        Ok((row, payload))
    }

    async fn store(
        &self,
        tx: &mut sqlx::PgConnection,
        id: Uuid,
        payload: &IntakePayload,
    ) -> Result<(), DecisionLogError> {
        let sealed = self.seal_payload(id, payload)?;
        sqlx::query(
            "UPDATE intake_requests SET key_id = $2, nonce = $3, payload = $4 WHERE id = $1",
        )
        .bind(id)
        .bind(&sealed.key_id)
        .bind(&sealed.nonce)
        .bind(&sealed.ciphertext)
        .execute(&mut *tx)
        .await?;
        Ok(())
    }

    /// Asks the request's environment's Runtime to evaluate `key` on `context`.
    async fn ask_runtime(
        &self,
        project_id: Uuid,
        environment: Environment,
        key: &str,
        reference: &str,
        context: &Value,
    ) -> Result<(Value, Option<String>), DecisionLogError> {
        let base = self
            .runtimes
            .get(environment)
            .ok_or(DecisionLogError::RuntimeNotConfigured)?;
        let token = self
            .verification_token(project_id, environment)
            .await?
            .ok_or(DecisionLogError::VerificationTokenMissing)?;
        let project_key: String = sqlx::query_scalar("SELECT key FROM projects WHERE id = $1")
            .bind(project_id)
            .fetch_one(&self.pool)
            .await?;
        let mut url = reqwest::Url::parse(base)
            .map_err(|_| DecisionLogError::RuntimeUnavailable("its address is not a URL".into()))?;
        url.path_segments_mut()
            .map_err(|()| DecisionLogError::RuntimeUnavailable("its address is not a URL".into()))?
            .pop_if_empty()
            .extend(["api", "projects", &project_key, "evaluate"])
            .extend(key.split('/'));
        let response = self
            .http
            .post(url)
            .timeout(RUNTIME_TIMEOUT)
            .header("X-Access-Token", token)
            .header("X-Donka-Reference", reference)
            .json(&json!({ "context": context }))
            .send()
            .await
            .map_err(|err| DecisionLogError::RuntimeUnavailable(err.without_url().to_string()))?;
        let status = response.status();
        if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
            return Err(DecisionLogError::VerificationTokenRefused);
        }
        if status == reqwest::StatusCode::NOT_FOUND {
            return Err(DecisionLogError::DecisionNotServed(key.to_owned()));
        }
        let body: Value = response.json().await.unwrap_or(Value::Null);
        if !status.is_success() {
            let message = body
                .get("message")
                .and_then(Value::as_str)
                .map_or_else(|| status.to_string(), str::to_owned);
            return Err(DecisionLogError::EvaluationRefused(message));
        }
        let release = body
            .pointer("/details/releaseId")
            .and_then(Value::as_str)
            .map(str::to_owned);
        Ok((body.get("result").cloned().unwrap_or(Value::Null), release))
    }

    /// Finds a customer in the core banking system by customer number, through the product's
    /// lookup decision (editors and owners). The fields it answers prefill the verified values;
    /// a customer found is kept with the request. Audited without the number.
    pub async fn look_up_customer(
        &self,
        access: &Access,
        id: Uuid,
        customer_number: &str,
    ) -> Result<Lookup, DecisionLogError> {
        access.require(Role::Editor)?;
        let customer_number = customer_number.trim();
        if customer_number.is_empty() || customer_number.chars().count() > MAX_CUSTOMER_NUMBER_CHARS
        {
            return Err(DecisionLogError::InvalidVerification);
        }
        let (row, _) = self
            .load(&mut *self.pool.acquire().await?, access, id)
            .await?;
        let settings = self
            .verification_settings(access, &row.decision_key)
            .await?;
        let lookup_decision = settings
            .lookup_decision
            .ok_or(DecisionLogError::LookupNotConfigured)?;
        let environment = EnvironmentName::try_from(row.environment.clone())
            .map_err(|_| CipherError::Corrupt)?
            .0;
        let (result, _) = self
            .ask_runtime(
                row.project_id,
                environment,
                &lookup_decision,
                &row.reference,
                &json!({ "customerNumber": customer_number }),
            )
            .await?;
        let lookup = lookup_fields(&result);
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        // Only a customer found is kept with the request: a wrong number leaves it as it was.
        if lookup.found {
            let (_, mut payload) = self.load(&mut tx, access, id).await?;
            let record = payload.verification.get_or_insert_with(Default::default);
            record.customer_number = Some(customer_number.to_owned());
            record.lookup = Some(lookup.fields.clone());
            self.store(&mut tx, id, &payload).await?;
        }
        donka_audit::record(
            &mut tx,
            Event::new(now, Some(access.user_id()), Action::IntakeCustomerLookedUp)
                .in_project(access.project_id())
                .with_details(json!({
                    "requestId": id,
                    "reference": row.reference,
                    "found": lookup.found,
                })),
        )
        .await?;
        tx.commit().await?;
        Ok(lookup)
    }

    /// Records the documents a request has, with their expiry dates (editors and owners). Each
    /// is one of the product's checklist. Audited.
    pub async fn record_documents(
        &self,
        access: &Access,
        id: Uuid,
        documents: Vec<DocumentCheck>,
    ) -> Result<Verification, DecisionLogError> {
        access.require(Role::Editor)?;
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        let (row, mut payload) = self.load(&mut tx, access, id).await?;
        let settings = self
            .verification_settings(access, &row.decision_key)
            .await?;
        let listed: BTreeSet<&str> = settings.checklist.iter().map(|i| i.key.as_str()).collect();
        let keys: BTreeSet<&str> = documents.iter().map(|d| d.key.as_str()).collect();
        if keys.len() != documents.len() || !keys.is_subset(&listed) {
            return Err(DecisionLogError::InvalidVerification);
        }
        let held = documents.iter().filter(|doc| doc.received).count();
        payload
            .verification
            .get_or_insert_with(Default::default)
            .documents = documents;
        self.store(&mut tx, id, &payload).await?;
        donka_audit::record(
            &mut tx,
            Event::new(now, Some(access.user_id()), Action::IntakeDocumentsRecorded)
                .in_project(access.project_id())
                .with_details(json!({
                    "requestId": id,
                    "reference": row.reference,
                    "received": held,
                })),
        )
        .await?;
        tx.commit().await?;
        self.verification(access, id).await
    }

    /// Screens the applicant and evaluates the verified values with the environment's Runtime
    /// (editors and owners). A screening match stops there and sends the request to compliance;
    /// otherwise the gaps with what was declared, and the documents missing or expired, decide
    /// whether it passes or goes to review. A new evaluation clears an earlier override. The
    /// request moves to in verification, which opens a file. Audited.
    pub async fn verify(
        &self,
        access: &Access,
        id: Uuid,
        verified: Value,
    ) -> Result<Verification, DecisionLogError> {
        access.require(Role::Editor)?;
        if !verified.is_object()
            || serde_json::to_vec(&verified).map_or(true, |json| json.len() > MAX_VERIFIED_BYTES)
        {
            return Err(DecisionLogError::InvalidVerification);
        }
        let (row, declared) = self
            .load(&mut *self.pool.acquire().await?, access, id)
            .await?;
        let settings = self
            .verification_settings(access, &row.decision_key)
            .await?;
        let environment = EnvironmentName::try_from(row.environment.clone())
            .map_err(|_| CipherError::Corrupt)?
            .0;
        let screening = match &settings.screening_decision {
            Some(key) => Some(
                self.ask_runtime(row.project_id, environment, key, &row.reference, &verified)
                    .await?
                    .0,
            ),
            None => None,
        };
        let hit = screening.as_ref().is_some_and(screening_hit);
        let evaluated = if hit {
            None
        } else {
            Some(
                self.ask_runtime(
                    row.project_id,
                    environment,
                    &row.decision_key,
                    &row.reference,
                    &verified,
                )
                .await?,
            )
        };
        let found_gaps = gaps(&declared.answers, &verified, settings.gap_percent);

        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        let (row, mut payload) = self.load(&mut tx, access, id).await?;
        let record = payload.verification.get_or_insert_with(Default::default);
        record.verified = Some(verified);
        record.screening = screening;
        record.gaps = found_gaps;
        record.override_reason = None;
        (record.result, record.release_id) = match evaluated {
            Some((result, release)) => (Some(result), release),
            None => (None, None),
        };
        let missing = missing_documents(&settings.checklist, &record.documents, now.date_naive());
        let gaps_over = record.gaps.iter().filter(|gap| gap.exceeds).count();
        let state = if hit {
            VerificationState::Compliance
        } else if gaps_over > 0 || !missing.is_empty() {
            VerificationState::Review
        } else {
            VerificationState::Passed
        };
        self.store(&mut tx, id, &payload).await?;
        sqlx::query(
            "UPDATE intake_requests SET verification_state = $2, verified_at = $3, \
             verified_by = $4, override_outcome = NULL, override_by = NULL, override_at = NULL, \
             override_confirmed_by = NULL, override_confirmed_at = NULL, \
             status = CASE WHEN status IN ('pre_qualified', 'contacted') THEN 'in_verification' \
                      ELSE status END, \
             contacted_at = coalesce(contacted_at, $3), \
             file_opened_at = coalesce(file_opened_at, $3) WHERE id = $1",
        )
        .bind(id)
        .bind(state.as_str())
        .bind(now)
        .bind(access.user_id())
        .execute(&mut *tx)
        .await?;
        let action = if hit {
            Action::IntakeScreeningHit
        } else {
            Action::IntakeRequestVerified
        };
        donka_audit::record(
            &mut tx,
            Event::new(now, Some(access.user_id()), action)
                .in_project(access.project_id())
                .with_details(json!({
                    "requestId": id,
                    "reference": row.reference,
                    "state": state.as_str(),
                    "gaps": gaps_over,
                    "missingDocuments": missing.len(),
                })),
        )
        .await?;
        tx.commit().await?;
        self.verification(access, id).await
    }

    /// Overrides a request's verified result with `outcome`, for a `reason` (editors and
    /// owners; only an owner overrides a screening match). When the product asks for a second
    /// person, the override waits for another member to confirm it. Audited.
    pub async fn override_verification(
        &self,
        access: &Access,
        id: Uuid,
        outcome: Outcome,
        reason: &str,
    ) -> Result<Verification, DecisionLogError> {
        access.require(Role::Editor)?;
        let reason = reason.trim();
        if reason.is_empty() || reason.chars().count() > MAX_REASON_CHARS {
            return Err(DecisionLogError::InvalidVerification);
        }
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        let (row, mut payload) = self.load(&mut tx, access, id).await?;
        let state = row
            .verification_state
            .as_deref()
            .and_then(VerificationState::parse);
        match state {
            Some(VerificationState::Review | VerificationState::Passed) => {}
            Some(VerificationState::Compliance) => access.require(Role::Owner)?,
            _ => return Err(DecisionLogError::NotOverridable),
        }
        let settings = self
            .verification_settings(access, &row.decision_key)
            .await?;
        let next = if settings.second_person {
            VerificationState::PendingConfirmation
        } else {
            VerificationState::Overridden
        };
        payload
            .verification
            .get_or_insert_with(Default::default)
            .override_reason = Some(reason.to_owned());
        self.store(&mut tx, id, &payload).await?;
        sqlx::query(
            "UPDATE intake_requests SET verification_state = $2, override_outcome = $3, \
             override_by = $4, override_at = $5, override_confirmed_by = NULL, \
             override_confirmed_at = NULL WHERE id = $1",
        )
        .bind(id)
        .bind(next.as_str())
        .bind(outcome.as_str())
        .bind(access.user_id())
        .bind(now)
        .execute(&mut *tx)
        .await?;
        donka_audit::record(
            &mut tx,
            Event::new(now, Some(access.user_id()), Action::IntakeRequestOverridden)
                .in_project(access.project_id())
                .with_details(json!({
                    "requestId": id,
                    "reference": row.reference,
                    "from": row.verification_state,
                    "outcome": outcome.as_str(),
                    "secondPerson": settings.second_person,
                })),
        )
        .await?;
        tx.commit().await?;
        self.verification(access, id).await
    }

    /// Confirms an override waiting for a second person (editors and owners other than the one
    /// who made it). Audited.
    pub async fn confirm_override(
        &self,
        access: &Access,
        id: Uuid,
    ) -> Result<Verification, DecisionLogError> {
        access.require(Role::Editor)?;
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        let (row, _) = self.load(&mut tx, access, id).await?;
        if row.verification_state.as_deref()
            != Some(VerificationState::PendingConfirmation.as_str())
        {
            return Err(DecisionLogError::NothingToConfirm);
        }
        if row.override_by == Some(access.user_id()) {
            return Err(DecisionLogError::SecondPersonNeeded);
        }
        sqlx::query(
            "UPDATE intake_requests SET verification_state = 'overridden', \
             override_confirmed_by = $2, override_confirmed_at = $3 WHERE id = $1",
        )
        .bind(id)
        .bind(access.user_id())
        .bind(now)
        .execute(&mut *tx)
        .await?;
        donka_audit::record(
            &mut tx,
            Event::new(now, Some(access.user_id()), Action::IntakeOverrideConfirmed)
                .in_project(access.project_id())
                .with_details(json!({
                    "requestId": id,
                    "reference": row.reference,
                    "outcome": row.override_outcome,
                    "overrideBy": row.override_by,
                })),
        )
        .await?;
        tx.commit().await?;
        self.verification(access, id).await
    }

    /// A request's verification (any member). The caller opens it with the request, which is
    /// audited ([`DecisionLog::view_request`]).
    pub async fn verification(
        &self,
        access: &Access,
        id: Uuid,
    ) -> Result<Verification, DecisionLogError> {
        let (row, payload) = self
            .load(&mut *self.pool.acquire().await?, access, id)
            .await?;
        let settings = self
            .verification_settings(access, &row.decision_key)
            .await?;
        let record = payload.verification.unwrap_or_default();
        let missing = missing_documents(
            &settings.checklist,
            &record.documents,
            self.clock.now().date_naive(),
        );
        Ok(Verification {
            state: row
                .verification_state
                .as_deref()
                .and_then(VerificationState::parse),
            verified_at: row.verified_at,
            verified_by: row.verified_by,
            override_outcome: row.override_outcome.as_deref().and_then(Outcome::parse),
            override_by: row.override_by,
            override_at: row.override_at,
            override_confirmed_by: row.override_confirmed_by,
            override_confirmed_at: row.override_confirmed_at,
            record,
            missing_documents: missing,
        })
    }

    /// The pre-assessment sheet of a request, as a PDF (any member): the declared and verified
    /// data, the result per criterion, the release and the documents. Audited.
    pub async fn pre_assessment_sheet(
        &self,
        access: &Access,
        id: Uuid,
        locale: Locale,
    ) -> Result<Vec<u8>, DecisionLogError> {
        let mut tx = self.pool.begin().await?;
        let (row, payload) = self.load(&mut tx, access, id).await?;
        let settings = self
            .verification_settings(access, &row.decision_key)
            .await?;
        let now = self.clock.now();
        let names: Vec<(Uuid, String)> =
            sqlx::query_as("SELECT id, email FROM users WHERE id = ANY($1)")
                .bind(
                    [row.verified_by, row.override_by, row.override_confirmed_by]
                        .into_iter()
                        .flatten()
                        .collect::<Vec<_>>(),
                )
                .fetch_all(&mut *tx)
                .await?;
        donka_audit::record(
            &mut tx,
            Event::new(now, Some(access.user_id()), Action::IntakeSheetExported)
                .in_project(access.project_id())
                .with_details(json!({ "requestId": id, "reference": row.reference })),
        )
        .await?;
        tx.commit().await?;
        let name = |user: Option<Uuid>| {
            user.and_then(|user| names.iter().find(|(id, _)| *id == user))
                .map_or_else(|| "—".to_owned(), |(_, email)| email.clone())
        };
        let sheet = Sheet {
            reference: &row.reference,
            decision_key: &row.decision_key,
            request_release: row.release_id,
            received_at: row.received_at,
            state: row.verification_state.as_deref(),
            override_outcome: row.override_outcome.as_deref(),
            verified_by: name(row.verified_by),
            verified_at: row.verified_at,
            override_by: name(row.override_by),
            confirmed_by: row.override_confirmed_by.map(|by| name(Some(by))),
            settings: &settings,
            payload: &payload,
            today: now,
            locale,
        };
        sheet
            .render()
            .map_err(|err| DecisionLogError::Sheet(err.to_string()))
    }
}

struct Sheet<'a> {
    reference: &'a str,
    decision_key: &'a str,
    request_release: Uuid,
    received_at: DateTime<Utc>,
    state: Option<&'a str>,
    override_outcome: Option<&'a str>,
    verified_by: String,
    verified_at: Option<DateTime<Utc>>,
    override_by: String,
    confirmed_by: Option<String>,
    settings: &'a VerificationSettings,
    payload: &'a IntakePayload,
    today: DateTime<Utc>,
    locale: Locale,
}

struct Words {
    title: &'static str,
    received: &'static str,
    product: &'static str,
    state: &'static str,
    states: [&'static str; 5],
    not_verified: &'static str,
    verified_by: &'static str,
    release: &'static str,
    request_release: &'static str,
    data: &'static str,
    declared: &'static str,
    verified: &'static str,
    gap: &'static str,
    gap_over: &'static str,
    result: &'static str,
    no_result: &'static str,
    screening: &'static str,
    screening_clear: &'static str,
    screening_hit: &'static str,
    documents: &'static str,
    held: &'static str,
    missing: &'static str,
    expired: &'static str,
    expires: &'static str,
    override_title: &'static str,
    outcomes: [&'static str; 3],
    reason: &'static str,
    by: &'static str,
    confirmed_by: &'static str,
    awaiting: &'static str,
    page: &'static str,
    colon: &'static str,
}

const EN: Words = Words {
    title: "Pre-assessment sheet",
    received: "Request received on",
    product: "Product",
    state: "Verification",
    states: [
        "to review",
        "passed",
        "sent to compliance",
        "override awaiting a second person",
        "overridden",
    ],
    not_verified: "not verified yet",
    verified_by: "Verified by",
    release: "Rules release used for the verified values",
    request_release: "Rules release used online",
    data: "Data",
    declared: "declared",
    verified: "verified",
    gap: "gap",
    gap_over: "above the allowed gap",
    result: "Result per criterion",
    no_result: "The release did not evaluate the verified values.",
    screening: "Screening",
    screening_clear: "no match",
    screening_hit: "match: sent to compliance",
    documents: "Documents",
    held: "received",
    missing: "missing",
    expired: "expired",
    expires: "expires on",
    override_title: "Override",
    outcomes: ["favourable", "to review", "unfavourable"],
    reason: "Reason",
    by: "By",
    confirmed_by: "Confirmed by",
    awaiting: "awaiting a second person",
    page: "Page",
    colon: ": ",
};

const FR: Words = Words {
    title: "Fiche de pré-évaluation",
    received: "Demande reçue le",
    product: "Produit",
    state: "Vérification",
    states: [
        "à examiner",
        "conforme",
        "transmise à la conformité",
        "dérogation en attente d'une seconde personne",
        "dérogation accordée",
    ],
    not_verified: "pas encore vérifiée",
    verified_by: "Vérifiée par",
    release: "Version des règles appliquée aux valeurs vérifiées",
    request_release: "Version des règles appliquée en ligne",
    data: "Données",
    declared: "déclaré",
    verified: "vérifié",
    gap: "écart",
    gap_over: "au-delà de l'écart admis",
    result: "Résultat par critère",
    no_result: "La version n'a pas évalué les valeurs vérifiées.",
    screening: "Filtrage",
    screening_clear: "aucune correspondance",
    screening_hit: "correspondance : transmise à la conformité",
    documents: "Pièces",
    held: "reçue",
    missing: "manquante",
    expired: "expirée",
    expires: "expire le",
    override_title: "Dérogation",
    outcomes: ["favorable", "à examiner", "défavorable"],
    reason: "Motif",
    by: "Par",
    confirmed_by: "Confirmée par",
    awaiting: "en attente d'une seconde personne",
    page: "Page",
    colon: "\u{a0}: ",
};

impl Sheet<'_> {
    fn render(&self) -> Result<Vec<u8>, donka_shared::pdf::PdfError> {
        let words = match self.locale {
            Locale::En => &EN,
            Locale::Fr => &FR,
        };
        let language = self.locale.into();
        let colon = words.colon;
        let record = self.payload.verification.clone().unwrap_or_default();
        let mut pdf = Pdf::new(words.page)?;
        pdf.text(Style::Title, words.title);
        pdf.text(
            Style::Muted,
            &format!("{} — {}", self.reference, date(self.today, language)),
        );
        pdf.gap(6.0);
        pdf.text(
            Style::Body,
            &format!("{}{colon}{}", words.product, self.decision_key),
        );
        pdf.text(
            Style::Body,
            &format!("{} {}", words.received, date(self.received_at, language)),
        );
        let state = self
            .state
            .and_then(VerificationState::parse)
            .and_then(|state| VerificationState::ALL.iter().position(|s| *s == state))
            .map_or(words.not_verified, |index| words.states[index]);
        pdf.text(Style::Body, &format!("{}{colon}{state}", words.state));
        if let Some(at) = self.verified_at {
            pdf.text(
                Style::Body,
                &format!(
                    "{}{colon}{} — {}",
                    words.verified_by,
                    self.verified_by,
                    date(at, language)
                ),
            );
        }
        pdf.text(
            Style::Muted,
            &format!("{}{colon}{}", words.request_release, self.request_release),
        );
        if let Some(release) = &record.release_id {
            pdf.text(Style::Muted, &format!("{}{colon}{release}", words.release));
        }

        pdf.gap(12.0);
        pdf.text(Style::Heading, words.data);
        let verified = record.verified.clone().unwrap_or(Value::Null);
        for line in crate::report::flatten(&self.payload.answers, colon) {
            pdf.text(Style::Body, &format!("{} ({})", line, words.declared));
        }
        if record.verified.is_some() {
            pdf.gap(4.0);
            for line in crate::report::flatten(&verified, colon) {
                pdf.text(Style::Body, &format!("{} ({})", line, words.verified));
            }
        }
        for gap in &record.gaps {
            let percent = gap.percent.map(|p| format!(" ({p} %)")).unwrap_or_default();
            let over = if gap.exceeds {
                format!(" — {}", words.gap_over)
            } else {
                String::new()
            };
            pdf.text(
                Style::Label,
                &format!(
                    "{} {}{colon}{} → {}{percent}{over}",
                    words.gap, gap.path, gap.declared, gap.verified
                ),
            );
        }

        if let Some(screening) = &record.screening {
            pdf.gap(12.0);
            pdf.text(Style::Heading, words.screening);
            let verdict = if screening_hit(screening) {
                words.screening_hit
            } else {
                words.screening_clear
            };
            pdf.text(Style::Body, verdict);
        }

        pdf.gap(12.0);
        pdf.text(Style::Heading, words.result);
        match &record.result {
            Some(result) => {
                for line in crate::report::flatten(result, colon) {
                    pdf.text(Style::Body, &line);
                }
            }
            None => pdf.text(Style::Body, words.no_result),
        }

        if !self.settings.checklist.is_empty() {
            pdf.gap(12.0);
            pdf.text(Style::Heading, words.documents);
            let today = self.today.date_naive();
            for item in &self.settings.checklist {
                let held = record.documents.iter().find(|doc| doc.key == item.key);
                let status = match held {
                    Some(doc) if doc.received => match doc.expires_on {
                        Some(on) if on < today => {
                            format!("{} ({} {on})", words.expired, words.expires)
                        }
                        Some(on) => format!("{} ({} {on})", words.held, words.expires),
                        None => words.held.to_owned(),
                    },
                    _ => words.missing.to_owned(),
                };
                pdf.text(Style::Body, &format!("{}{colon}{status}", item.label));
            }
        }

        if let Some(outcome) = self.override_outcome.and_then(Outcome::parse) {
            pdf.gap(12.0);
            pdf.text(Style::Heading, words.override_title);
            let index = Outcome::ALL.iter().position(|o| *o == outcome).unwrap_or(0);
            pdf.text(Style::Body, words.outcomes[index]);
            if let Some(reason) = &record.override_reason {
                pdf.text(Style::Body, &format!("{}{colon}{reason}", words.reason));
            }
            pdf.text(
                Style::Body,
                &format!("{}{colon}{}", words.by, self.override_by),
            );
            match &self.confirmed_by {
                Some(by) => pdf.text(Style::Body, &format!("{}{colon}{by}", words.confirmed_by)),
                None if self.settings.second_person => pdf.text(Style::Muted, words.awaiting),
                None => {}
            }
        }
        pdf.finish()
    }
}

#[cfg(test)]
mod tests;
