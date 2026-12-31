//! How each module's error becomes an [`ApiError`].

use super::*;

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
            ConversationError::InvalidTitle => Self::InvalidField {
                field: "title",
                message: format!(
                    "A name is 1 to {} characters.",
                    donka_authoring::conversation::MAX_TITLE_CHARS
                ),
            },
            ConversationError::ThreadNotFound => Self::ConversationNotFound,
            ConversationError::ThreadAccepted => Self::ConversationAccepted,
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
