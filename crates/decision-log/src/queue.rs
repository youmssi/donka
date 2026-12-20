//! The intake queue for branch staff (DNK-81): the requests sent from Fieldkit, who owns each
//! one, how long it has waited, and each call made to the applicant.
//!
//! The queue shows no answer and no phone number: those stay sealed in the request, and opening
//! it is audited ([`DecisionLog::view_request`]). Any member reads the queue; editors and owners
//! assign, log calls and move a request on; owners set the assignment rules. A request still
//! pre-qualified past the target delay is flagged, and its owner (or the project's owners when
//! none) emailed once, through the outbox the shared email worker delivers.

use crate::{sql, DecisionLog, DecisionLogError};
use chrono::{DateTime, Duration, Utc};
use donka_audit::{Action, Event};
use donka_mail::{Email, Mailer};
use donka_project::{Access, Role};
use donka_shared::language::Language;
use donka_shared::page::{Page, PageRequest};
use serde_json::json;
use std::fmt;
use uuid::Uuid;

/// The longest branch name and decision key a rule or a filter may hold.
pub const MAX_QUEUE_TEXT_CHARS: usize = 200;
/// How long a request may wait for its first call before it is flagged, unless configured.
pub const DEFAULT_CONTACT_HOURS: i64 = 24;
const BATCH: usize = 20;
const MAX_ATTEMPTS: i32 = 5;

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

        impl TryFrom<String> for $name {
            type Error = String;

            fn try_from(value: String) -> Result<Self, Self::Error> {
                Self::parse(&value).ok_or(value)
            }
        }
    };
}

text_enum! {
    /// Where a request stands.
    Status {
        PreQualified => "pre_qualified",
        Contacted => "contacted",
        InVerification => "in_verification",
        SentOn => "sent_on",
        Abandoned => "abandoned",
        NotEligible => "not_eligible",
    }
}

text_enum! {
    /// The result Fieldkit showed the applicant.
    Outcome {
        Favourable => "favourable",
        Review => "review",
        Unfavourable => "unfavourable",
    }
}

text_enum! {
    /// How a call went.
    CallOutcome {
        Reached => "reached",
        NoAnswer => "no_answer",
        WrongNumber => "wrong_number",
        CallBackLater => "call_back_later",
    }
}

impl Status {
    /// Once staff verify documents, a file is open: the call-back number is kept with it (DNK-80).
    fn opens_a_file(self) -> bool {
        matches!(self, Self::InVerification | Self::SentOn)
    }
}

/// What the queue is narrowed to. Every field is optional.
#[derive(Debug, Clone, Default)]
pub struct QueueFilter {
    pub decision_key: Option<String>,
    pub branch: Option<String>,
    pub outcome: Option<Outcome>,
    pub status: Option<Status>,
    pub assignee: Option<Uuid>,
    /// Only requests received at least this long ago.
    pub older_than: Option<Duration>,
    /// Only requests waiting past the target delay for their first call.
    pub overdue: bool,
}

/// One request in the queue: what it is about and how it is followed, never its answers.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct QueueItem {
    pub id: Uuid,
    pub reference: String,
    pub decision_key: String,
    pub branch: Option<String>,
    #[sqlx(try_from = "Option<String>")]
    pub outcome: OptionalOutcome,
    #[sqlx(try_from = "String")]
    pub status: Status,
    pub assignee_id: Option<Uuid>,
    pub received_at: DateTime<Utc>,
    pub contacted_at: Option<DateTime<Utc>>,
    pub callback_at: Option<DateTime<Utc>>,
    /// The latest next appointment a call set.
    pub next_appointment: Option<DateTime<Utc>>,
    pub calls: i64,
}

/// An outcome that may be missing (requests sent before DNK-81, or forms without one).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OptionalOutcome(pub Option<Outcome>);

impl TryFrom<Option<String>> for OptionalOutcome {
    type Error = String;

    fn try_from(value: Option<String>) -> Result<Self, Self::Error> {
        value.map(Outcome::try_from).transpose().map(Self)
    }
}

/// A call logged on a request.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Call {
    pub id: Uuid,
    pub called_at: DateTime<Utc>,
    pub called_by: Uuid,
    #[sqlx(try_from = "String")]
    pub outcome: CallOutcome,
    pub next_appointment: Option<DateTime<Utc>>,
}

/// Who a new request goes to.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct AssignmentRule {
    pub id: Uuid,
    pub decision_key: Option<String>,
    pub branch: Option<String>,
    pub assignee_id: Uuid,
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
}

/// A request waiting past the target delay, to tell its owner about.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Overdue {
    pub id: Uuid,
    pub project_id: Uuid,
    pub reference: String,
    pub decision_key: String,
    pub assignee_id: Option<Uuid>,
    pub received_at: DateTime<Utc>,
}

/// Someone to tell, in the language they read.
#[derive(Debug, Clone)]
pub struct Recipient {
    pub email: String,
    pub language: Language,
}

const QUEUE_COLUMNS: &str = "r.id, r.reference, r.decision_key, r.branch, r.outcome, r.status, \
     r.assignee_id, r.received_at, r.contacted_at, r.callback_at, \
     (SELECT max(c.next_appointment) FROM intake_calls c WHERE c.request_id = r.id) AS next_appointment, \
     (SELECT count(*) FROM intake_calls c WHERE c.request_id = r.id) AS calls";

fn optional_text(value: Option<&str>) -> Result<Option<String>, DecisionLogError> {
    match value.map(str::trim) {
        None | Some("") => Ok(None),
        Some(text) if text.chars().count() <= MAX_QUEUE_TEXT_CHARS => Ok(Some(text.to_owned())),
        Some(_) => Err(DecisionLogError::InvalidQueueText),
    }
}

impl DecisionLog {
    /// How long a request may wait for its first call (`DONKA_INTAKE_CONTACT_HOURS`).
    pub fn contact_target(&self) -> Duration {
        self.contact_target
    }

    /// Whether `item` waits for its first call past the target delay.
    pub fn is_overdue(&self, item: &QueueItem) -> bool {
        matches!(item.status, Status::PreQualified)
            && item.contacted_at.is_none()
            && self.clock.now() - item.received_at >= self.contact_target
    }

    /// The project's requests, newest first, narrowed by `filter` (any member). No answer and
    /// no phone number is read, so listing is not audited; opening one is.
    pub async fn queue(
        &self,
        access: &Access,
        filter: &QueueFilter,
        page: PageRequest,
    ) -> Result<Page<QueueItem>, DecisionLogError> {
        let decision_key = optional_text(filter.decision_key.as_deref())?;
        let branch = optional_text(filter.branch.as_deref())?;
        let now = self.clock.now();
        let received_before = filter.older_than.map(|age| now - age);
        let overdue_before = filter.overdue.then(|| now - self.contact_target);
        let clause = "r.project_id = $1 \
             AND ($2::text IS NULL OR r.decision_key = $2) \
             AND ($3::text IS NULL OR r.branch = $3) \
             AND ($4::text IS NULL OR r.outcome = $4) \
             AND ($5::text IS NULL OR r.status = $5) \
             AND ($6::uuid IS NULL OR r.assignee_id = $6) \
             AND ($7::timestamptz IS NULL OR r.received_at <= $7) \
             AND ($8::timestamptz IS NULL OR (r.status = 'pre_qualified' \
                  AND r.contacted_at IS NULL AND r.received_at <= $8))";
        let items: Vec<QueueItem> = sqlx::query_as(sql(format!(
            "SELECT {QUEUE_COLUMNS} FROM intake_requests r WHERE {clause} \
             ORDER BY r.received_at DESC, r.id LIMIT $9 OFFSET $10"
        )))
        .bind(access.project_id())
        .bind(&decision_key)
        .bind(&branch)
        .bind(filter.outcome.map(Outcome::as_str))
        .bind(filter.status.map(Status::as_str))
        .bind(filter.assignee)
        .bind(received_before)
        .bind(overdue_before)
        .bind(page.limit)
        .bind(page.offset)
        .fetch_all(&self.pool)
        .await?;
        let total: i64 = sqlx::query_scalar(sql(format!(
            "SELECT count(*) FROM intake_requests r WHERE {clause}"
        )))
        .bind(access.project_id())
        .bind(&decision_key)
        .bind(&branch)
        .bind(filter.outcome.map(Outcome::as_str))
        .bind(filter.status.map(Status::as_str))
        .bind(filter.assignee)
        .bind(received_before)
        .bind(overdue_before)
        .fetch_one(&self.pool)
        .await?;
        Ok(Page { items, total })
    }

    /// One request as the queue shows it (any member).
    pub async fn queue_item(
        &self,
        access: &Access,
        id: Uuid,
    ) -> Result<QueueItem, DecisionLogError> {
        sqlx::query_as(sql(format!(
            "SELECT {QUEUE_COLUMNS} FROM intake_requests r WHERE r.project_id = $1 AND r.id = $2"
        )))
        .bind(access.project_id())
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .ok_or(DecisionLogError::RequestNotFound)
    }

    /// Gives a request to `assignee`, or to nobody (editors and owners). The caller checks the
    /// assignee is a member of the project. Audited.
    pub async fn assign(
        &self,
        access: &Access,
        id: Uuid,
        assignee: Option<Uuid>,
    ) -> Result<QueueItem, DecisionLogError> {
        access.require(Role::Editor)?;
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        let reference: String = sqlx::query_scalar(
            "UPDATE intake_requests SET assignee_id = $3, assigned_at = $4 \
             WHERE project_id = $1 AND id = $2 RETURNING reference",
        )
        .bind(access.project_id())
        .bind(id)
        .bind(assignee)
        .bind(assignee.map(|_| now))
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(DecisionLogError::RequestNotFound)?;
        donka_audit::record(
            &mut tx,
            Event::new(now, Some(access.user_id()), Action::IntakeRequestAssigned)
                .in_project(access.project_id())
                .with_details(
                    json!({ "requestId": id, "reference": reference, "assigneeId": assignee }),
                ),
        )
        .await?;
        tx.commit().await?;
        self.queue_item(access, id).await
    }

    /// Moves a request on (editors and owners). Verifying documents opens a file, which keeps
    /// the call-back number past its delay (DNK-80). Audited with the previous status.
    pub async fn set_status(
        &self,
        access: &Access,
        id: Uuid,
        status: Status,
    ) -> Result<QueueItem, DecisionLogError> {
        access.require(Role::Editor)?;
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        let (reference, previous): (String, String) = sqlx::query_as(
            "SELECT reference, status FROM intake_requests WHERE project_id = $1 AND id = $2 \
             FOR UPDATE",
        )
        .bind(access.project_id())
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(DecisionLogError::RequestNotFound)?;
        sqlx::query(
            "UPDATE intake_requests SET status = $2, \
             file_opened_at = CASE WHEN $3 THEN coalesce(file_opened_at, $4) ELSE file_opened_at END, \
             contacted_at = CASE WHEN $2 <> 'pre_qualified' THEN coalesce(contacted_at, $4) \
                            ELSE contacted_at END \
             WHERE id = $1",
        )
        .bind(id)
        .bind(status.as_str())
        .bind(status.opens_a_file())
        .bind(now)
        .execute(&mut *tx)
        .await?;
        donka_audit::record(
            &mut tx,
            Event::new(
                now,
                Some(access.user_id()),
                Action::IntakeRequestStatusChanged,
            )
            .in_project(access.project_id())
            .with_details(json!({
                "requestId": id,
                "reference": reference,
                "from": previous,
                "to": status.as_str(),
            })),
        )
        .await?;
        tx.commit().await?;
        self.queue_item(access, id).await
    }

    /// Logs a call to the applicant (editors and owners): the first one moves a pre-qualified
    /// request to contacted. Audited.
    pub async fn log_call(
        &self,
        access: &Access,
        id: Uuid,
        outcome: CallOutcome,
        next_appointment: Option<DateTime<Utc>>,
    ) -> Result<Call, DecisionLogError> {
        access.require(Role::Editor)?;
        let now = self.clock.now();
        if next_appointment.is_some_and(|at| at < now - Duration::minutes(5)) {
            return Err(DecisionLogError::AppointmentInThePast);
        }
        let mut tx = self.pool.begin().await?;
        let reference: String = sqlx::query_scalar(
            "UPDATE intake_requests SET contacted_at = coalesce(contacted_at, $3), \
             status = CASE WHEN status = 'pre_qualified' THEN 'contacted' ELSE status END \
             WHERE project_id = $1 AND id = $2 RETURNING reference",
        )
        .bind(access.project_id())
        .bind(id)
        .bind(now)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(DecisionLogError::RequestNotFound)?;
        let call = Call {
            id: Uuid::new_v4(),
            called_at: now,
            called_by: access.user_id(),
            outcome,
            next_appointment,
        };
        sqlx::query(
            "INSERT INTO intake_calls (id, request_id, called_at, called_by, outcome, \
             next_appointment) VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(call.id)
        .bind(id)
        .bind(call.called_at)
        .bind(call.called_by)
        .bind(outcome.as_str())
        .bind(next_appointment)
        .execute(&mut *tx)
        .await?;
        donka_audit::record(
            &mut tx,
            Event::new(now, Some(access.user_id()), Action::IntakeCallLogged)
                .in_project(access.project_id())
                .with_details(json!({
                    "requestId": id,
                    "reference": reference,
                    "outcome": outcome.as_str(),
                    "nextAppointment": next_appointment,
                })),
        )
        .await?;
        tx.commit().await?;
        Ok(call)
    }

    /// A request's calls, oldest first (any member).
    pub async fn calls(&self, access: &Access, id: Uuid) -> Result<Vec<Call>, DecisionLogError> {
        self.queue_item(access, id).await?;
        Ok(sqlx::query_as(
            "SELECT id, called_at, called_by, outcome, next_appointment FROM intake_calls \
             WHERE request_id = $1 ORDER BY called_at, id",
        )
        .bind(id)
        .fetch_all(&self.pool)
        .await?)
    }

    // ----- Assignment rules (owners) ------------------------------------------------------

    pub async fn assignment_rules(
        &self,
        access: &Access,
    ) -> Result<Vec<AssignmentRule>, DecisionLogError> {
        Ok(sqlx::query_as(
            "SELECT id, decision_key, branch, assignee_id, created_by, created_at \
             FROM intake_assignment_rules WHERE project_id = $1 \
             ORDER BY decision_key NULLS LAST, branch NULLS LAST, created_at",
        )
        .bind(access.project_id())
        .fetch_all(&self.pool)
        .await?)
    }

    /// Adds a rule (owners): new requests for this product and branch, either left out to match
    /// any, go to `assignee`. The caller checks the assignee is a member. Audited.
    pub async fn add_assignment_rule(
        &self,
        access: &Access,
        decision_key: Option<&str>,
        branch: Option<&str>,
        assignee: Uuid,
    ) -> Result<AssignmentRule, DecisionLogError> {
        access.require(Role::Owner)?;
        let rule = AssignmentRule {
            id: Uuid::new_v4(),
            decision_key: optional_text(decision_key)?,
            branch: optional_text(branch)?,
            assignee_id: assignee,
            created_by: access.user_id(),
            created_at: self.clock.now(),
        };
        let mut tx = self.pool.begin().await?;
        let inserted = sqlx::query(
            "INSERT INTO intake_assignment_rules (id, project_id, decision_key, branch, \
             assignee_id, created_by, created_at) VALUES ($1, $2, $3, $4, $5, $6, $7) \
             ON CONFLICT DO NOTHING",
        )
        .bind(rule.id)
        .bind(access.project_id())
        .bind(&rule.decision_key)
        .bind(&rule.branch)
        .bind(rule.assignee_id)
        .bind(rule.created_by)
        .bind(rule.created_at)
        .execute(&mut *tx)
        .await?;
        if inserted.rows_affected() == 0 {
            return Err(DecisionLogError::RuleTaken);
        }
        donka_audit::record(
            &mut tx,
            Event::new(
                rule.created_at,
                Some(access.user_id()),
                Action::IntakeRuleCreated,
            )
            .in_project(access.project_id())
            .with_details(json!({
                "ruleId": rule.id,
                "decisionKey": rule.decision_key,
                "branch": rule.branch,
                "assigneeId": rule.assignee_id,
            })),
        )
        .await?;
        tx.commit().await?;
        Ok(rule)
    }

    /// Removes a rule (owners); requests already assigned keep their owner. Audited.
    pub async fn remove_assignment_rule(
        &self,
        access: &Access,
        id: Uuid,
    ) -> Result<(), DecisionLogError> {
        access.require(Role::Owner)?;
        let mut tx = self.pool.begin().await?;
        let removed: Option<Uuid> = sqlx::query_scalar(
            "DELETE FROM intake_assignment_rules WHERE project_id = $1 AND id = $2 RETURNING id",
        )
        .bind(access.project_id())
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
        removed.ok_or(DecisionLogError::RuleNotFound)?;
        donka_audit::record(
            &mut tx,
            Event::new(
                self.clock.now(),
                Some(access.user_id()),
                Action::IntakeRuleRemoved,
            )
            .in_project(access.project_id())
            .with_details(json!({ "ruleId": id })),
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }

    // ----- Overdue requests -----------------------------------------------------------------

    /// Requests still waiting for a first call past the target delay, not yet notified.
    pub async fn overdue(&self) -> Result<Vec<Overdue>, DecisionLogError> {
        Ok(sqlx::query_as(
            "SELECT id, project_id, reference, decision_key, assignee_id, received_at \
             FROM intake_requests WHERE status = 'pre_qualified' AND contacted_at IS NULL \
             AND overdue_notified_at IS NULL AND received_at <= $1 \
             ORDER BY received_at LIMIT 200",
        )
        .bind(self.clock.now() - self.contact_target)
        .fetch_all(&self.pool)
        .await?)
    }

    /// Queues one notice per recipient and marks the request notified, in one transaction, so
    /// a notice is neither lost nor sent twice. `link` opens the request in Studio.
    pub async fn notify_overdue(
        &self,
        request: &Overdue,
        recipients: &[Recipient],
        link: &str,
    ) -> Result<(), DecisionLogError> {
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        let marked = sqlx::query(
            "UPDATE intake_requests SET overdue_notified_at = $2 \
             WHERE id = $1 AND overdue_notified_at IS NULL",
        )
        .bind(request.id)
        .bind(now)
        .execute(&mut *tx)
        .await?;
        if marked.rows_affected() == 0 {
            return Ok(());
        }
        let hours = (now - request.received_at).num_hours();
        for recipient in recipients {
            let (subject, body) = match recipient.language {
                Language::En => (
                    format!("Request {} waits for a call", request.reference),
                    format!(
                        "The {} request {} was received {hours} hours ago and nobody has called the \
                         applicant yet; the target is {} hours.\n\nOpen it: {link}\n",
                        request.decision_key,
                        request.reference,
                        self.contact_target.num_hours()
                    ),
                ),
                Language::Fr => (
                    format!("La demande {} attend un appel", request.reference),
                    format!(
                        "La demande {} ({}) a été reçue il y a {hours} heures et personne n'a encore \
                         appelé le demandeur ; l'objectif est de {} heures.\n\nL'ouvrir : {link}\n",
                        request.reference,
                        request.decision_key,
                        self.contact_target.num_hours()
                    ),
                ),
            };
            sqlx::query(
                "INSERT INTO intake_overdue_emails (id, request_id, recipient, subject, body, \
                 created_at, next_attempt_at) VALUES ($1, $2, $3, $4, $5, $6, $6)",
            )
            .bind(Uuid::new_v4())
            .bind(request.id)
            .bind(&recipient.email)
            .bind(subject)
            .bind(body)
            .bind(now)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// Sends the overdue notices that are due, each in its own transaction; returns how many.
    pub async fn deliver_overdue_emails(
        &self,
        mailer: &dyn Mailer,
        organisation: Option<&str>,
    ) -> Result<usize, DecisionLogError> {
        let mut sent = 0;
        for _ in 0..BATCH {
            let now = Utc::now();
            let mut tx = self.pool.begin().await?;
            let due: Option<(Uuid, String, String, String, i32)> = sqlx::query_as(
                "SELECT id, recipient, subject, body, attempts FROM intake_overdue_emails \
                 WHERE sent_at IS NULL AND abandoned_at IS NULL AND next_attempt_at <= $1 \
                 ORDER BY next_attempt_at LIMIT 1 FOR UPDATE SKIP LOCKED",
            )
            .bind(now)
            .fetch_optional(&mut *tx)
            .await?;
            let Some((id, recipient, subject, body, attempts)) = due else {
                tx.rollback().await?;
                break;
            };
            let attempts = attempts.saturating_add(1);
            let email = Email {
                to: recipient,
                subject,
                text: body,
            }
            .signed(organisation);
            match mailer.send(&email).await {
                Ok(()) => {
                    sqlx::query(
                        "UPDATE intake_overdue_emails SET sent_at = $2, attempts = $3, \
                         last_error = NULL WHERE id = $1",
                    )
                    .bind(id)
                    .bind(now)
                    .bind(attempts)
                    .execute(&mut *tx)
                    .await?;
                    sent += 1;
                }
                Err(err) => {
                    let abandoned = attempts >= MAX_ATTEMPTS || err.is_permanent();
                    sqlx::query(
                        "UPDATE intake_overdue_emails SET attempts = $2, last_error = $3, \
                         next_attempt_at = $4, abandoned_at = $5 WHERE id = $1",
                    )
                    .bind(id)
                    .bind(attempts)
                    .bind(err.to_string())
                    .bind(now + Duration::minutes(1_i64 << attempts.clamp(0, 6)))
                    .bind(abandoned.then_some(now))
                    .execute(&mut *tx)
                    .await?;
                    tracing::warn!(%err, attempts, abandoned, "an overdue request notice could not be sent");
                }
            }
            tx.commit().await?;
        }
        Ok(sent)
    }
}

/// The owner a rule gives a new request to: the most specific match, product and branch first.
pub(crate) async fn assignee_for(
    tx: &mut sqlx::PgConnection,
    project_id: Uuid,
    decision_key: &str,
    branch: Option<&str>,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT assignee_id FROM intake_assignment_rules \
         WHERE project_id = $1 AND (decision_key IS NULL OR decision_key = $2) \
         AND (branch IS NULL OR branch = $3) \
         ORDER BY (decision_key IS NOT NULL)::int + (branch IS NOT NULL)::int DESC, \
                  (branch IS NOT NULL) DESC, created_at LIMIT 1",
    )
    .bind(project_id)
    .bind(decision_key)
    .bind(branch)
    .fetch_optional(tx)
    .await
}
