//! The one error shape of the API: `{ message, code, requestId, fields?, details? }`.
//!
//! Handlers return `ApiError`; this module is the only place that maps an error
//! to a status code, and it never exposes internal detail on a 500.

use crate::request_id;
use axum::extract::rejection::JsonRejection;
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use donka_decision::{DecisionError, MAX_SCENARIO_NAME_CHARS};
use donka_decision_log::DecisionLogError;
use donka_engine::RuntimeError;
use donka_explain::ExplainError;
use donka_identity::IdentityError;
use donka_installation::InstallationError;
use donka_pack::PackError;
use donka_project::ProjectError;
use donka_release::{ReleaseError, MAX_JUSTIFICATION_CHARS, MAX_NOTES_CHARS, MAX_TOKEN_NAME_CHARS};
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;
use utoipa::ToSchema;

/// Rejections from the JSON extractor can quote parts of the body; keep them short.
const MAX_REJECTION_LEN: usize = 300;

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ErrorBody {
    /// Safe to show to a person.
    pub message: String,
    /// Stable, machine-readable code, e.g. `DECISION_NOT_FOUND`.
    pub code: &'static str,
    /// Same value as the `x-request-id` response header; quote it when reporting a problem.
    pub request_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fields: Option<BTreeMap<String, String>>,
    /// Engine error document (failing node and reason) for evaluation failures.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<Value>,
}

#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    #[error("invalid request: {0}")]
    InvalidRequest(String),
    #[error("decision '{0}' not found")]
    DecisionNotFound(String),
    #[error("decision '{key}' is invalid: {message}")]
    InvalidDecision { key: String, message: String },
    #[error("evaluation failed")]
    EvaluationFailed(Value),
    #[error("decision missing")]
    DecisionMissing,
    #[error("decision key already used")]
    DecisionKeyTaken,
    /// Someone saved the draft since it was loaded; `details` says who and when.
    #[error("draft conflict")]
    DecisionConflict(Value),
    #[error("version not found")]
    VersionNotFound,
    #[error("nothing changed since version {0}")]
    VersionUnchanged(i32),
    #[error("scenario not found")]
    ScenarioNotFound,
    #[error("finding not found")]
    FindingMissing,
    #[error("scenario name already used")]
    ScenarioNameTaken,
    #[error("release not found")]
    ReleaseNotFound,
    #[error("deployment not found")]
    DeploymentNotFound,
    #[error("token not found")]
    TokenNotFound,
    #[error("environment not found")]
    EnvironmentNotFound,
    /// Decisions that need a version before a release (their keys in details).
    #[error("decisions without a version")]
    UnversionedDecisions(Vec<String>),
    #[error("nothing to release")]
    NothingToRelease,
    #[error("production needs approval")]
    ApprovalRequired,
    #[error("release version taken")]
    ReleaseConflict(String),
    #[error("deployment not retryable")]
    NotRetryable,
    #[error("approval not found")]
    ApprovalNotFound,
    #[error("analysis job not found")]
    AnalysisNotFound,
    #[error("analysis is disabled")]
    AnalysisDisabled,
    #[error("analysis needs an outcome field")]
    AnalysisOutcomeUnconfigured,
    #[error("release not live on staging")]
    NotOnStaging,
    /// Nothing is waiting for an effective date in this environment (DNK-78).
    #[error("no scheduled release")]
    NoSchedule,
    #[error("no owner can approve")]
    NoApprover,
    #[error("protected fields need a production justification")]
    ProtectedFieldsNeedJustification(Vec<String>),
    #[error("an approval is pending")]
    ApprovalPending,
    #[error("self approval")]
    SelfApproval,
    #[error("approval already decided")]
    AlreadyDecided,
    #[error("not the requester")]
    NotRequester,
    #[error("release never approved for production")]
    NeverApproved,
    #[error("release already live")]
    AlreadyLive,
    #[error("decision record not found")]
    RecordNotFound,
    #[error("release not published to this environment")]
    ReleaseNotPublished,
    #[error("reference already taken")]
    ReferenceTaken,
    #[error("intake request not found")]
    RequestNotFound,
    /// A request cannot be verified as asked (DNK-82): the code and message say why.
    #[error("{message}")]
    Verification {
        status: StatusCode,
        code: &'static str,
        message: String,
    },
    #[error("call-back number already given")]
    CallbackTaken,
    #[error("assignment rule taken")]
    RuleTaken,
    #[error("assignment rule not found")]
    AssignmentRuleNotFound,
    /// A documented retention rule keeps the records whole (the rule in details).
    #[error("a retention rule runs")]
    RetentionRuleRuns(Value),
    #[error("retention rule not found")]
    RetentionRuleNotFound,
    #[error("contest not found")]
    ContestNotFound,
    #[error("a contest is open")]
    ContestOpen,
    #[error("contest already reviewed")]
    ContestReviewed,
    #[error("invalid decision-log token")]
    InvalidLogToken,
    #[error("invalid CI token")]
    InvalidCiToken,
    #[error("too many records in one batch")]
    BatchTooLarge,
    #[error("the explanation service declined")]
    ExplainDeclined,
    #[error("explanation service: {0}")]
    ExplainUnavailable(String),
    /// The licence is not valid (expired, not yet valid or refused): its status.
    #[error("the licence is {0}")]
    LicenceInactive(&'static str),
    #[error("production needs a licence")]
    ProductionNeedsLicence,
    #[error("module {0} not licensed")]
    ModuleNotLicensed(donka_licence::Module),
    /// The licence includes the module, but the installation turned it off (DNK-74).
    #[error("module turned off")]
    ModuleOff(donka_licence::Module),
    #[error("database unavailable")]
    DatabaseUnavailable,
    #[error("no such endpoint")]
    RouteNotFound,
    #[error("not signed in")]
    Unauthenticated,
    #[error("invalid credentials")]
    InvalidCredentials,
    #[error("missing CSRF header")]
    CsrfRequired,
    #[error("invalid password-setup link")]
    InvalidSetupLink,
    #[error("forbidden")]
    Forbidden,
    #[error("email already used")]
    EmailTaken,
    #[error("sign-in expired")]
    SignInExpired,
    #[error("invalid code")]
    InvalidCode,
    #[error("second step already on")]
    SecondStepAlreadyOn,
    #[error("second step off")]
    SecondStepOff,
    #[error("second step required")]
    SecondStepRequired,
    /// The first-run assistant finishes only once the administrator has a second step.
    #[error("second step required to finish the first run")]
    SetUpNeedsSecondStep,
    #[error("installation already set up")]
    AlreadySetUp,
    #[error("installation not set up")]
    NotSetUp,
    #[error("project not found")]
    ProjectNotFound,
    #[error("project key already used")]
    ProjectKeyTaken,
    #[error("project archived")]
    ProjectArchived,
    #[error("already a member")]
    AlreadyMember,
    #[error("member not found")]
    MemberNotFound,
    #[error("last owner")]
    LastOwner,
    #[error("no user with this email")]
    NoSuchUser,
    #[error("invalid field {field}: {message}")]
    InvalidField {
        field: &'static str,
        message: String,
    },
    /// The input contract is not a usable JSON Schema; why, in words.
    #[error("invalid input contract: {0}")]
    InvalidContract(String),
    /// The pack cannot be used; why, in words.
    #[error("invalid pack: {0}")]
    InvalidPack(String),
    #[error("pack file too large")]
    PackTooLarge,
    #[error("pack not found")]
    PackNotFound,
    #[error("document not found")]
    DocumentNotFound,
    #[error("document version not found")]
    DocumentVersionNotFound,
    #[error("proposal not found")]
    ProposalNotFound,
    /// The language model did not answer the assistant's question (DNK-112).
    #[error("assistant unavailable: {0}")]
    AssistantUnavailable(String),
    /// Only a ready proposal is accepted or discarded (DNK-111).
    #[error("proposal is {0}")]
    ProposalNotReady(&'static str),
    #[error("reading not found")]
    ReadingNotFound,
    /// A reading is confirmed once read, and drafts once confirmed (DNK-122).
    #[error("reading is {0}")]
    ReadingNotReady(&'static str),
    /// The library refuses files over this many bytes (DNK-110).
    #[error("document too large")]
    DocumentTooLarge(usize),
    /// The document cannot be read: `unknown_format`, `no_text`, `unreadable` or `too_long`.
    #[error("unreadable document: {0}")]
    UnreadableDocument(&'static str),
    /// Too many requests from one client address; retry after the duration.
    #[error("rate limited")]
    RateLimited(std::time::Duration),
    #[error("internal error: {0}")]
    Internal(String),
}

impl From<DecisionError> for ApiError {
    fn from(err: DecisionError) -> Self {
        match err {
            DecisionError::NotFound => Self::DecisionMissing,
            DecisionError::InvalidKey => Self::InvalidField {
                field: "key",
                message: err.to_string(),
            },
            DecisionError::KeyTaken => Self::DecisionKeyTaken,
            DecisionError::InvalidContent { key, message } => {
                Self::InvalidDecision { key, message }
            }
            // The save route adds the email of who saved (routes::decisions::save).
            DecisionError::Conflict { current } => Self::DecisionConflict(serde_json::json!({
                "revision": current.revision,
                "updatedAt": current.updated_at,
                "updatedBy": { "id": current.updated_by },
            })),
            DecisionError::VersionNotFound => Self::VersionNotFound,
            DecisionError::InvalidMessage => Self::InvalidField {
                field: "message",
                message: err.to_string(),
            },
            DecisionError::Unchanged(version) => Self::VersionUnchanged(version),
            DecisionError::ScenarioNotFound => Self::ScenarioNotFound,
            DecisionError::FindingNotFound => Self::FindingMissing,
            DecisionError::InvalidReason => Self::InvalidField {
                field: "reason",
                message: err.to_string(),
            },
            DecisionError::ScenarioNameTaken => Self::ScenarioNameTaken,
            DecisionError::InvalidContract(reason) => Self::InvalidContract(reason),
            DecisionError::CardField(_) => Self::InvalidContract(err.to_string()),
            DecisionError::InvalidScenario(field) => Self::InvalidField {
                field,
                message: match field {
                    "name" => format!("1 to {MAX_SCENARIO_NAME_CHARS} characters"),
                    _ => "must be a JSON object".to_owned(),
                },
            },
            DecisionError::Project(err) => err.into(),
            DecisionError::Database(err) => Self::Internal(err.to_string()),
        }
    }
}

impl From<ReleaseError> for ApiError {
    fn from(err: ReleaseError) -> Self {
        match err {
            ReleaseError::NotFound => Self::ReleaseNotFound,
            ReleaseError::DeploymentNotFound => Self::DeploymentNotFound,
            ReleaseError::TokenNotFound => Self::TokenNotFound,
            ReleaseError::InvalidCiToken => Self::InvalidCiToken,
            ReleaseError::Artifact(err) => Self::Internal(err),
            ReleaseError::Unversioned(keys) => Self::UnversionedDecisions(keys),
            ReleaseError::NothingToRelease => Self::NothingToRelease,
            ReleaseError::InvalidNotes => Self::InvalidField {
                field: "notes",
                message: format!("1 to {MAX_NOTES_CHARS} characters"),
            },
            ReleaseError::InvalidTokenName => Self::InvalidField {
                field: "name",
                message: format!("1 to {MAX_TOKEN_NAME_CHARS} characters"),
            },
            ReleaseError::ApprovalRequired => Self::ApprovalRequired,
            ReleaseError::VersionTaken(version) => Self::ReleaseConflict(version.to_string()),
            ReleaseError::NotRetryable => Self::NotRetryable,
            ReleaseError::ApprovalNotFound => Self::ApprovalNotFound,
            ReleaseError::NotOnStaging => Self::NotOnStaging,
            ReleaseError::EffectiveDatePast => {
                Self::InvalidRequest("the effective date must be in the future".into())
            }
            ReleaseError::InvalidTimeZone => Self::InvalidField {
                field: "timeZone",
                message: "the time zone is not a zone name".to_owned(),
            },
            ReleaseError::NoSchedule => Self::NoSchedule,
            ReleaseError::NoApprover => Self::NoApprover,
            ReleaseError::ProtectedFieldJustificationRequired(fields) => {
                Self::ProtectedFieldsNeedJustification(fields)
            }
            ReleaseError::InvalidJustification => Self::InvalidField {
                field: "justification",
                message: format!("Use 1 to {MAX_JUSTIFICATION_CHARS} characters."),
            },
            ReleaseError::ApprovalPending => Self::ApprovalPending,
            ReleaseError::SelfApproval => Self::SelfApproval,
            ReleaseError::AlreadyDecided => Self::AlreadyDecided,
            ReleaseError::NotRequester => Self::NotRequester,
            ReleaseError::NeverApproved => Self::NeverApproved,
            ReleaseError::AlreadyLive => Self::AlreadyLive,
            ReleaseError::InvalidReason => Self::InvalidField {
                field: "reason",
                message: format!("Use 1 to {} characters.", donka_release::MAX_REASON_CHARS),
            },
            ReleaseError::Random => Self::Internal("random token could not be generated".into()),
            ReleaseError::Project(err) => err.into(),
            ReleaseError::Decision(err) => err.into(),
            ReleaseError::Database(err) => Self::Internal(err.to_string()),
        }
    }
}

impl From<donka_analysis::AnalysisError> for ApiError {
    fn from(error: donka_analysis::AnalysisError) -> Self {
        match error {
            donka_analysis::AnalysisError::Disabled => Self::AnalysisDisabled,
            donka_analysis::AnalysisError::OutcomeNotConfigured => {
                Self::AnalysisOutcomeUnconfigured
            }
            donka_analysis::AnalysisError::NotFound => Self::AnalysisNotFound,
            donka_analysis::AnalysisError::InvalidPeriod => {
                Self::InvalidRequest("until must be later than from".into())
            }
            donka_analysis::AnalysisError::DecisionNotInRelease(key) => Self::DecisionNotFound(key),
            donka_analysis::AnalysisError::InvalidDraft { key, message } => {
                Self::InvalidDecision { key, message }
            }
            donka_analysis::AnalysisError::Project(error) => error.into(),
            donka_analysis::AnalysisError::Release(error) => error.into(),
            donka_analysis::AnalysisError::DecisionLog(error) => error.into(),
            donka_analysis::AnalysisError::Database(_) => Self::DatabaseUnavailable,
            donka_analysis::AnalysisError::ResultSerialization(_) => Self::DatabaseUnavailable,
        }
    }
}

impl From<ExplainError> for ApiError {
    fn from(err: ExplainError) -> Self {
        match err {
            ExplainError::Declined => Self::ExplainDeclined,
            other => Self::ExplainUnavailable(other.to_string()),
        }
    }
}

impl From<DecisionLogError> for ApiError {
    fn from(err: DecisionLogError) -> Self {
        match err {
            DecisionLogError::NotAdministrator => Self::Forbidden,
            DecisionLogError::InvalidTokenName => Self::InvalidField {
                field: "name",
                message: err.to_string(),
            },
            DecisionLogError::TokenNotFound => Self::TokenNotFound,
            DecisionLogError::InvalidToken => Self::InvalidLogToken,
            DecisionLogError::BatchTooLarge => Self::BatchTooLarge,
            DecisionLogError::InvalidOutcomeField => Self::InvalidField {
                field: "outcomeField",
                message: err.to_string(),
            },
            DecisionLogError::InvalidRedactedFields => Self::InvalidField {
                field: "redactedFields",
                message: err.to_string(),
            },
            DecisionLogError::RecordNotFound => Self::RecordNotFound,
            DecisionLogError::InvalidRequest => Self::InvalidField {
                field: "request",
                message: err.to_string(),
            },
            DecisionLogError::UnknownRelease => Self::ReleaseNotPublished,
            DecisionLogError::ReferenceTaken => Self::ReferenceTaken,
            DecisionLogError::RequestNotFound => Self::RequestNotFound,
            DecisionLogError::InvalidCallback => Self::InvalidField {
                field: "callback",
                message: err.to_string(),
            },
            DecisionLogError::CallbackTaken => Self::CallbackTaken,
            DecisionLogError::InvalidQueueText => Self::InvalidField {
                field: "request",
                message: err.to_string(),
            },
            DecisionLogError::AppointmentInThePast => Self::InvalidField {
                field: "nextAppointment",
                message: err.to_string(),
            },
            DecisionLogError::RuleTaken => Self::RuleTaken,
            DecisionLogError::RuleNotFound => Self::AssignmentRuleNotFound,
            DecisionLogError::InvalidIdentifier => Self::InvalidField {
                field: "identifier",
                message: err.to_string(),
            },
            DecisionLogError::RetentionRuleRuns(rule) => {
                Self::RetentionRuleRuns(serde_json::json!({ "rule": {
                    "id": rule.id,
                    "description": rule.description,
                    "legalReference": rule.legal_reference,
                    "until": rule.until,
                }}))
            }
            DecisionLogError::InvalidRetentionRule => Self::InvalidField {
                field: "description",
                message: err.to_string(),
            },
            DecisionLogError::RetentionRuleNotFound => Self::RetentionRuleNotFound,
            DecisionLogError::InvalidContest => Self::InvalidField {
                field: "reason",
                message: err.to_string(),
            },
            DecisionLogError::ContestNotFound => Self::ContestNotFound,
            DecisionLogError::ContestOpen => Self::ContestOpen,
            DecisionLogError::ContestReviewed => Self::ContestReviewed,
            DecisionLogError::InvalidVerificationSettings
            | DecisionLogError::InvalidVerification => Self::InvalidRequest(err.to_string()),
            DecisionLogError::RuntimeNotConfigured => {
                verification(StatusCode::CONFLICT, "RUNTIME_NOT_CONFIGURED", &err)
            }
            DecisionLogError::VerificationTokenMissing => {
                verification(StatusCode::CONFLICT, "VERIFICATION_TOKEN_MISSING", &err)
            }
            DecisionLogError::VerificationTokenRefused => {
                verification(StatusCode::CONFLICT, "VERIFICATION_TOKEN_REFUSED", &err)
            }
            DecisionLogError::DecisionNotServed(_) => {
                verification(StatusCode::CONFLICT, "DECISION_NOT_SERVED", &err)
            }
            DecisionLogError::RuntimeUnavailable(_) => {
                verification(StatusCode::BAD_GATEWAY, "RUNTIME_UNAVAILABLE", &err)
            }
            DecisionLogError::EvaluationRefused(_) => {
                verification(StatusCode::UNPROCESSABLE_ENTITY, "EVALUATION_REFUSED", &err)
            }
            DecisionLogError::LookupNotConfigured => {
                verification(StatusCode::CONFLICT, "LOOKUP_NOT_CONFIGURED", &err)
            }
            DecisionLogError::NotOverridable => {
                verification(StatusCode::CONFLICT, "NOT_OVERRIDABLE", &err)
            }
            DecisionLogError::NothingToConfirm => {
                verification(StatusCode::CONFLICT, "NOTHING_TO_CONFIRM", &err)
            }
            DecisionLogError::SecondPersonNeeded => {
                verification(StatusCode::CONFLICT, "SECOND_PERSON_NEEDED", &err)
            }
            DecisionLogError::Sheet(message) => Self::Internal(message),
            DecisionLogError::Unreadable(err) => Self::Internal(err.to_string()),
            DecisionLogError::Random => {
                Self::Internal("random token could not be generated".into())
            }
            DecisionLogError::Project(err) => err.into(),
            DecisionLogError::Release(err) => err.into(),
            DecisionLogError::Database(err) => Self::Internal(err.to_string()),
        }
    }
}

impl From<RuntimeError> for ApiError {
    fn from(err: RuntimeError) -> Self {
        match err {
            RuntimeError::NotFound(key) => Self::DecisionNotFound(key),
            RuntimeError::InvalidContent { key, message } => Self::InvalidDecision { key, message },
            RuntimeError::Evaluation { details } => Self::EvaluationFailed(details),
            RuntimeError::Internal(message) => Self::Internal(message),
        }
    }
}

impl From<InstallationError> for ApiError {
    fn from(err: InstallationError) -> Self {
        match err {
            InstallationError::InvalidOrganisation => Self::InvalidRequest(err.to_string()),
            InstallationError::AlreadySetUp => Self::AlreadySetUp,
            InstallationError::NotSetUp => Self::NotSetUp,
            InstallationError::Database(err) => Self::Internal(err.to_string()),
        }
    }
}

impl From<IdentityError> for ApiError {
    fn from(err: IdentityError) -> Self {
        match err {
            IdentityError::InvalidCredentials => Self::InvalidCredentials,
            IdentityError::OidcIdentityNotInvited => Self::InvalidCredentials,
            IdentityError::Unauthenticated => Self::Unauthenticated,
            IdentityError::InvalidSetupLink => Self::InvalidSetupLink,
            IdentityError::Forbidden => Self::Forbidden,
            IdentityError::EmailTaken => Self::EmailTaken,
            IdentityError::SignInExpired => Self::SignInExpired,
            IdentityError::InvalidCode => Self::InvalidCode,
            IdentityError::SecondStepAlreadyOn => Self::SecondStepAlreadyOn,
            IdentityError::SecondStepOff => Self::SecondStepOff,
            IdentityError::SecondStepRequired => Self::SecondStepRequired,
            IdentityError::WeakPassword => Self::InvalidField {
                field: "password",
                message: IdentityError::WeakPassword.to_string(),
            },
            IdentityError::InvalidEmail => Self::InvalidField {
                field: "email",
                message: IdentityError::InvalidEmail.to_string(),
            },
            IdentityError::Database(err) => Self::Internal(err.to_string()),
            IdentityError::Internal(message) => Self::Internal(message),
        }
    }
}

impl From<ProjectError> for ApiError {
    fn from(err: ProjectError) -> Self {
        let field = |field: &'static str, err: &ProjectError| Self::InvalidField {
            field,
            message: err.to_string(),
        };
        match err {
            ProjectError::NotFound => Self::ProjectNotFound,
            ProjectError::Forbidden => Self::Forbidden,
            ProjectError::KeyTaken => Self::ProjectKeyTaken,
            ProjectError::InvalidKey => field("key", &err),
            ProjectError::InvalidName => field("name", &err),
            ProjectError::InvalidDescription => field("description", &err),
            ProjectError::Archived => Self::ProjectArchived,
            ProjectError::AlreadyMember => Self::AlreadyMember,
            ProjectError::MemberNotFound => Self::MemberNotFound,
            ProjectError::LastOwner => Self::LastOwner,
            ProjectError::Database(err) => Self::Internal(err.to_string()),
        }
    }
}

impl From<PackError> for ApiError {
    fn from(err: PackError) -> Self {
        match err {
            PackError::Invalid(reason) => Self::InvalidPack(reason),
            PackError::TooLarge => Self::PackTooLarge,
            PackError::NotFound => Self::PackNotFound,
            PackError::NotAdministrator => Self::Forbidden,
            PackError::Project(err) => err.into(),
            PackError::Decision(err) => err.into(),
            PackError::DecisionLog(err) => err.into(),
            PackError::Release(err) => err.into(),
            PackError::Database(err) => Self::Internal(err.to_string()),
        }
    }
}

impl From<donka_authoring::LibraryError> for ApiError {
    fn from(err: donka_authoring::LibraryError) -> Self {
        use donka_authoring::split::SplitError;
        use donka_authoring::LibraryError;
        match err {
            LibraryError::Project(err) => err.into(),
            LibraryError::InvalidName => Self::InvalidField {
                field: "name",
                message: format!(
                    "A document name is 1 to {} characters.",
                    donka_authoring::documents::MAX_NAME_CHARS
                ),
            },
            LibraryError::UnknownFormat => Self::UnreadableDocument("unknown_format"),
            LibraryError::TooLarge(bytes) => Self::DocumentTooLarge(bytes),
            LibraryError::Split(SplitError::NoText) => Self::UnreadableDocument("no_text"),
            LibraryError::Split(SplitError::TooLong) => Self::UnreadableDocument("too_long"),
            LibraryError::Split(SplitError::Unreadable(why)) => {
                tracing::info!(%why, "document refused");
                Self::UnreadableDocument("unreadable")
            }
            LibraryError::NotFound => Self::DocumentNotFound,
            LibraryError::VersionNotFound => Self::DocumentVersionNotFound,
            LibraryError::Cipher(err) => Self::Internal(err.to_string()),
            LibraryError::Database(err) => Self::Internal(err.to_string()),
        }
    }
}

impl From<donka_authoring::ReadingsError> for ApiError {
    fn from(err: donka_authoring::ReadingsError) -> Self {
        use donka_authoring::proposals::MAX_DOCUMENTS;
        use donka_authoring::ReadingsError;
        match err {
            ReadingsError::Project(err) => err.into(),
            ReadingsError::InvalidDocuments => Self::InvalidField {
                field: "documents",
                message: format!("Choose 1 to {MAX_DOCUMENTS} documents."),
            },
            ReadingsError::InvalidFields(err) => Self::InvalidField {
                field: "fields",
                message: err.to_string(),
            },
            ReadingsError::NotFound => Self::ReadingNotFound,
            ReadingsError::NotReady(status) => Self::ReadingNotReady(status.as_str()),
            ReadingsError::Planning => Self::ReadingNotReady("drafting"),
            ReadingsError::InvalidRequest => Self::InvalidField {
                field: "request",
                message: format!(
                    "Say what to draft in 1 to {} characters.",
                    donka_authoring::proposals::MAX_REQUEST_CHARS
                ),
            },
            ReadingsError::Cipher(err) => Self::Internal(err.to_string()),
            ReadingsError::Database(err) => Self::Internal(err.to_string()),
        }
    }
}

impl From<donka_authoring::ProposalsError> for ApiError {
    fn from(err: donka_authoring::ProposalsError) -> Self {
        use donka_authoring::proposals::{MAX_DOCUMENTS, MAX_REQUEST_CHARS};
        use donka_authoring::ProposalsError;
        match err {
            ProposalsError::Project(err) => err.into(),
            ProposalsError::InvalidRequest => Self::InvalidField {
                field: "request",
                message: format!("A request is 1 to {MAX_REQUEST_CHARS} characters."),
            },
            ProposalsError::InvalidDocuments => Self::InvalidField {
                field: "documents",
                message: format!("Choose 1 to {MAX_DOCUMENTS} documents."),
            },
            ProposalsError::NotFound => Self::ProposalNotFound,
            ProposalsError::NotReady(status) => Self::ProposalNotReady(status.as_str()),
            ProposalsError::Cipher(err) => Self::Internal(err.to_string()),
            ProposalsError::Database(err) => Self::Internal(err.to_string()),
        }
    }
}

impl From<donka_authoring::ConversationError> for ApiError {
    fn from(err: donka_authoring::ConversationError) -> Self {
        use donka_authoring::ConversationError;
        match err {
            ConversationError::Project(err) => err.into(),
            ConversationError::InvalidQuestion => Self::InvalidField {
                field: "question",
                message: format!(
                    "A question is 1 to {} characters.",
                    donka_authoring::conversation::MAX_QUESTION_CHARS
                ),
            },
            ConversationError::Model(err) => Self::AssistantUnavailable(err.to_string()),
            ConversationError::Unreadable(why) => Self::AssistantUnavailable(why),
            ConversationError::Cipher(err) => Self::Internal(err.to_string()),
            ConversationError::Database(err) => Self::Internal(err.to_string()),
        }
    }
}

impl From<JsonRejection> for ApiError {
    fn from(rejection: JsonRejection) -> Self {
        let mut text = rejection.body_text();
        text.truncate(MAX_REJECTION_LEN);
        Self::InvalidRequest(text)
    }
}

fn verification(status: StatusCode, code: &'static str, err: &DecisionLogError) -> ApiError {
    ApiError::Verification {
        status,
        code,
        message: err.to_string(),
    }
}

/// A message as the API writes it: a capital first letter and a full stop.
fn sentence(message: &str) -> String {
    let mut chars = message.chars();
    let mut text: String = chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default();
    if !text.ends_with('.') {
        text.push('.');
    }
    text
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let request_id = request_id::current().unwrap_or_default();
        let retry_after = match &self {
            Self::RateLimited(wait) => Some(retry_after_seconds(*wait)),
            _ => None,
        };
        let (status, code, message, fields, details) = match self {
            Self::InvalidRequest(reason) => (
                StatusCode::BAD_REQUEST,
                "INVALID_REQUEST",
                format!("The request body is not valid: {reason}"),
                None,
                None,
            ),
            Self::DecisionNotFound(key) => (
                StatusCode::NOT_FOUND,
                "DECISION_NOT_FOUND",
                format!("No decision named '{key}' in this project."),
                Some(BTreeMap::from([("key".to_owned(), key)])),
                None,
            ),
            Self::InvalidDecision { key, message } => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "INVALID_DECISION",
                format!("Decision '{key}' is not a valid decision model: {message}"),
                Some(BTreeMap::from([("key".to_owned(), key)])),
                None,
            ),
            Self::EvaluationFailed(details) => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "EVALUATION_FAILED",
                "The decision could not be evaluated with this input.".to_owned(),
                None,
                Some(details),
            ),
            Self::DecisionMissing => (
                StatusCode::NOT_FOUND,
                "DECISION_NOT_FOUND",
                "This decision does not exist in this project.".to_owned(),
                None,
                None,
            ),
            Self::DecisionKeyTaken => (
                StatusCode::CONFLICT,
                "DECISION_KEY_TAKEN",
                "Another decision in this project already uses this key.".to_owned(),
                Some(BTreeMap::from([("key".to_owned(), "already used".to_owned())])),
                None,
            ),
            Self::DecisionConflict(details) => (
                StatusCode::CONFLICT,
                "DECISION_CONFLICT",
                "Someone saved this decision since you opened it.".to_owned(),
                None,
                Some(details),
            ),
            Self::VersionNotFound => (
                StatusCode::NOT_FOUND,
                "VERSION_NOT_FOUND",
                "This decision has no such version.".to_owned(),
                None,
                None,
            ),
            Self::VersionUnchanged(version) => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "VERSION_UNCHANGED",
                format!("Nothing changed since version {version}."),
                None,
                Some(serde_json::json!({ "version": version })),
            ),
            Self::ScenarioNotFound => (
                StatusCode::NOT_FOUND,
                "SCENARIO_NOT_FOUND",
                "This project has no such test scenario.".to_owned(),
                None,
                None,
            ),
            Self::FindingMissing => (
                StatusCode::NOT_FOUND,
                "FINDING_NOT_FOUND",
                "The decision's draft no longer has this finding.".to_owned(),
                None,
                None,
            ),
            Self::ScenarioNameTaken => (
                StatusCode::CONFLICT,
                "SCENARIO_NAME_TAKEN",
                "Another scenario of this decision already has this name.".to_owned(),
                Some(BTreeMap::from([("name".to_owned(), "already used".to_owned())])),
                None,
            ),
            Self::ReleaseNotFound => (
                StatusCode::NOT_FOUND,
                "RELEASE_NOT_FOUND",
                "This project has no such release.".to_owned(),
                None,
                None,
            ),
            Self::DeploymentNotFound => (
                StatusCode::NOT_FOUND,
                "DEPLOYMENT_NOT_FOUND",
                "This environment has no such deployment.".to_owned(),
                None,
                None,
            ),
            Self::TokenNotFound => (
                StatusCode::NOT_FOUND,
                "TOKEN_NOT_FOUND",
                "This environment has no such live token.".to_owned(),
                None,
                None,
            ),
            Self::EnvironmentNotFound => (
                StatusCode::NOT_FOUND,
                "ENVIRONMENT_NOT_FOUND",
                "Environments are staging and production.".to_owned(),
                None,
                None,
            ),
            Self::UnversionedDecisions(keys) => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "UNVERSIONED_DECISIONS",
                "Save a version of every decision before making a release.".to_owned(),
                None,
                Some(serde_json::json!({ "keys": keys })),
            ),
            Self::NothingToRelease => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "NOTHING_TO_RELEASE",
                "This project has no decision to release yet.".to_owned(),
                None,
                None,
            ),
            Self::ApprovalRequired => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "APPROVAL_REQUIRED",
                "Production is published after a second person approves the release.".to_owned(),
                None,
                None,
            ),
            Self::ReleaseConflict(version) => (
                StatusCode::CONFLICT,
                "RELEASE_CONFLICT",
                format!("Release {version} was just created by someone else. Try again."),
                None,
                Some(serde_json::json!({ "version": version })),
            ),
            Self::NotRetryable => (
                StatusCode::CONFLICT,
                "NOT_RETRYABLE",
                "Only a deployment that gave up can be retried.".to_owned(),
                None,
                None,
            ),
            Self::ApprovalNotFound => (
                StatusCode::NOT_FOUND,
                "APPROVAL_NOT_FOUND",
                "This project has no such approval request.".to_owned(),
                None,
                None,
            ),
            Self::AnalysisNotFound => (
                StatusCode::NOT_FOUND,
                "ANALYSIS_NOT_FOUND",
                "This project has no such analysis.".to_owned(),
                None,
                None,
            ),
            Self::AnalysisDisabled => (
                StatusCode::SERVICE_UNAVAILABLE,
                "ANALYSIS_DISABLED",
                "Decision analysis is disabled on this installation.".to_owned(),
                None,
                None,
            ),
            Self::AnalysisOutcomeUnconfigured => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "ANALYSIS_OUTCOME_UNCONFIGURED",
                "Choose an outcome field in the decision-log settings before running an analysis."
                    .to_owned(),
                None,
                None,
            ),
            Self::NoSchedule => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "NO_SCHEDULE",
                "This environment has no release waiting for a date.".to_owned(),
                None,
                None,
            ),
            Self::NotOnStaging => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "NOT_ON_STAGING",
                "Only the release live on staging can be asked for production.".to_owned(),
                None,
                None,
            ),
            Self::NoApprover => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "NO_APPROVER",
                "No owner other than the release's creator and you can approve it. Add another owner."
                    .to_owned(),
                None,
                None,
            ),
            Self::ProtectedFieldsNeedJustification(fields) => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "PROTECTED_FIELD_JUSTIFICATION_REQUIRED",
                "This release reads protected fields. Add a justification for the approval request."
                    .to_owned(),
                None,
                Some(serde_json::json!({ "fields": fields })),
            ),
            Self::ApprovalPending => (
                StatusCode::CONFLICT,
                "APPROVAL_PENDING",
                "Another request is waiting for approval. Decide or withdraw it first.".to_owned(),
                None,
                None,
            ),
            Self::SelfApproval => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "SELF_APPROVAL",
                "You made this release or asked for it: another owner must decide.".to_owned(),
                None,
                None,
            ),
            Self::AlreadyDecided => (
                StatusCode::CONFLICT,
                "APPROVAL_DECIDED",
                "This request has already been decided or withdrawn.".to_owned(),
                None,
                None,
            ),
            Self::NeverApproved => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "NEVER_APPROVED",
                "Production can only go back to a release that was approved for it.".to_owned(),
                None,
                None,
            ),
            Self::AlreadyLive => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "ALREADY_LIVE",
                "This release is already the one production runs.".to_owned(),
                None,
                None,
            ),
            Self::NotRequester => (
                StatusCode::FORBIDDEN,
                "NOT_REQUESTER",
                "Only the person who asked can withdraw this request.".to_owned(),
                None,
                None,
            ),
            Self::RecordNotFound => (
                StatusCode::NOT_FOUND,
                "RECORD_NOT_FOUND",
                "This decision record does not exist in this project.".to_owned(),
                None,
                None,
            ),
            Self::ReleaseNotPublished => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "RELEASE_NOT_PUBLISHED",
                "This release was never published to the token's environment with this decision."
                    .to_owned(),
                None,
                None,
            ),
            Self::ReferenceTaken => (
                StatusCode::CONFLICT,
                "REFERENCE_TAKEN",
                "Another request already has this reference.".to_owned(),
                None,
                None,
            ),
            Self::Verification {
                status,
                code,
                message,
            } => (status, code, sentence(&message), None, None),
            Self::RequestNotFound => (
                StatusCode::NOT_FOUND,
                "REQUEST_NOT_FOUND",
                "This intake request does not exist in this project.".to_owned(),
                None,
                None,
            ),
            Self::CallbackTaken => (
                StatusCode::CONFLICT,
                "CALLBACK_TAKEN",
                "This request already has a call-back number.".to_owned(),
                None,
                None,
            ),
            Self::RuleTaken => (
                StatusCode::CONFLICT,
                "RULE_TAKEN",
                "A rule already covers this product and branch.".to_owned(),
                None,
                None,
            ),
            Self::AssignmentRuleNotFound => (
                StatusCode::NOT_FOUND,
                "ASSIGNMENT_RULE_NOT_FOUND",
                "This assignment rule does not exist in this project.".to_owned(),
                None,
                None,
            ),
            Self::RetentionRuleRuns(details) => (
                StatusCode::CONFLICT,
                "RETENTION_RULE_RUNS",
                "A retention rule keeps this project's records whole: they cannot be anonymised \
                 until it ends."
                    .to_owned(),
                None,
                Some(details),
            ),
            Self::RetentionRuleNotFound => (
                StatusCode::NOT_FOUND,
                "RETENTION_RULE_NOT_FOUND",
                "This project has no such retention rule.".to_owned(),
                None,
                None,
            ),
            Self::ContestNotFound => (
                StatusCode::NOT_FOUND,
                "CONTEST_NOT_FOUND",
                "This project has no such contest.".to_owned(),
                None,
                None,
            ),
            Self::ContestOpen => (
                StatusCode::CONFLICT,
                "CONTEST_OPEN",
                "This decision already has a contest under review.".to_owned(),
                None,
                None,
            ),
            Self::ContestReviewed => (
                StatusCode::CONFLICT,
                "CONTEST_REVIEWED",
                "This contest has already been reviewed.".to_owned(),
                None,
                None,
            ),
            Self::InvalidLogToken => (
                StatusCode::UNAUTHORIZED,
                "INVALID_TOKEN",
                "The decision-log token is missing, unknown or revoked.".to_owned(),
                None,
                None,
            ),
            Self::InvalidCiToken => (
                StatusCode::UNAUTHORIZED,
                "INVALID_TOKEN",
                "The CI token is missing, unknown or revoked.".to_owned(),
                None,
                None,
            ),
            Self::BatchTooLarge => (
                StatusCode::BAD_REQUEST,
                "TOO_MANY_RECORDS",
                format!(
                    "Send at most {} records at once.",
                    donka_decision_log::MAX_BATCH_RECORDS
                ),
                None,
                None,
            ),
            Self::LicenceInactive(status) => (
                StatusCode::FORBIDDEN,
                "LICENCE_INACTIVE",
                "This installation's licence is not valid: Studio stays readable and \
                 exportable, but new versions and releases wait for a valid licence."
                    .to_owned(),
                None,
                Some(serde_json::json!({ "status": status })),
            ),
            Self::ProductionNeedsLicence => (
                StatusCode::FORBIDDEN,
                "PRODUCTION_NEEDS_LICENCE",
                "Studio runs in evaluation, without a licence file: releases cannot reach \
                 production."
                    .to_owned(),
                None,
                None,
            ),
            Self::ModuleNotLicensed(module) => (
                StatusCode::FORBIDDEN,
                "MODULE_NOT_LICENSED",
                format!("The {module} module is not part of this installation's licence."),
                None,
                Some(serde_json::json!({ "module": module.as_str() })),
            ),
            Self::ModuleOff(module) => (
                StatusCode::FORBIDDEN,
                "MODULE_OFF",
                format!("The {module} module is turned off on this installation."),
                None,
                Some(serde_json::json!({ "module": module.as_str() })),
            ),
            Self::ExplainDeclined => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "EXPLAIN_DECLINED",
                "The explanation service declined to explain this decision.".to_owned(),
                None,
                None,
            ),
            Self::ExplainUnavailable(_) => (
                StatusCode::BAD_GATEWAY,
                "EXPLAIN_UNAVAILABLE",
                "The explanation service did not answer. Try again in a moment.".to_owned(),
                None,
                None,
            ),
            Self::DatabaseUnavailable => (
                StatusCode::SERVICE_UNAVAILABLE,
                "DATABASE_UNAVAILABLE",
                "The database is not reachable. Try again shortly.".to_owned(),
                None,
                None,
            ),
            Self::RouteNotFound => (
                StatusCode::NOT_FOUND,
                "NOT_FOUND",
                "There is no endpoint at this path.".to_owned(),
                None,
                None,
            ),
            Self::Unauthenticated => (
                StatusCode::UNAUTHORIZED,
                "UNAUTHENTICATED",
                "Sign in to continue.".to_owned(),
                None,
                None,
            ),
            // One message for every sign-in failure: it must not reveal whether
            // the email exists or the account is locked.
            Self::InvalidCredentials => (
                StatusCode::UNAUTHORIZED,
                "INVALID_CREDENTIALS",
                "Email or password is incorrect.".to_owned(),
                None,
                None,
            ),
            Self::CsrfRequired => (
                StatusCode::FORBIDDEN,
                "CSRF_REQUIRED",
                format!("Requests that change data must send the {} header.", crate::auth::CSRF_HEADER),
                None,
                None,
            ),
            Self::InvalidSetupLink => (
                StatusCode::BAD_REQUEST,
                "INVALID_SETUP_LINK",
                "This link is invalid, already used or expired. Ask an administrator for a new one."
                    .to_owned(),
                None,
                None,
            ),
            Self::Forbidden => (
                StatusCode::FORBIDDEN,
                "FORBIDDEN",
                "You do not have permission to do this.".to_owned(),
                None,
                None,
            ),
            Self::EmailTaken => (
                StatusCode::CONFLICT,
                "EMAIL_TAKEN",
                "Someone already has an account with this email.".to_owned(),
                Some(BTreeMap::from([(
                    "email".to_owned(),
                    "already used".to_owned(),
                )])),
                None,
            ),
            Self::SignInExpired => (
                StatusCode::UNAUTHORIZED,
                "SIGN_IN_EXPIRED",
                "This sign-in has expired. Enter your email and password again.".to_owned(),
                None,
                None,
            ),
            Self::InvalidCode => (
                StatusCode::BAD_REQUEST,
                "INVALID_CODE",
                "This code is not valid. Use the current code from your authenticator app."
                    .to_owned(),
                Some(BTreeMap::from([("code".to_owned(), "not valid".to_owned())])),
                None,
            ),
            Self::SecondStepAlreadyOn => (
                StatusCode::CONFLICT,
                "SECOND_STEP_ALREADY_ON",
                "Two-step sign-in is already on for this account.".to_owned(),
                None,
                None,
            ),
            Self::SecondStepOff => (
                StatusCode::CONFLICT,
                "SECOND_STEP_OFF",
                "Two-step sign-in is not on for this account.".to_owned(),
                None,
                None,
            ),
            Self::SetUpNeedsSecondStep => (
                StatusCode::CONFLICT,
                "SECOND_STEP_REQUIRED",
                "Set up two-step sign-in first: the first administrator holds every right."
                    .to_owned(),
                None,
                None,
            ),
            Self::AlreadySetUp => (
                StatusCode::CONFLICT,
                "ALREADY_SET_UP",
                "This installation is already set up.".to_owned(),
                None,
                None,
            ),
            Self::NotSetUp => (
                StatusCode::CONFLICT,
                "NOT_SET_UP",
                "Finish setting up the installation first.".to_owned(),
                None,
                None,
            ),
            Self::SecondStepRequired => (
                StatusCode::CONFLICT,
                "SECOND_STEP_REQUIRED",
                "Your organisation requires two-step sign-in for this account; it cannot be turned off."
                    .to_owned(),
                None,
                None,
            ),
            // Also the answer for a project the reader is not a member of: whether
            // it exists is not theirs to know.
            Self::ProjectNotFound => (
                StatusCode::NOT_FOUND,
                "PROJECT_NOT_FOUND",
                "This project does not exist, or you are not one of its members.".to_owned(),
                None,
                None,
            ),
            Self::ProjectKeyTaken => (
                StatusCode::CONFLICT,
                "PROJECT_KEY_TAKEN",
                "Another project already uses this key.".to_owned(),
                Some(BTreeMap::from([("key".to_owned(), "already used".to_owned())])),
                None,
            ),
            Self::ProjectArchived => (
                StatusCode::CONFLICT,
                "PROJECT_ARCHIVED",
                "This project is archived. Restore it to make changes.".to_owned(),
                None,
                None,
            ),
            Self::AlreadyMember => (
                StatusCode::CONFLICT,
                "ALREADY_MEMBER",
                "This person is already a member of the project.".to_owned(),
                None,
                None,
            ),
            Self::MemberNotFound => (
                StatusCode::NOT_FOUND,
                "MEMBER_NOT_FOUND",
                "This person is not a member of the project.".to_owned(),
                None,
                None,
            ),
            Self::LastOwner => (
                StatusCode::CONFLICT,
                "LAST_OWNER",
                "A project needs at least one owner. Make someone else an owner first.".to_owned(),
                None,
                None,
            ),
            Self::NoSuchUser => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "NO_SUCH_USER",
                "No Studio account uses this email. Ask an administrator to invite them first."
                    .to_owned(),
                Some(BTreeMap::from([("email".to_owned(), "no account".to_owned())])),
                None,
            ),
            Self::InvalidField { field, message } => (
                StatusCode::BAD_REQUEST,
                "INVALID_REQUEST",
                format!("Check the {field} field."),
                Some(BTreeMap::from([(field.to_owned(), message)])),
                None,
            ),
            Self::InvalidContract(reason) => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "INVALID_CONTRACT",
                format!("The input fields cannot be used: {reason}."),
                None,
                Some(serde_json::json!({ "reason": reason })),
            ),
            Self::InvalidPack(reason) => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "INVALID_PACK",
                format!("This pack cannot be used: {reason}."),
                None,
                Some(serde_json::json!({ "reason": reason })),
            ),
            Self::PackTooLarge => (
                StatusCode::PAYLOAD_TOO_LARGE,
                "PACK_TOO_LARGE",
                format!(
                    "A pack file is at most {} MB.",
                    donka_pack::MAX_FILE_BYTES / 1024 / 1024
                ),
                None,
                None,
            ),
            Self::PackNotFound => (
                StatusCode::NOT_FOUND,
                "PACK_NOT_FOUND",
                "This installation offers no pack with this key.".to_owned(),
                None,
                None,
            ),
            Self::DocumentNotFound => (
                StatusCode::NOT_FOUND,
                "DOCUMENT_NOT_FOUND",
                "This project has no such document.".to_owned(),
                None,
                None,
            ),
            Self::DocumentVersionNotFound => (
                StatusCode::NOT_FOUND,
                "DOCUMENT_VERSION_NOT_FOUND",
                "This document has no such version.".to_owned(),
                None,
                None,
            ),
            Self::AssistantUnavailable(_) => (
                StatusCode::BAD_GATEWAY,
                "ASSISTANT_UNAVAILABLE",
                "The assistant's language model did not answer. Try again in a moment.".to_owned(),
                None,
                None,
            ),
            Self::ProposalNotFound => (
                StatusCode::NOT_FOUND,
                "PROPOSAL_NOT_FOUND",
                "This project has no such proposal.".to_owned(),
                None,
                None,
            ),
            Self::ReadingNotFound => (
                StatusCode::NOT_FOUND,
                "READING_NOT_FOUND",
                "This project has no such reading.".to_owned(),
                None,
                None,
            ),
            Self::ReadingNotReady(status) => (
                StatusCode::CONFLICT,
                "READING_NOT_READY",
                format!("This reading is {status}: its data are confirmed once it is read, and a proposal is drafted from it once they are confirmed."),
                None,
                Some(serde_json::json!({ "status": status })),
            ),
            Self::ProposalNotReady(status) => (
                StatusCode::CONFLICT,
                "PROPOSAL_NOT_READY",
                format!("This proposal is {status}: only a ready proposal is accepted or discarded."),
                None,
                Some(serde_json::json!({ "status": status })),
            ),
            Self::DocumentTooLarge(bytes) => (
                StatusCode::PAYLOAD_TOO_LARGE,
                "DOCUMENT_TOO_LARGE",
                format!("A document is at most {} MB.", bytes / 1024 / 1024),
                None,
                Some(serde_json::json!({ "maxBytes": bytes })),
            ),
            Self::UnreadableDocument(reason) => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "DOCUMENT_UNREADABLE",
                match reason {
                    "unknown_format" => "Only PDF, Word (DOCX), Markdown and text files are read.",
                    "no_text" => "This PDF holds no text: it looks like a scan, which is not read.",
                    "too_long" => "This document holds too much text to be read.",
                    _ => "This document could not be read.",
                }
                .to_owned(),
                None,
                Some(serde_json::json!({ "reason": reason })),
            ),
            Self::RateLimited(wait) => {
                let seconds = retry_after_seconds(wait);
                (
                    StatusCode::TOO_MANY_REQUESTS,
                    "RATE_LIMITED",
                    format!("Too many attempts from this address. Try again in {seconds} seconds."),
                    None,
                    Some(serde_json::json!({ "retryAfterSeconds": seconds })),
                )
            }
            Self::Internal(reason) => {
                tracing::error!(%reason, "unexpected failure");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "INTERNAL_ERROR",
                    "Something went wrong on our side. Quote the request id if you report it."
                        .to_owned(),
                    None,
                    None,
                )
            }
        };
        let body = ErrorBody {
            message,
            code,
            request_id,
            fields,
            details,
        };
        let mut response = (status, Json(body)).into_response();
        if let Some(seconds) = retry_after {
            response
                .headers_mut()
                .insert(header::RETRY_AFTER, HeaderValue::from(seconds));
        }
        response
    }
}

/// Whole seconds, rounded up so a client that waits that long is let through.
fn retry_after_seconds(wait: std::time::Duration) -> u64 {
    wait.as_secs() + u64::from(wait.subsec_nanos() > 0)
}
