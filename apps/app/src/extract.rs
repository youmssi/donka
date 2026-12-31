use crate::auth::CurrentUser;
use crate::error::ApiError;
use crate::AppState;
use axum::extract::{FromRequest, FromRequestParts, Path};
use axum::http::request::Parts;
use donka_project::Access;
use donka_release::Environment;
use std::collections::HashMap;
use uuid::Uuid;

/// `axum::Json` whose rejections use the API error shape (`400 INVALID_REQUEST`).
#[derive(FromRequest)]
#[from_request(via(axum::Json), rejection(ApiError))]
pub struct ApiJson<T>(pub T);

/// The signed-in user's access to the project in the `{project_id}` path segment.
///
/// Every project route takes this extractor, so membership is checked in one
/// place: a non-member (or a malformed id) gets `404 PROJECT_NOT_FOUND`. Role
/// checks happen in the project module, which is the only code that can build
/// an [`Access`].
pub struct ProjectAccess(pub Access);

impl FromRequestParts<AppState> for ProjectAccess {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let user = parts
            .extensions
            .get::<CurrentUser>()
            .ok_or(ApiError::Unauthenticated)?
            .user
            .id;
        let project_id = path_id(parts, state, "project_id")
            .await
            .ok_or(ApiError::ProjectNotFound)?;
        Ok(Self(state.projects.access(user, project_id).await?))
    }
}

/// The member in the `{user_id}` path segment; a malformed id is `404 MEMBER_NOT_FOUND`.
pub struct MemberId(pub Uuid);

impl FromRequestParts<AppState> for MemberId {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        path_id(parts, state, "user_id")
            .await
            .map(Self)
            .ok_or(ApiError::MemberNotFound)
    }
}

/// The decision in the `{decision_id}` path segment; a malformed id is `404 DECISION_NOT_FOUND`.
pub struct DecisionId(pub Uuid);

impl FromRequestParts<AppState> for DecisionId {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        path_id(parts, state, "decision_id")
            .await
            .map(Self)
            .ok_or(ApiError::DecisionMissing)
    }
}

/// The scenario in the `{scenario_id}` path segment; a malformed id is `404 SCENARIO_NOT_FOUND`.
pub struct ScenarioId(pub Uuid);

impl FromRequestParts<AppState> for ScenarioId {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        path_id(parts, state, "scenario_id")
            .await
            .map(Self)
            .ok_or(ApiError::ScenarioNotFound)
    }
}

/// The version in the `{number}` path segment; anything but a number is `404 VERSION_NOT_FOUND`.
pub struct VersionNumber(pub i32);

impl FromRequestParts<AppState> for VersionNumber {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let Path(params) = Path::<HashMap<String, String>>::from_request_parts(parts, state)
            .await
            .map_err(|_| ApiError::VersionNotFound)?;
        params
            .get("number")
            .and_then(|number| number.parse().ok())
            .map(Self)
            .ok_or(ApiError::VersionNotFound)
    }
}

/// The release in the `{release_id}` path segment; a malformed id is `404 RELEASE_NOT_FOUND`.
pub struct ReleaseId(pub Uuid);

impl FromRequestParts<AppState> for ReleaseId {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        path_id(parts, state, "release_id")
            .await
            .map(Self)
            .ok_or(ApiError::ReleaseNotFound)
    }
}

/// The decision record in the `{record_id}` path segment; a malformed id is `404 RECORD_NOT_FOUND`.
pub struct RecordId(pub Uuid);

impl FromRequestParts<AppState> for RecordId {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        path_id(parts, state, "record_id")
            .await
            .map(Self)
            .ok_or(ApiError::RecordNotFound)
    }
}

/// The intake request in the `{request_id}` path segment; a malformed id is `404 REQUEST_NOT_FOUND`.
pub struct RequestId(pub Uuid);

impl FromRequestParts<AppState> for RequestId {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        path_id(parts, state, "request_id")
            .await
            .map(Self)
            .ok_or(ApiError::RequestNotFound)
    }
}

/// The retention rule in the `{rule_id}` path segment; a malformed id is `404 RETENTION_RULE_NOT_FOUND`.
pub struct RuleId(pub Uuid);

impl FromRequestParts<AppState> for RuleId {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        path_id(parts, state, "rule_id")
            .await
            .map(Self)
            .ok_or(ApiError::RetentionRuleNotFound)
    }
}

/// The contest in the `{contest_id}` path segment; a malformed id is `404 CONTEST_NOT_FOUND`.
pub struct ContestId(pub Uuid);

impl FromRequestParts<AppState> for ContestId {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        path_id(parts, state, "contest_id")
            .await
            .map(Self)
            .ok_or(ApiError::ContestNotFound)
    }
}

/// The deployment in the `{deployment_id}` path segment; a malformed id is `404 DEPLOYMENT_NOT_FOUND`.
pub struct DeploymentId(pub Uuid);

impl FromRequestParts<AppState> for DeploymentId {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        path_id(parts, state, "deployment_id")
            .await
            .map(Self)
            .ok_or(ApiError::DeploymentNotFound)
    }
}

/// The approval in the `{approval_id}` path segment; a malformed id is `404 APPROVAL_NOT_FOUND`.
pub struct ApprovalId(pub Uuid);

impl FromRequestParts<AppState> for ApprovalId {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        path_id(parts, state, "approval_id")
            .await
            .map(Self)
            .ok_or(ApiError::ApprovalNotFound)
    }
}

/// The token in the `{token_id}` path segment; a malformed id is `404 TOKEN_NOT_FOUND`.
pub struct TokenId(pub Uuid);

impl FromRequestParts<AppState> for TokenId {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        path_id(parts, state, "token_id")
            .await
            .map(Self)
            .ok_or(ApiError::TokenNotFound)
    }
}

/// The environment in the `{environment}` path segment (`staging` or
/// `production`); anything else is `404 ENVIRONMENT_NOT_FOUND`.
pub struct EnvironmentKey(pub Environment);

impl FromRequestParts<AppState> for EnvironmentKey {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let Path(params) = Path::<HashMap<String, String>>::from_request_parts(parts, state)
            .await
            .map_err(|_| ApiError::EnvironmentNotFound)?;
        params
            .get("environment")
            .and_then(|key| Environment::parse(key))
            .map(Self)
            .ok_or(ApiError::EnvironmentNotFound)
    }
}

async fn path_id(parts: &mut Parts, state: &AppState, name: &str) -> Option<Uuid> {
    let Path(params) = Path::<HashMap<String, String>>::from_request_parts(parts, state)
        .await
        .ok()?;
    params.get(name).and_then(|id| Uuid::parse_str(id).ok())
}

/// The library document in the `{document_id}` path segment; a malformed id is
/// `404 DOCUMENT_NOT_FOUND`.
pub struct DocumentId(pub Uuid);

impl FromRequestParts<AppState> for DocumentId {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        path_id(parts, state, "document_id")
            .await
            .map(Self)
            .ok_or(ApiError::DocumentNotFound)
    }
}

/// The proposal in the `{proposal_id}` path segment; a malformed id is
/// `404 PROPOSAL_NOT_FOUND`.
pub struct ProposalId(pub Uuid);

impl FromRequestParts<AppState> for ProposalId {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        path_id(parts, state, "proposal_id")
            .await
            .map(Self)
            .ok_or(ApiError::ProposalNotFound)
    }
}

/// The conversation thread in the `{conversation_id}` path segment (DNK-126); a malformed id is
/// `404 CONVERSATION_NOT_FOUND`.
pub struct ConversationId(pub Uuid);

impl FromRequestParts<AppState> for ConversationId {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        path_id(parts, state, "conversation_id")
            .await
            .map(Self)
            .ok_or(ApiError::ConversationNotFound)
    }
}

/// The `reading_id` of the path (DNK-122); a malformed one reads as not found.
pub struct ReadingId(pub Uuid);

impl FromRequestParts<AppState> for ReadingId {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        path_id(parts, state, "reading_id")
            .await
            .map(Self)
            .ok_or(ApiError::ReadingNotFound)
    }
}
