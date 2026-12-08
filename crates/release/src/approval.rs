//! Production approvals (DNK-15).
//!
//! Production is published only through an approval. An editor asks for the
//! release live on staging to go to production; the project's owners are
//! emailed, and one of them, never the release's creator nor the person
//! asking, approves (which queues the production deployment) or rejects it
//! with a reason. One request per project waits at a time; the person who
//! asked can withdraw it. Deciding is a conditional update on a pending row,
//! so two owners acting at once produce one outcome.

use crate::{
    enqueue, load_deployment, sql, unique_or, Deployment, DeploymentReason, Environment, Queued,
    ReleaseError, ReleaseSummary, Releases, SemVer, SummaryRow, Tx, SUMMARY,
};
use chrono::{DateTime, Utc};
use donka_audit::{Action, Event};
use donka_decision::{Finding, TestSummary};
use donka_engine::contract;
use donka_mail::{Email, Mailer};
use donka_project::{authorize_change, Access, Role};
use donka_shared::page::{Page, PageRequest};
use serde_json::json;
use uuid::Uuid;

pub const MAX_REASON_CHARS: usize = 1000;
pub const MAX_JUSTIFICATION_CHARS: usize = 1000;
/// Emails handled per call to [`Releases::deliver_due_emails`].
const EMAIL_BATCH: usize = 20;
/// Schedules recorded per call to [`Releases::apply_due_schedules`].
const SCHEDULE_BATCH: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalStatus {
    Pending,
    Approved,
    Rejected,
    Withdrawn,
}

impl ApprovalStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            ApprovalStatus::Pending => "pending",
            ApprovalStatus::Approved => "approved",
            ApprovalStatus::Rejected => "rejected",
            ApprovalStatus::Withdrawn => "withdrawn",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "pending" => Some(ApprovalStatus::Pending),
            "approved" => Some(ApprovalStatus::Approved),
            "rejected" => Some(ApprovalStatus::Rejected),
            "withdrawn" => Some(ApprovalStatus::Withdrawn),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Approval {
    pub id: Uuid,
    pub release_id: Uuid,
    pub release_version: SemVer,
    pub release_notes: String,
    /// Who made the release: they cannot approve it.
    pub release_created_by: Uuid,
    pub requested_by: Uuid,
    pub requested_at: DateTime<Utc>,
    /// Why the requester says protected fields are needed by this release.
    pub justification: Option<String>,
    pub status: ApprovalStatus,
    pub decided_by: Option<Uuid>,
    pub decided_at: Option<DateTime<Utc>>,
    /// Why it was rejected.
    pub reason: Option<String>,
    /// The production deployment the approval queued.
    pub deployment_id: Option<Uuid>,
    /// When the release is to take effect, when the request named a date (DNK-78). The
    /// second owner approves the release and its date together.
    pub effective_at: Option<DateTime<Utc>>,
    /// The zone that date was written in, for a reader. The instant decides.
    pub effective_zone: Option<String>,
}

impl Approval {
    /// The release's creator and the person asking may not decide.
    pub fn is_author(&self, user: Uuid) -> bool {
        user == self.release_created_by || user == self.requested_by
    }
}

/// How a decision differs between production and the release asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Added,
    Changed,
    Removed,
    Unchanged,
}

impl Change {
    pub fn as_str(self) -> &'static str {
        match self {
            Change::Added => "added",
            Change::Changed => "changed",
            Change::Removed => "removed",
            Change::Unchanged => "unchanged",
        }
    }
}

#[derive(Debug, Clone)]
pub struct DecisionChange {
    pub key: String,
    pub decision_id: Uuid,
    pub change: Change,
    /// The version live in production, if any.
    pub from_version: Option<i32>,
    /// The version the release brings, if any.
    pub to_version: Option<i32>,
    /// The scenarios' results on the version the release brings.
    pub tests: Option<TestSummary>,
    /// How the decision's input contract changes, breaking changes first (DNK-37).
    pub contract: Vec<contract::Change>,
    /// What the table checks find in the version the release brings, with acknowledgements
    /// (DNK-76).
    pub findings: Vec<Finding>,
}

/// What an approver looks at: the request, what production runs now and
/// what would change, with the test results and the release notes.
#[derive(Debug, Clone)]
pub struct ApprovalReview {
    pub approval: Approval,
    /// The release live in production now.
    pub production: Option<SemVer>,
    pub changes: Vec<DecisionChange>,
    pub tests: TestSummary,
}

/// The language an approval email is written in.
pub use donka_shared::language::Language;

/// An owner who may be asked to approve.
#[derive(Debug, Clone)]
pub struct Approver {
    pub user_id: Uuid,
    pub email: String,
    pub language: Language,
}

#[derive(sqlx::FromRow)]
struct ApprovalRow {
    id: Uuid,
    release_id: Uuid,
    #[sqlx(flatten)]
    version: SemVer,
    notes: String,
    release_created_by: Uuid,
    requested_by: Uuid,
    requested_at: DateTime<Utc>,
    justification: Option<String>,
    status: String,
    decided_by: Option<Uuid>,
    decided_at: Option<DateTime<Utc>>,
    reason: Option<String>,
    deployment_id: Option<Uuid>,
    effective_at: Option<DateTime<Utc>>,
    effective_zone: Option<String>,
}

impl From<ApprovalRow> for Approval {
    fn from(row: ApprovalRow) -> Self {
        Self {
            id: row.id,
            release_id: row.release_id,
            release_version: row.version,
            release_notes: row.notes,
            release_created_by: row.release_created_by,
            requested_by: row.requested_by,
            requested_at: row.requested_at,
            justification: row.justification,
            // The table only holds the four statuses (CHECK constraint).
            status: ApprovalStatus::parse(&row.status).unwrap_or(ApprovalStatus::Pending),
            decided_by: row.decided_by,
            decided_at: row.decided_at,
            reason: row.reason,
            deployment_id: row.deployment_id,
            effective_at: row.effective_at,
            effective_zone: row.effective_zone,
        }
    }
}

/// An approval with its release (`$1` is the project).
const APPROVALS: &str = "SELECT a.id, a.release_id, r.major, r.minor, r.patch, r.notes, \
     r.created_by AS release_created_by, a.requested_by, a.requested_at, a.justification, a.status, a.decided_by, \
     a.decided_at, a.reason, a.deployment_id, a.effective_at, a.effective_zone \
     FROM approvals a JOIN releases r ON r.id = a.release_id WHERE a.project_id = $1";

#[derive(sqlx::FromRow)]
struct FrozenRow {
    decision_id: Uuid,
    key: String,
    version_number: i32,
    #[sqlx(flatten)]
    tests: TestSummary,
    content: serde_json::Value,
}

impl FrozenRow {
    /// The version's input contract. One saved before contracts were checked may be unusable;
    /// it then counts as none, as the engine treats it.
    fn schema(&self) -> Option<serde_json::Value> {
        contract::input_schema(&self.content).ok().flatten()
    }
}

/// When a production release should take effect, as the request names it (DNK-78).
///
/// The instant decides and the Runtime compares in UTC. The zone is kept beside it for the
/// reader: "1 January, 00:00 Africa/Douala" tells an auditor what the bank published, which
/// "2026-12-31T23:00:00Z" does not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Schedule<'a> {
    pub effective_at: DateTime<Utc>,
    pub zone: Option<&'a str>,
}

/// The longest IANA zone name is well under this; it is a guard, not a rule.
pub const MAX_ZONE_CHARS: usize = 64;

#[derive(sqlx::FromRow)]
struct DueEmail {
    id: Uuid,
    recipient: String,
    subject: String,
    body: String,
    attempts: i32,
}

impl Releases {
    /// Asks for the release live on staging to go to production (editors).
    /// `owners` are the project's owners; those who may decide are emailed.
    pub async fn request_approval(
        &self,
        access: &Access,
        release_id: Uuid,
        justification: Option<&str>,
        schedule: Option<Schedule<'_>>,
        owners: Vec<Approver>,
    ) -> Result<Approval, ReleaseError> {
        let project = self.projects.get(access).await?;
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        authorize_change(&mut tx, access, Role::Editor).await?;
        let release: Option<(SemVer, Uuid)> = sqlx::query_as(
            "SELECT major, minor, patch, created_by FROM releases WHERE project_id = $1 AND id = $2",
        )
        .bind(access.project_id())
        .bind(release_id)
        .fetch_optional(&mut *tx)
        .await?
        .map(|(major, minor, patch, created_by)| (SemVer { major, minor, patch }, created_by));
        let (version, created_by) = release.ok_or(ReleaseError::NotFound)?;
        if live_release(&mut tx, access.project_id(), Environment::Staging, now).await?
            != Some(release_id)
        {
            return Err(ReleaseError::NotOnStaging);
        }
        let approvers: Vec<Approver> = owners
            .into_iter()
            .filter(|owner| owner.user_id != created_by && owner.user_id != access.user_id())
            .collect();
        if approvers.is_empty() {
            return Err(ReleaseError::NoApprover);
        }

        let justification = justification.map(str::trim).filter(|text| !text.is_empty());
        if justification.is_some_and(|text| text.chars().count() > MAX_JUSTIFICATION_CHARS) {
            return Err(ReleaseError::InvalidJustification);
        }
        // A date already past would take effect the moment it is published, which is a
        // deployment, not a schedule. Say so rather than publish something else.
        if schedule.is_some_and(|schedule| schedule.effective_at <= now) {
            return Err(ReleaseError::EffectiveDatePast);
        }
        if schedule.is_some_and(|schedule| {
            schedule
                .zone
                .is_some_and(|zone| zone.trim().is_empty() || zone.chars().count() > MAX_ZONE_CHARS)
        }) {
            return Err(ReleaseError::InvalidTimeZone);
        }
        let frozen_decisions = frozen(&mut tx, release_id).await?;
        let contents: std::collections::BTreeMap<String, serde_json::Value> = frozen_decisions
            .iter()
            .map(|decision| (decision.key.clone(), decision.content.clone()))
            .collect();
        let mut protected_fields = std::collections::BTreeSet::new();
        for decision in &frozen_decisions {
            if let Some(schema) = decision.schema() {
                protected_fields.extend(contract::protected_reads(
                    &contents,
                    &decision.key,
                    &schema,
                ));
            }
        }
        if !protected_fields.is_empty() && justification.is_none() {
            return Err(ReleaseError::ProtectedFieldJustificationRequired(
                protected_fields.into_iter().collect(),
            ));
        }

        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO approvals (id, project_id, release_id, requested_by, requested_at, justification, \
             effective_at, effective_zone, status) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'pending')",
        )
        .bind(id)
        .bind(access.project_id())
        .bind(release_id)
        .bind(access.user_id())
        .bind(now)
        .bind(justification)
        .bind(schedule.map(|schedule| schedule.effective_at))
        .bind(schedule.and_then(|schedule| schedule.zone))
        .execute(&mut *tx)
        .await
        .map_err(|err| unique_or(err, ReleaseError::ApprovalPending))?;
        for approver in &approvers {
            let link = format!(
                "{}/{}/projects/approval/?p={}&a={id}",
                self.settings.public_url.trim_end_matches('/'),
                approver.language.as_str(),
                project.key,
            );
            let email = crate::emails::approval_requested(
                approver.language,
                &project.name,
                &version.to_string(),
                &link,
            );
            sqlx::query(
                "INSERT INTO approval_emails (id, approval_id, recipient, subject, body, created_at, \
                 next_attempt_at) VALUES ($1, $2, $3, $4, $5, $6, $6)",
            )
            .bind(Uuid::new_v4())
            .bind(id)
            .bind(&approver.email)
            .bind(&email.subject)
            .bind(&email.body)
            .bind(now)
            .execute(&mut *tx)
            .await?;
        }
        donka_audit::record(
            &mut tx,
            Event::new(now, Some(access.user_id()), Action::ApprovalRequested)
                .in_project(access.project_id())
                .with_details(json!({
                    "version": version.to_string(),
                    "justification": justification,
                    "protectedFields": protected_fields,
                })),
        )
        .await?;
        let approval = load(&mut tx, access.project_id(), id).await?;
        tx.commit().await?;
        self.emails.notify_one();
        Ok(approval)
    }

    /// The project's approval requests, newest first (any member).
    pub async fn approvals(
        &self,
        access: &Access,
        page: PageRequest,
    ) -> Result<Page<Approval>, ReleaseError> {
        let rows: Vec<ApprovalRow> = sqlx::query_as(sql(format!(
            "{APPROVALS} ORDER BY a.seq DESC LIMIT $2 OFFSET $3"
        )))
        .bind(access.project_id())
        .bind(page.limit)
        .bind(page.offset)
        .fetch_all(&self.pool)
        .await?;
        let (total,): (i64,) =
            sqlx::query_as("SELECT count(*) FROM approvals WHERE project_id = $1")
                .bind(access.project_id())
                .fetch_one(&self.pool)
                .await?;
        Ok(Page {
            items: rows.into_iter().map(Approval::from).collect(),
            total,
        })
    }

    /// One request with what it would change in production (any member).
    pub async fn approval(
        &self,
        access: &Access,
        id: Uuid,
    ) -> Result<ApprovalReview, ReleaseError> {
        let mut conn = self.pool.acquire().await?;
        let approval = load(&mut conn, access.project_id(), id).await?;
        // Compared with what production ran before the request's own deployment,
        // when it was decided, or now.
        let production = production_before(&mut conn, access.project_id(), &approval).await?;
        let production_version: Option<SemVer> = match production {
            Some(release) => {
                sqlx::query_as("SELECT major, minor, patch FROM releases WHERE id = $1")
                    .bind(release)
                    .fetch_optional(&mut *conn)
                    .await?
            }
            None => None,
        };
        let from = match production {
            Some(release) => frozen(&mut conn, release).await?,
            None => Vec::new(),
        };
        let to = frozen(&mut conn, approval.release_id).await?;
        let mut changes = compare(&from, &to);
        let contents: Vec<(Uuid, &serde_json::Value)> = to
            .iter()
            .map(|row| (row.decision_id, &row.content))
            .collect();
        let findings = self.decisions.findings_of(access, &contents).await?;
        for (row, found) in to.iter().zip(findings) {
            if let Some(change) = changes
                .iter_mut()
                .find(|c| c.decision_id == row.decision_id)
            {
                change.findings = found;
            }
        }
        let tests = to
            .iter()
            .fold(TestSummary::default(), |sum, row| TestSummary {
                passed: sum.passed + row.tests.passed,
                failed: sum.failed + row.tests.failed,
                errors: sum.errors + row.tests.errors,
            });
        Ok(ApprovalReview {
            approval,
            production: production_version,
            changes,
            tests,
        })
    }

    /// Approves a request and queues the production deployment (owners who
    /// neither made the release nor asked).
    pub async fn approve(&self, access: &Access, id: Uuid) -> Result<Approval, ReleaseError> {
        let project = self.projects.get(access).await?;
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        authorize_change(&mut tx, access, Role::Owner).await?;
        let current = lock_pending(&mut tx, access.project_id(), id).await?;
        if current.is_author(access.user_id()) {
            return Err(ReleaseError::SelfApproval);
        }
        let deployment = enqueue(
            &mut tx,
            access,
            &project,
            Queued {
                environment: Environment::Production,
                release_id: current.release_id,
                reason: DeploymentReason::Deploy,
                rollback_reason: None,
                // The date the second owner approved, not a new one.
                effective_at: current.effective_at,
                effective_zone: current.effective_zone.as_deref(),
            },
            now,
        )
        .await?;
        let outcome = Outcome::Approved(deployment);
        decide(&mut tx, access, id, outcome, now).await?;
        let version = current.release_version.to_string();
        for action in [Action::ApprovalApproved, Action::ReleaseDeployed] {
            donka_audit::record(
                &mut tx,
                Event::new(now, Some(access.user_id()), action)
                    .in_project(access.project_id())
                    .with_details(json!({ "version": version, "environment": "production" })),
            )
            .await?;
        }
        // Approving a dated release schedules it: the artifact goes out now and the Runtime
        // holds it until the instant (DNK-78).
        if let Some(effective_at) = current.effective_at {
            donka_audit::record(
                &mut tx,
                Event::new(now, Some(access.user_id()), Action::ReleaseScheduled)
                    .in_project(access.project_id())
                    .with_details(json!({
                        "version": version,
                        "environment": "production",
                        "effectiveAt": effective_at,
                        "timeZone": current.effective_zone,
                    })),
            )
            .await?;
        }
        let approval = load(&mut tx, access.project_id(), id).await?;
        tx.commit().await?;
        self.outbox.notify_one();
        Ok(approval)
    }

    /// Rejects a request with a reason (owners who neither made the release nor asked).
    pub async fn reject(
        &self,
        access: &Access,
        id: Uuid,
        reason: &str,
    ) -> Result<Approval, ReleaseError> {
        let reason = reason.trim();
        if reason.is_empty() || reason.chars().count() > MAX_REASON_CHARS {
            return Err(ReleaseError::InvalidReason);
        }
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        authorize_change(&mut tx, access, Role::Owner).await?;
        let current = lock_pending(&mut tx, access.project_id(), id).await?;
        if current.is_author(access.user_id()) {
            return Err(ReleaseError::SelfApproval);
        }
        decide(&mut tx, access, id, Outcome::Rejected(reason), now).await?;
        donka_audit::record(
            &mut tx,
            Event::new(now, Some(access.user_id()), Action::ApprovalRejected)
                .in_project(access.project_id())
                .with_details(json!({
                    "version": current.release_version.to_string(),
                    "reason": reason,
                })),
        )
        .await?;
        let approval = load(&mut tx, access.project_id(), id).await?;
        tx.commit().await?;
        Ok(approval)
    }

    /// Withdraws a request (the person who asked).
    pub async fn withdraw(&self, access: &Access, id: Uuid) -> Result<Approval, ReleaseError> {
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        authorize_change(&mut tx, access, Role::Editor).await?;
        let current = lock_pending(&mut tx, access.project_id(), id).await?;
        if current.requested_by != access.user_id() {
            return Err(ReleaseError::NotRequester);
        }
        decide(&mut tx, access, id, Outcome::Withdrawn, now).await?;
        donka_audit::record(
            &mut tx,
            Event::new(now, Some(access.user_id()), Action::ApprovalWithdrawn)
                .in_project(access.project_id())
                .with_details(json!({ "version": current.release_version.to_string() })),
        )
        .await?;
        let approval = load(&mut tx, access.project_id(), id).await?;
        tx.commit().await?;
        Ok(approval)
    }

    /// The releases production can be rolled back to: each one approved for
    /// production once, except the one live now, newest first (any member).
    pub async fn rollback_targets(
        &self,
        access: &Access,
    ) -> Result<Vec<ReleaseSummary>, ReleaseError> {
        let mut conn = self.pool.acquire().await?;
        let live = live_release(
            &mut conn,
            access.project_id(),
            Environment::Production,
            self.clock.now(),
        )
        .await?;
        let rows: Vec<SummaryRow> = sqlx::query_as(sql(format!(
            "{SUMMARY} AND EXISTS (SELECT 1 FROM approvals a WHERE a.release_id = r.id \
             AND a.status = 'approved') AND r.id IS DISTINCT FROM $2 \
             ORDER BY r.major DESC, r.minor DESC, r.patch DESC"
        )))
        .bind(access.project_id())
        .bind(live)
        .fetch_all(&mut *conn)
        .await?;
        Ok(rows.into_iter().map(ReleaseSummary::from).collect())
    }

    /// Cancels a production schedule before its instant (owners).
    ///
    /// The release that is in force now is published again with no date, which is what the
    /// Runtime reads to drop what it was holding. When nothing is in force yet — a first
    /// production release that was scheduled — there is nothing to put back, so the artifact
    /// is withdrawn and the environment serves nothing, as it did before the schedule.
    pub async fn cancel_schedule(
        &self,
        access: &Access,
    ) -> Result<Option<Deployment>, ReleaseError> {
        let project = self.projects.get(access).await?;
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        authorize_change(&mut tx, access, Role::Owner).await?;
        let waiting: Option<(Uuid, Uuid, DateTime<Utc>)> = sqlx::query_as(
            "SELECT id, release_id, effective_at FROM deployments              WHERE project_id = $1 AND environment = 'production' AND effective_at > $2              AND superseded_at IS NULL AND abandoned_at IS NULL              ORDER BY seq DESC LIMIT 1",
        )
        .bind(access.project_id())
        .bind(now)
        .fetch_optional(&mut *tx)
        .await?;
        let (_, scheduled_release, effective_at) = waiting.ok_or(ReleaseError::NoSchedule)?;
        let version = version_of(&mut tx, scheduled_release).await?;

        // What production is deciding with right now, which is never the one being cancelled.
        let live = live_release(&mut tx, access.project_id(), Environment::Production, now).await?;
        let deployment = match live {
            Some(release_id) => {
                let id = enqueue(
                    &mut tx,
                    access,
                    &project,
                    Queued {
                        environment: Environment::Production,
                        release_id,
                        reason: DeploymentReason::Deploy,
                        rollback_reason: None,
                        effective_at: None,
                        effective_zone: None,
                    },
                    now,
                )
                .await?;
                Some(
                    load_deployment(&mut tx, access.project_id(), Environment::Production, id)
                        .await?,
                )
            }
            None => None,
        };
        // What was waiting goes out whatever happens: with nothing in force the publisher
        // withdraws the artifact, and with a release in force the republish above already
        // carries no date. Left standing, the schedule would still be found by another
        // cancel and would still come into force at its instant.
        sqlx::query(
            "UPDATE deployments SET superseded_at = $2              WHERE project_id = $1 AND environment = 'production'              AND effective_at IS NOT NULL AND applied_at IS NULL AND superseded_at IS NULL",
        )
        .bind(access.project_id())
        .bind(now)
        .execute(&mut *tx)
        .await?;
        donka_audit::record(
            &mut tx,
            Event::new(
                now,
                Some(access.user_id()),
                Action::ReleaseScheduleCancelled,
            )
            .in_project(access.project_id())
            .with_details(json!({
                "version": version.to_string(),
                "environment": "production",
                "effectiveAt": effective_at,
            })),
        )
        .await?;
        tx.commit().await?;
        self.outbox.notify_one();
        Ok(deployment)
    }

    /// Records every schedule whose instant has passed, once each.
    ///
    /// Studio does not switch anything: the Runtime does that from the artifact it already
    /// holds. This only writes what an environment and its audit should say, so a reader can
    /// see when a policy came into force. No actor, because no person acted.
    pub async fn apply_due_schedules(&self) -> Result<usize, ReleaseError> {
        let now = self.clock.now();
        let mut applied = 0;
        for _ in 0..SCHEDULE_BATCH {
            let mut tx = self.pool.begin().await?;
            let due: Option<(Uuid, String, Uuid, DateTime<Utc>)> = sqlx::query_as(
                "SELECT project_id, environment, release_id, effective_at FROM deployments                  WHERE effective_at IS NOT NULL AND applied_at IS NULL AND published_at IS NOT NULL                  AND superseded_at IS NULL AND effective_at <= $1 ORDER BY effective_at LIMIT 1                  FOR UPDATE SKIP LOCKED",
            )
            .bind(now)
            .fetch_optional(&mut *tx)
            .await?;
            let Some((project_id, environment, release_id, effective_at)) = due else {
                tx.rollback().await?;
                break;
            };
            // One schedule can be published more than once — issuing a Runtime token
            // republishes the environment, date and all — and it comes into force once.
            sqlx::query(
                "UPDATE deployments SET applied_at = $5                  WHERE project_id = $1 AND environment = $2 AND release_id = $3                  AND effective_at = $4 AND applied_at IS NULL AND published_at IS NOT NULL                  AND superseded_at IS NULL",
            )
            .bind(project_id)
            .bind(&environment)
            .bind(release_id)
            .bind(effective_at)
            .bind(now)
            .execute(&mut *tx)
            .await?;
            let version = version_of(&mut tx, release_id).await?;
            donka_audit::record(
                &mut tx,
                Event::new(now, None, Action::ReleaseScheduleApplied)
                    .in_project(project_id)
                    .with_details(json!({
                        "version": version.to_string(),
                        "environment": environment,
                        "effectiveAt": effective_at,
                    })),
            )
            .await?;
            tx.commit().await?;
            applied += 1;
        }
        Ok(applied)
    }

    /// Puts a release once approved for production back in production, with
    /// a reason and without a new approval (owners). A request waiting for
    /// approval stays as it is.
    pub async fn rollback(
        &self,
        access: &Access,
        release_id: Uuid,
        reason: &str,
    ) -> Result<Deployment, ReleaseError> {
        let reason = reason.trim();
        if reason.is_empty() || reason.chars().count() > MAX_REASON_CHARS {
            return Err(ReleaseError::InvalidReason);
        }
        let project = self.projects.get(access).await?;
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        authorize_change(&mut tx, access, Role::Owner).await?;
        let target: Option<SemVer> = sqlx::query_as(
            "SELECT major, minor, patch FROM releases WHERE project_id = $1 AND id = $2",
        )
        .bind(access.project_id())
        .bind(release_id)
        .fetch_optional(&mut *tx)
        .await?;
        let target = target.ok_or(ReleaseError::NotFound)?;
        let (approved,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM approvals WHERE project_id = $1 AND release_id = $2 \
             AND status = 'approved')",
        )
        .bind(access.project_id())
        .bind(release_id)
        .fetch_one(&mut *tx)
        .await?;
        if !approved {
            return Err(ReleaseError::NeverApproved);
        }
        let live = live_release(&mut tx, access.project_id(), Environment::Production, now).await?;
        if live == Some(release_id) {
            return Err(ReleaseError::AlreadyLive);
        }
        let from: Option<SemVer> = match live {
            Some(live) => {
                sqlx::query_as("SELECT major, minor, patch FROM releases WHERE id = $1")
                    .bind(live)
                    .fetch_optional(&mut *tx)
                    .await?
            }
            None => None,
        };
        let id = enqueue(
            &mut tx,
            access,
            &project,
            Queued {
                environment: Environment::Production,
                release_id,
                reason: DeploymentReason::Rollback,
                rollback_reason: Some(reason),
                effective_at: None,
                effective_zone: None,
            },
            now,
        )
        .await?;
        donka_audit::record(
            &mut tx,
            Event::new(now, Some(access.user_id()), Action::ReleaseRolledBack)
                .in_project(access.project_id())
                .with_details(json!({
                    "from": from.map(|v| v.to_string()),
                    "version": target.to_string(),
                    "reason": reason,
                })),
        )
        .await?;
        let deployment =
            load_deployment(&mut tx, access.project_id(), Environment::Production, id).await?;
        tx.commit().await?;
        self.outbox.notify_one();
        Ok(deployment)
    }

    /// Resolves when an approval email has been queued since the last call.
    pub async fn email_queued(&self) {
        self.emails.notified().await;
    }

    /// Sends the approval emails that are due, each in its own transaction,
    /// and returns how many were sent. Safe to run from several instances.
    pub async fn deliver_due_emails(
        &self,
        mailer: &dyn Mailer,
        organisation: Option<&str>,
    ) -> Result<usize, ReleaseError> {
        let mut sent = 0;
        for _ in 0..EMAIL_BATCH {
            let now = self.clock.now();
            let mut tx = self.pool.begin().await?;
            let due: Option<DueEmail> = sqlx::query_as(
                "SELECT id, recipient, subject, body, attempts FROM approval_emails \
                 WHERE sent_at IS NULL AND abandoned_at IS NULL AND next_attempt_at <= $1 \
                 ORDER BY next_attempt_at LIMIT 1 FOR UPDATE SKIP LOCKED",
            )
            .bind(now)
            .fetch_optional(&mut *tx)
            .await?;
            let Some(due) = due else { break };
            let attempts = due.attempts.saturating_add(1);
            let email = Email {
                to: due.recipient,
                subject: due.subject,
                text: due.body,
            }
            .signed(organisation);
            match mailer.send(&email).await {
                Ok(()) => {
                    sqlx::query(
                        "UPDATE approval_emails SET sent_at = $2, attempts = $3, last_error = NULL \
                         WHERE id = $1",
                    )
                    .bind(due.id)
                    .bind(now)
                    .bind(attempts)
                    .execute(&mut *tx)
                    .await?;
                    sent += 1;
                }
                Err(err) => {
                    let max = i32::try_from(self.settings.email_max_attempts).unwrap_or(i32::MAX);
                    let abandoned_at = (err.is_permanent() || attempts >= max).then_some(now);
                    if abandoned_at.is_some() {
                        tracing::error!(email_id = %due.id, %err, attempts, "approval email abandoned");
                    } else {
                        tracing::warn!(email_id = %due.id, %err, attempts, "approval email not sent; will retry");
                    }
                    sqlx::query(
                        "UPDATE approval_emails SET attempts = $2, last_error = $3, \
                         next_attempt_at = $4, abandoned_at = $5 WHERE id = $1",
                    )
                    .bind(due.id)
                    .bind(attempts)
                    .bind(err.to_string())
                    .bind(now + crate::retry_delay(attempts))
                    .bind(abandoned_at)
                    .execute(&mut *tx)
                    .await?;
                }
            }
            tx.commit().await?;
        }
        Ok(sent)
    }
}

async fn load(
    conn: &mut sqlx::PgConnection,
    project_id: Uuid,
    id: Uuid,
) -> Result<Approval, ReleaseError> {
    let row: Option<ApprovalRow> = sqlx::query_as(sql(format!("{APPROVALS} AND a.id = $2")))
        .bind(project_id)
        .bind(id)
        .fetch_optional(conn)
        .await?;
    row.map(Approval::from)
        .ok_or(ReleaseError::ApprovalNotFound)
}

/// How a pending request ends.
enum Outcome<'a> {
    /// With the production deployment it queued.
    Approved(Uuid),
    Rejected(&'a str),
    Withdrawn,
}

/// A request that is still pending, locked until the transaction ends: a
/// second owner deciding at the same moment waits, then finds it decided.
async fn lock_pending(
    tx: &mut Tx<'_>,
    project_id: Uuid,
    id: Uuid,
) -> Result<Approval, ReleaseError> {
    let row: Option<ApprovalRow> =
        sqlx::query_as(sql(format!("{APPROVALS} AND a.id = $2 FOR UPDATE OF a")))
            .bind(project_id)
            .bind(id)
            .fetch_optional(&mut **tx)
            .await?;
    let approval = row
        .map(Approval::from)
        .ok_or(ReleaseError::ApprovalNotFound)?;
    if approval.status != ApprovalStatus::Pending {
        return Err(ReleaseError::AlreadyDecided);
    }
    Ok(approval)
}

/// Records how a request locked by [`lock_pending`] ended.
async fn decide(
    tx: &mut Tx<'_>,
    access: &Access,
    id: Uuid,
    outcome: Outcome<'_>,
    now: DateTime<Utc>,
) -> Result<(), ReleaseError> {
    let (status, reason, deployment) = match outcome {
        Outcome::Approved(deployment) => (ApprovalStatus::Approved, None, Some(deployment)),
        Outcome::Rejected(reason) => (ApprovalStatus::Rejected, Some(reason), None),
        Outcome::Withdrawn => (ApprovalStatus::Withdrawn, None, None),
    };
    sqlx::query(
        "UPDATE approvals SET status = $2, decided_by = $3, decided_at = $4, reason = $5, \
         deployment_id = $6 WHERE id = $1",
    )
    .bind(id)
    .bind(status.as_str())
    .bind(access.user_id())
    .bind(now)
    .bind(reason)
    .bind(deployment)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// The release an environment runs now.
/// A release's version, for an audit entry that names what changed.
async fn version_of(
    conn: &mut sqlx::PgConnection,
    release_id: Uuid,
) -> Result<SemVer, ReleaseError> {
    let row: Option<SemVer> =
        sqlx::query_as("SELECT major, minor, patch FROM releases WHERE id = $1")
            .bind(release_id)
            .fetch_optional(conn)
            .await?;
    row.ok_or(ReleaseError::NotFound)
}

/// What the environment is running now. A release published but waiting for its instant is
/// not it: the Runtime holds that artifact without serving it, so until the instant the
/// release before it is still the one deciding (DNK-78).
async fn live_release(
    conn: &mut sqlx::PgConnection,
    project_id: Uuid,
    environment: Environment,
    now: DateTime<Utc>,
) -> Result<Option<Uuid>, ReleaseError> {
    let row: Option<(Uuid,)> = sqlx::query_as(
        "SELECT release_id FROM deployments WHERE project_id = $1 AND environment = $2 \
         AND published_at IS NOT NULL AND (effective_at IS NULL OR effective_at <= $3) \
         ORDER BY published_at DESC LIMIT 1",
    )
    .bind(project_id)
    .bind(environment.as_str())
    .bind(now)
    .fetch_optional(conn)
    .await?;
    Ok(row.map(|(id,)| id))
}

/// The release production ran before a request's outcome: before the
/// deployment an approval queued, when a rejection or withdrawal happened, or
/// now while the request waits.
async fn production_before(
    conn: &mut sqlx::PgConnection,
    project_id: Uuid,
    approval: &Approval,
) -> Result<Option<Uuid>, ReleaseError> {
    let row: Option<(Uuid,)> = sqlx::query_as(
        "SELECT release_id FROM deployments WHERE project_id = $1 AND environment = 'production' \
         AND published_at IS NOT NULL \
         AND ($2::uuid IS NULL OR seq < (SELECT seq FROM deployments WHERE id = $2)) \
         AND ($2::uuid IS NOT NULL OR $3::timestamptz IS NULL OR published_at <= $3) \
         ORDER BY seq DESC LIMIT 1",
    )
    .bind(project_id)
    .bind(approval.deployment_id)
    .bind(approval.decided_at)
    .fetch_optional(conn)
    .await?;
    Ok(row.map(|(id,)| id))
}

async fn frozen(
    conn: &mut sqlx::PgConnection,
    release_id: Uuid,
) -> Result<Vec<FrozenRow>, ReleaseError> {
    Ok(sqlx::query_as(
        "SELECT decision_id, key, version_number, tests_passed AS passed, tests_failed AS failed, \
         tests_errors AS errors, content FROM release_decisions WHERE release_id = $1 ORDER BY key",
    )
    .bind(release_id)
    .fetch_all(conn)
    .await?)
}

/// Decisions changed first, then added, removed and unchanged, each by key.
fn compare(from: &[FrozenRow], to: &[FrozenRow]) -> Vec<DecisionChange> {
    let mut changes: Vec<DecisionChange> = to
        .iter()
        .map(|new| {
            let old = from.iter().find(|old| old.decision_id == new.decision_id);
            let before = old.and_then(FrozenRow::schema);
            DecisionChange {
                key: new.key.clone(),
                decision_id: new.decision_id,
                change: match old {
                    None => Change::Added,
                    Some(old) if old.version_number != new.version_number => Change::Changed,
                    Some(_) => Change::Unchanged,
                },
                from_version: old.map(|old| old.version_number),
                to_version: Some(new.version_number),
                tests: Some(new.tests),
                contract: breaking_first(contract::diff(before.as_ref(), new.schema().as_ref())),
                findings: Vec::new(),
            }
        })
        .collect();
    changes.extend(
        from.iter()
            .filter(|old| !to.iter().any(|new| new.decision_id == old.decision_id))
            .map(|old| DecisionChange {
                key: old.key.clone(),
                decision_id: old.decision_id,
                change: Change::Removed,
                from_version: Some(old.version_number),
                to_version: None,
                tests: None,
                contract: breaking_first(contract::diff(old.schema().as_ref(), None)),
                findings: Vec::new(),
            }),
    );
    let rank = |change: Change| match change {
        Change::Changed => 0,
        Change::Added => 1,
        Change::Removed => 2,
        Change::Unchanged => 3,
    };
    changes.sort_by(|a, b| rank(a.change).cmp(&rank(b.change)).then(a.key.cmp(&b.key)));
    changes
}

fn breaking_first(mut changes: Vec<contract::Change>) -> Vec<contract::Change> {
    changes.sort_by_key(|change| !change.breaking);
    changes
}

#[cfg(test)]
#[path = "approval/tests.rs"]
mod tests;
