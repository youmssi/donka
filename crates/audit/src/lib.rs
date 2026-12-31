//! Audit module: who changed what, and when.
//!
//! Modules call [`record`] with the transaction of the change itself, so an
//! event exists exactly when the change was committed. Rows are never updated
//! or deleted: the table has an append-only trigger and the application role
//! holds no UPDATE, DELETE or TRUNCATE privilege on it (migration
//! `20260929000001_audit_events.sql`).

use chrono::{DateTime, Utc};
use donka_db::PgPool;
use donka_shared::page::{Page, PageRequest};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::PgConnection;
use uuid::Uuid;

/// Most rows one CSV export returns; a narrower filter gets the rest.
pub const MAX_EXPORT_ROWS: i64 = 50_000;

/// Every kind of state change. The stored text is part of the audit record:
/// never rename a value, only add new ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "text")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum Action {
    #[serde(rename = "user.signed_in")]
    #[sqlx(rename = "user.signed_in")]
    UserSignedIn,
    /// The organisation identity provider changed a person's instance role.
    #[serde(rename = "user.admin_role_changed")]
    #[sqlx(rename = "user.admin_role_changed")]
    UserAdminRoleChanged,
    /// A wrong password for an existing account; `details.locked` when it locked the account.
    #[serde(rename = "user.sign_in_failed")]
    #[sqlx(rename = "user.sign_in_failed")]
    UserSignInFailed,
    #[serde(rename = "user.signed_out")]
    #[sqlx(rename = "user.signed_out")]
    UserSignedOut,
    /// From an invitation, a reset or the first-administrator link.
    #[serde(rename = "user.password_set")]
    #[sqlx(rename = "user.password_set")]
    UserPasswordSet,
    #[serde(rename = "user.password_reset_requested")]
    #[sqlx(rename = "user.password_reset_requested")]
    UserPasswordResetRequested,
    #[serde(rename = "user.invited")]
    #[sqlx(rename = "user.invited")]
    UserInvited,
    /// A second sign-in step (authenticator app) was turned on.
    #[serde(rename = "user.second_step_enabled")]
    #[sqlx(rename = "user.second_step_enabled")]
    UserSecondStepEnabled,
    /// The person turned their second sign-in step off.
    #[serde(rename = "user.second_step_removed")]
    #[sqlx(rename = "user.second_step_removed")]
    UserSecondStepRemoved,
    /// An administrator removed a person's second sign-in step (lost device).
    #[serde(rename = "user.second_step_reset")]
    #[sqlx(rename = "user.second_step_reset")]
    UserSecondStepReset,
    /// A recovery code replaced the authenticator code at sign-in; `details.remaining` codes are left.
    #[serde(rename = "user.recovery_code_used")]
    #[sqlx(rename = "user.recovery_code_used")]
    UserRecoveryCodeUsed,
    /// New recovery codes replaced the previous ones.
    #[serde(rename = "user.recovery_codes_regenerated")]
    #[sqlx(rename = "user.recovery_codes_regenerated")]
    UserRecoveryCodesRegenerated,
    #[serde(rename = "project.created")]
    #[sqlx(rename = "project.created")]
    ProjectCreated,
    #[serde(rename = "project.updated")]
    #[sqlx(rename = "project.updated")]
    ProjectUpdated,
    #[serde(rename = "project.archived")]
    #[sqlx(rename = "project.archived")]
    ProjectArchived,
    #[serde(rename = "project.restored")]
    #[sqlx(rename = "project.restored")]
    ProjectRestored,
    /// The project was downloaded as a pack file (DNK-43).
    #[serde(rename = "project.exported")]
    #[sqlx(rename = "project.exported")]
    ProjectExported,
    /// A new project was made from this one (DNK-43); the copy's own log says where it came from.
    #[serde(rename = "project.duplicated")]
    #[sqlx(rename = "project.duplicated")]
    ProjectDuplicated,
    #[serde(rename = "member.added")]
    #[sqlx(rename = "member.added")]
    MemberAdded,
    #[serde(rename = "member.role_changed")]
    #[sqlx(rename = "member.role_changed")]
    MemberRoleChanged,
    #[serde(rename = "member.removed")]
    #[sqlx(rename = "member.removed")]
    MemberRemoved,
    #[serde(rename = "decision.created")]
    #[sqlx(rename = "decision.created")]
    DecisionCreated,
    #[serde(rename = "decision.deleted")]
    #[sqlx(rename = "decision.deleted")]
    DecisionDeleted,
    #[serde(rename = "decision.version_saved")]
    #[sqlx(rename = "decision.version_saved")]
    DecisionVersionSaved,
    #[serde(rename = "decision.finding_acknowledged")]
    #[sqlx(rename = "decision.finding_acknowledged")]
    DecisionFindingAcknowledged,
    #[serde(rename = "decision.version_restored")]
    #[sqlx(rename = "decision.version_restored")]
    DecisionVersionRestored,
    #[serde(rename = "scenario.created")]
    #[sqlx(rename = "scenario.created")]
    ScenarioCreated,
    #[serde(rename = "scenario.updated")]
    #[sqlx(rename = "scenario.updated")]
    ScenarioUpdated,
    #[serde(rename = "scenario.deleted")]
    #[sqlx(rename = "scenario.deleted")]
    ScenarioDeleted,
    #[serde(rename = "release.created")]
    #[sqlx(rename = "release.created")]
    ReleaseCreated,
    #[serde(rename = "release.deployed")]
    #[sqlx(rename = "release.deployed")]
    ReleaseDeployed,
    #[serde(rename = "token.issued")]
    #[sqlx(rename = "token.issued")]
    TokenIssued,
    #[serde(rename = "token.revoked")]
    #[sqlx(rename = "token.revoked")]
    TokenRevoked,
    #[serde(rename = "release.rolled_back")]
    #[sqlx(rename = "release.rolled_back")]
    ReleaseRolledBack,
    #[serde(rename = "approval.requested")]
    #[sqlx(rename = "approval.requested")]
    ApprovalRequested,
    #[serde(rename = "approval.approved")]
    #[sqlx(rename = "approval.approved")]
    ApprovalApproved,
    #[serde(rename = "approval.rejected")]
    #[sqlx(rename = "approval.rejected")]
    ApprovalRejected,
    #[serde(rename = "approval.withdrawn")]
    #[sqlx(rename = "approval.withdrawn")]
    ApprovalWithdrawn,
    /// Someone opened a decision record (it holds personal data).
    #[serde(rename = "decision_record.viewed")]
    #[sqlx(rename = "decision_record.viewed")]
    DecisionRecordViewed,
    /// A stability snapshot read many records as bin counts (DNK-57).
    #[serde(rename = "decision_records.aggregated")]
    #[sqlx(rename = "decision_records.aggregated")]
    DecisionRecordsAggregated,
    #[serde(rename = "decision_record.replayed")]
    #[sqlx(rename = "decision_record.replayed")]
    DecisionRecordReplayed,
    /// Someone opened a request sent from Fieldkit (it holds personal data, DNK-93).
    #[serde(rename = "intake_request.viewed")]
    #[sqlx(rename = "intake_request.viewed")]
    IntakeRequestViewed,
    /// Call-back numbers left on intake requests were erased after their delay (DNK-80); no
    /// actor.
    #[serde(rename = "intake_callbacks.erased")]
    #[sqlx(rename = "intake_callbacks.erased")]
    IntakeCallbacksErased,
    /// A request was given to a member, or to nobody (DNK-81).
    #[serde(rename = "intake_request.assigned")]
    #[sqlx(rename = "intake_request.assigned")]
    IntakeRequestAssigned,
    #[serde(rename = "intake_request.status_changed")]
    #[sqlx(rename = "intake_request.status_changed")]
    IntakeRequestStatusChanged,
    #[serde(rename = "intake_call.logged")]
    #[sqlx(rename = "intake_call.logged")]
    IntakeCallLogged,
    #[serde(rename = "intake_rule.created")]
    #[sqlx(rename = "intake_rule.created")]
    IntakeRuleCreated,
    #[serde(rename = "intake_rule.removed")]
    #[sqlx(rename = "intake_rule.removed")]
    IntakeRuleRemoved,
    /// An owner set how a product's requests are verified at the branch (DNK-82).
    #[serde(rename = "verification_settings.changed")]
    #[sqlx(rename = "verification_settings.changed")]
    VerificationSettingsChanged,
    /// An officer looked a customer up in the core banking system for a request (DNK-82).
    #[serde(rename = "intake_customer.looked_up")]
    #[sqlx(rename = "intake_customer.looked_up")]
    IntakeCustomerLookedUp,
    /// An officer recorded which documents a request has, with their expiry dates (DNK-82).
    #[serde(rename = "intake_documents.recorded")]
    #[sqlx(rename = "intake_documents.recorded")]
    IntakeDocumentsRecorded,
    /// The release evaluated a request's verified values, after its screening (DNK-82).
    #[serde(rename = "intake_request.verified")]
    #[sqlx(rename = "intake_request.verified")]
    IntakeRequestVerified,
    /// The screening found a match: the request goes to compliance (DNK-82).
    #[serde(rename = "intake_request.screening_hit")]
    #[sqlx(rename = "intake_request.screening_hit")]
    IntakeScreeningHit,
    /// An officer overrode a request's verified result, with a reason (DNK-82).
    #[serde(rename = "intake_request.overridden")]
    #[sqlx(rename = "intake_request.overridden")]
    IntakeRequestOverridden,
    /// A second person confirmed an override (DNK-82).
    #[serde(rename = "intake_override.confirmed")]
    #[sqlx(rename = "intake_override.confirmed")]
    IntakeOverrideConfirmed,
    /// Someone exported a request's pre-assessment sheet (DNK-82).
    #[serde(rename = "intake_sheet.exported")]
    #[sqlx(rename = "intake_sheet.exported")]
    IntakeSheetExported,
    /// A document was added to the project's library, or a new version of it (DNK-110).
    #[serde(rename = "authoring_document.uploaded")]
    #[sqlx(rename = "authoring_document.uploaded")]
    DocumentUploaded,
    /// Someone read a document of the library (they can be confidential, DNK-110).
    #[serde(rename = "authoring_document.read")]
    #[sqlx(rename = "authoring_document.read")]
    DocumentRead,
    /// An owner removed a document and its versions (DNK-110).
    #[serde(rename = "authoring_document.deleted")]
    #[sqlx(rename = "authoring_document.deleted")]
    DocumentDeleted,
    /// An editor asked the assistant to draft a proposal from documents (DNK-111).
    #[serde(rename = "authoring_proposal.requested")]
    #[sqlx(rename = "authoring_proposal.requested")]
    ProposalRequested,
    /// An editor took all or part of a proposal into a decision's draft (DNK-111).
    #[serde(rename = "authoring_proposal.accepted")]
    #[sqlx(rename = "authoring_proposal.accepted")]
    ProposalAccepted,
    /// An editor discarded a proposal (DNK-111).
    #[serde(rename = "authoring_proposal.discarded")]
    #[sqlx(rename = "authoring_proposal.discarded")]
    ProposalDiscarded,
    /// An editor had the documents read section by section; they went to the model (DNK-122).
    #[serde(rename = "authoring_reading.requested")]
    #[sqlx(rename = "authoring_reading.requested")]
    ReadingRequested,
    /// An editor confirmed the data a reading found, which become an input contract (DNK-122).
    #[serde(rename = "authoring_reading.confirmed")]
    #[sqlx(rename = "authoring_reading.confirmed")]
    ReadingConfirmed,
    /// An editor had a confirmed reading's rules grouped into decisions and each drafted; the
    /// documents went to the model (DNK-123).
    #[serde(rename = "authoring_reading.planned")]
    #[sqlx(rename = "authoring_reading.planned")]
    ReadingPlanned,
    /// A member asked the assistant about a decision; the documents went with the question (DNK-112).
    #[serde(rename = "authoring_conversation.asked")]
    #[sqlx(rename = "authoring_conversation.asked")]
    ConversationAsked,
    /// An owner removed a conversation and its messages for good (DNK-126). It is refused while a
    /// proposal the conversation asked for sits in the decision, so what a release rests on stays.
    #[serde(rename = "authoring_conversation.removed")]
    #[sqlx(rename = "authoring_conversation.removed")]
    ConversationRemoved,
    /// Records older than the retention period were deleted; no actor.
    #[serde(rename = "decision_log.purged")]
    #[sqlx(rename = "decision_log.purged")]
    DecisionLogPurged,
    /// Records sealed with a previous key were re-sealed with the current one
    /// (DNK-40); no actor: an operator runs the command.
    #[serde(rename = "decision_log.resealed")]
    #[sqlx(rename = "decision_log.resealed")]
    DecisionLogResealed,
    #[serde(rename = "decision_log.settings_updated")]
    #[sqlx(rename = "decision_log.settings_updated")]
    DecisionLogSettingsUpdated,
    #[serde(rename = "decision_log_token.issued")]
    #[sqlx(rename = "decision_log_token.issued")]
    DecisionLogTokenIssued,
    #[serde(rename = "decision_log_token.revoked")]
    #[sqlx(rename = "decision_log_token.revoked")]
    DecisionLogTokenRevoked,
    /// Sent, without the project's redacted fields, to be explained (DNK-19).
    #[serde(rename = "decision_record.explained")]
    #[sqlx(rename = "decision_record.explained")]
    DecisionRecordExplained,
    /// Records stored before DNK-75 were indexed by the identifiers they hold; no actor:
    /// an operator runs the command.
    #[serde(rename = "decision_log.people_indexed")]
    #[sqlx(rename = "decision_log.people_indexed")]
    DecisionLogPeopleIndexed,
    /// An owner looked up the records about a person (DNK-75); never the identifier.
    #[serde(rename = "person.records_searched")]
    #[sqlx(rename = "person.records_searched")]
    PersonRecordsSearched,
    #[serde(rename = "person.report_exported")]
    #[sqlx(rename = "person.report_exported")]
    PersonReportExported,
    /// The person's fields were removed from their records, at their request.
    #[serde(rename = "person.records_anonymised")]
    #[sqlx(rename = "person.records_anonymised")]
    PersonRecordsAnonymised,
    /// A documented reason to keep records whole, which blocks anonymising them.
    #[serde(rename = "retention_rule.created")]
    #[sqlx(rename = "retention_rule.created")]
    RetentionRuleCreated,
    #[serde(rename = "retention_rule.ended")]
    #[sqlx(rename = "retention_rule.ended")]
    RetentionRuleEnded,
    /// A person contests a decision; the review happens in the lender's systems.
    #[serde(rename = "decision_contest.opened")]
    #[sqlx(rename = "decision_contest.opened")]
    DecisionContestOpened,
    #[serde(rename = "decision_contest.reviewed")]
    #[sqlx(rename = "decision_contest.reviewed")]
    DecisionContestReviewed,
    /// A project's CI token (DNK-20).
    #[serde(rename = "ci_token.issued")]
    #[sqlx(rename = "ci_token.issued")]
    CiTokenIssued,
    #[serde(rename = "ci_token.revoked")]
    #[sqlx(rename = "ci_token.revoked")]
    CiTokenRevoked,
    /// The first-run assistant was finished (DNK-74); `details.organisation` names it.
    #[serde(rename = "installation.set_up")]
    #[sqlx(rename = "installation.set_up")]
    InstallationSetUp,
    /// `details.from` and `details.to`.
    #[serde(rename = "installation.organisation_renamed")]
    #[sqlx(rename = "installation.organisation_renamed")]
    InstallationOrganisationRenamed,
    /// Studio started with other modules turned on (`DONKA_MODULES`); `details.from` and
    /// `details.to` list them, `null` meaning every module the licence includes. No actor: an
    /// operator changed the setting.
    #[serde(rename = "installation.modules_changed")]
    #[sqlx(rename = "installation.modules_changed")]
    InstallationModulesChanged,
    /// An owner queued a bounded production decision analysis.
    #[serde(rename = "analysis.run_started")]
    #[sqlx(rename = "analysis.run_started")]
    AnalysisRunStarted,
    /// A population stability snapshot was taken (DNK-57).
    #[serde(rename = "stability.snapshot_taken")]
    #[sqlx(rename = "stability.snapshot_taken")]
    StabilitySnapshotTaken,
    /// A decision analysis ended; details include records read and terminal status.
    #[serde(rename = "analysis.run_completed")]
    #[sqlx(rename = "analysis.run_completed")]
    AnalysisRunCompleted,
    /// A release was exported as a policy document (DNK-79); details state the release, the
    /// environments it was live in and the language it was written in.
    #[serde(rename = "release.document_exported")]
    #[sqlx(rename = "release.document_exported")]
    ReleaseDocumentExported,
    /// A production release was approved to take effect at a set instant (DNK-78); details
    /// state the release, the instant and the zone it was written in.
    #[serde(rename = "release.scheduled")]
    #[sqlx(rename = "release.scheduled")]
    ReleaseScheduled,
    /// A schedule was cancelled before its instant; the release live now was published again.
    #[serde(rename = "release.schedule_cancelled")]
    #[sqlx(rename = "release.schedule_cancelled")]
    ReleaseScheduleCancelled,
    /// A scheduled release reached its instant. No actor: the clock, not a person, and the
    /// switch itself is the Runtime's, from the artifact it already holds.
    #[serde(rename = "release.schedule_applied")]
    #[sqlx(rename = "release.schedule_applied")]
    ReleaseScheduleApplied,
}

impl Action {
    /// The stored and exported name, e.g. `member.added`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::UserSignedIn => "user.signed_in",
            Self::UserAdminRoleChanged => "user.admin_role_changed",
            Self::UserSignInFailed => "user.sign_in_failed",
            Self::UserSignedOut => "user.signed_out",
            Self::UserPasswordSet => "user.password_set",
            Self::UserPasswordResetRequested => "user.password_reset_requested",
            Self::UserInvited => "user.invited",
            Self::UserSecondStepEnabled => "user.second_step_enabled",
            Self::UserSecondStepRemoved => "user.second_step_removed",
            Self::UserSecondStepReset => "user.second_step_reset",
            Self::UserRecoveryCodeUsed => "user.recovery_code_used",
            Self::UserRecoveryCodesRegenerated => "user.recovery_codes_regenerated",
            Self::ProjectCreated => "project.created",
            Self::ProjectUpdated => "project.updated",
            Self::ProjectArchived => "project.archived",
            Self::ProjectRestored => "project.restored",
            Self::ProjectExported => "project.exported",
            Self::ProjectDuplicated => "project.duplicated",
            Self::MemberAdded => "member.added",
            Self::MemberRoleChanged => "member.role_changed",
            Self::MemberRemoved => "member.removed",
            Self::DecisionCreated => "decision.created",
            Self::DecisionDeleted => "decision.deleted",
            Self::DecisionVersionSaved => "decision.version_saved",
            Self::DecisionVersionRestored => "decision.version_restored",
            Self::DecisionFindingAcknowledged => "decision.finding_acknowledged",
            Self::ScenarioCreated => "scenario.created",
            Self::ScenarioUpdated => "scenario.updated",
            Self::ScenarioDeleted => "scenario.deleted",
            Self::ReleaseCreated => "release.created",
            Self::ReleaseDeployed => "release.deployed",
            Self::TokenIssued => "token.issued",
            Self::TokenRevoked => "token.revoked",
            Self::ReleaseRolledBack => "release.rolled_back",
            Self::ApprovalRequested => "approval.requested",
            Self::ApprovalApproved => "approval.approved",
            Self::ApprovalRejected => "approval.rejected",
            Self::ApprovalWithdrawn => "approval.withdrawn",
            Self::DecisionRecordViewed => "decision_record.viewed",
            Self::DecisionRecordsAggregated => "decision_records.aggregated",
            Self::DecisionRecordReplayed => "decision_record.replayed",
            Self::IntakeRequestViewed => "intake_request.viewed",
            Self::IntakeCallbacksErased => "intake_callbacks.erased",
            Self::IntakeRequestAssigned => "intake_request.assigned",
            Self::IntakeRequestStatusChanged => "intake_request.status_changed",
            Self::IntakeCallLogged => "intake_call.logged",
            Self::IntakeRuleCreated => "intake_rule.created",
            Self::IntakeRuleRemoved => "intake_rule.removed",
            Self::VerificationSettingsChanged => "verification_settings.changed",
            Self::IntakeCustomerLookedUp => "intake_customer.looked_up",
            Self::IntakeDocumentsRecorded => "intake_documents.recorded",
            Self::IntakeRequestVerified => "intake_request.verified",
            Self::IntakeScreeningHit => "intake_request.screening_hit",
            Self::IntakeRequestOverridden => "intake_request.overridden",
            Self::IntakeOverrideConfirmed => "intake_override.confirmed",
            Self::IntakeSheetExported => "intake_sheet.exported",
            Self::DocumentUploaded => "authoring_document.uploaded",
            Self::DocumentRead => "authoring_document.read",
            Self::DocumentDeleted => "authoring_document.deleted",
            Self::ProposalRequested => "authoring_proposal.requested",
            Self::ProposalAccepted => "authoring_proposal.accepted",
            Self::ProposalDiscarded => "authoring_proposal.discarded",
            Self::ReadingRequested => "authoring_reading.requested",
            Self::ReadingConfirmed => "authoring_reading.confirmed",
            Self::ReadingPlanned => "authoring_reading.planned",
            Self::ConversationAsked => "authoring_conversation.asked",
            Self::ConversationRemoved => "authoring_conversation.removed",
            Self::DecisionLogPurged => "decision_log.purged",
            Self::DecisionLogResealed => "decision_log.resealed",
            Self::DecisionLogSettingsUpdated => "decision_log.settings_updated",
            Self::DecisionLogTokenIssued => "decision_log_token.issued",
            Self::DecisionLogTokenRevoked => "decision_log_token.revoked",
            Self::DecisionRecordExplained => "decision_record.explained",
            Self::DecisionLogPeopleIndexed => "decision_log.people_indexed",
            Self::PersonRecordsSearched => "person.records_searched",
            Self::PersonReportExported => "person.report_exported",
            Self::PersonRecordsAnonymised => "person.records_anonymised",
            Self::RetentionRuleCreated => "retention_rule.created",
            Self::RetentionRuleEnded => "retention_rule.ended",
            Self::DecisionContestOpened => "decision_contest.opened",
            Self::DecisionContestReviewed => "decision_contest.reviewed",
            Self::CiTokenIssued => "ci_token.issued",
            Self::CiTokenRevoked => "ci_token.revoked",
            Self::InstallationSetUp => "installation.set_up",
            Self::InstallationOrganisationRenamed => "installation.organisation_renamed",
            Self::InstallationModulesChanged => "installation.modules_changed",
            Self::AnalysisRunStarted => "analysis.run_started",
            Self::StabilitySnapshotTaken => "stability.snapshot_taken",
            Self::AnalysisRunCompleted => "analysis.run_completed",
            Self::ReleaseDocumentExported => "release.document_exported",
            Self::ReleaseScheduled => "release.scheduled",
            Self::ReleaseScheduleCancelled => "release.schedule_cancelled",
            Self::ReleaseScheduleApplied => "release.schedule_applied",
        }
    }
}

/// A change to record. Build it with [`Event::new`] and the `with_*` methods.
#[derive(Debug, Clone)]
pub struct Event {
    at: DateTime<Utc>,
    actor: Option<Uuid>,
    action: Action,
    project: Option<Uuid>,
    target_user: Option<Uuid>,
    details: Value,
}

impl Event {
    pub fn new(at: DateTime<Utc>, actor: Option<Uuid>, action: Action) -> Self {
        Self {
            at,
            actor,
            action,
            project: None,
            target_user: None,
            details: Value::Object(Default::default()),
        }
    }

    pub fn in_project(mut self, project: Uuid) -> Self {
        self.project = Some(project);
        self
    }

    pub fn about_user(mut self, user: Uuid) -> Self {
        self.target_user = Some(user);
        self
    }

    /// What changed. Never put a secret (password, token) here.
    pub fn with_details(mut self, details: Value) -> Self {
        self.details = details;
        self
    }
}

/// Writes the event on the caller's connection, normally inside the
/// transaction of the change it describes.
pub async fn record(conn: &mut PgConnection, event: Event) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO audit_events (occurred_at, actor_id, action, project_id, target_user_id, details) \
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(event.at)
    .bind(event.actor)
    .bind(event.action)
    .bind(event.project)
    .bind(event.target_user)
    .bind(event.details)
    .execute(conn)
    .await?;
    Ok(())
}

/// A recorded event.
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
pub struct Entry {
    pub id: i64,
    pub occurred_at: DateTime<Utc>,
    pub actor_id: Option<Uuid>,
    pub action: Action,
    pub target_user_id: Option<Uuid>,
    pub details: Value,
}

/// Which events of a project to read; every field narrows the result.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Filter {
    pub actor: Option<Uuid>,
    pub action: Option<Action>,
    /// Inclusive.
    pub from: Option<DateTime<Utc>>,
    /// Exclusive.
    pub until: Option<DateTime<Utc>>,
}

#[derive(Clone)]
pub struct AuditLog {
    pool: PgPool,
}

impl AuditLog {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// A project's events, newest first. The caller has checked the reader may
    /// see this project's log.
    pub async fn list(
        &self,
        project: Uuid,
        filter: &Filter,
        page: PageRequest,
    ) -> Result<Page<Entry>, sqlx::Error> {
        let items = sqlx::query_as(
            "SELECT id, occurred_at, actor_id, action, target_user_id, details FROM audit_events \
             WHERE project_id = $1 AND ($2::uuid IS NULL OR actor_id = $2) \
               AND ($3::text IS NULL OR action = $3) \
               AND ($4::timestamptz IS NULL OR occurred_at >= $4) \
               AND ($5::timestamptz IS NULL OR occurred_at < $5) \
             ORDER BY occurred_at DESC, id DESC LIMIT $6 OFFSET $7",
        )
        .bind(project)
        .bind(filter.actor)
        .bind(filter.action)
        .bind(filter.from)
        .bind(filter.until)
        .bind(page.limit)
        .bind(page.offset)
        .fetch_all(&self.pool)
        .await?;
        let (total,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM audit_events \
             WHERE project_id = $1 AND ($2::uuid IS NULL OR actor_id = $2) \
               AND ($3::text IS NULL OR action = $3) \
               AND ($4::timestamptz IS NULL OR occurred_at >= $4) \
               AND ($5::timestamptz IS NULL OR occurred_at < $5)",
        )
        .bind(project)
        .bind(filter.actor)
        .bind(filter.action)
        .bind(filter.from)
        .bind(filter.until)
        .fetch_one(&self.pool)
        .await?;
        Ok(Page { items, total })
    }

    /// Everything [`list`](Self::list) would return across pages, up to
    /// [`MAX_EXPORT_ROWS`], for a CSV export.
    pub async fn export(&self, project: Uuid, filter: &Filter) -> Result<Vec<Entry>, sqlx::Error> {
        let page = PageRequest {
            limit: MAX_EXPORT_ROWS,
            offset: 0,
        };
        Ok(self.list(project, filter, page).await?.items)
    }
}

#[cfg(test)]
mod tests;
