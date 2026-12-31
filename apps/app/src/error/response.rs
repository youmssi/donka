//! The status, code and message each [`ApiError`] answers with.

use super::*;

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
            Self::ConversationNotFound => (
                StatusCode::NOT_FOUND,
                "CONVERSATION_NOT_FOUND",
                "This decision has no such conversation.".to_owned(),
                None,
                None,
            ),
            Self::ConversationAccepted => (
                StatusCode::CONFLICT,
                "CONVERSATION_ACCEPTED",
                "A proposal taken into the decision was asked for in this conversation, so it \
                 stays: put it aside instead."
                    .to_owned(),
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
