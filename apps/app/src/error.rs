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
    /// No such conversation thread in this project's decision (DNK-126).
    #[error("conversation not found")]
    ConversationNotFound,
    /// A proposal taken into the decision rests on the conversation, so it stays (DNK-126).
    #[error("a proposal in the decision rests on this conversation")]
    ConversationAccepted,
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

mod convert;
mod response;
