//! The conversation about a decision (DNK-112): any member asks the assistant about its rules,
//! form and mappings and reads the answers, with their sources; a request to change something
//! becomes a proposal through DNK-111's checks and diff, started for an editor, never an edit.

use crate::error::{ApiError, ErrorBody};
use crate::extract::{ApiJson, ProjectAccess};
use crate::routes::people::{emails, person, PersonRef};
use crate::routes::proposals::{model, start};
use crate::AppState;
use axum::extract::{Query, State};
use axum::Json;
use chrono::{DateTime, Utc};
use donka_authoring::conversation::{self, ChatMessage, ReplyKind, Role};
use donka_authoring::proposal::Source;
use donka_authoring::proposals::{DocumentRef, MAX_DOCUMENTS};
use donka_project::Role as ProjectRole;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

#[derive(Deserialize, IntoParams)]
#[serde(rename_all = "camelCase")]
pub struct ConversationParams {
    /// The decision the conversation is about.
    pub decision_key: String,
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ConversationQuestion {
    pub decision_key: String,
    pub question: String,
    /// Library documents the assistant reads with the question (their latest versions), at most
    /// 10; a change asked needs at least one.
    #[serde(default)]
    pub documents: Vec<Uuid>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum ConversationRole {
    Person,
    Assistant,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ConversationSource {
    /// `node:<name>` for a node of the graph, `document#section` for a document's section.
    pub reference: String,
    /// The section's heading, for a document.
    pub heading: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct ConversationDocument {
    pub id: Uuid,
    pub name: String,
    pub version: i32,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ConversationMessage {
    pub id: Uuid,
    pub role: ConversationRole,
    /// Who asked; absent for the assistant.
    pub author: Option<PersonRef>,
    pub created_at: DateTime<Utc>,
    pub text: String,
    pub sources: Vec<ConversationSource>,
    /// The documents a question was asked with.
    pub documents: Vec<ConversationDocument>,
    /// The proposal a change request started.
    pub proposal_id: Option<Uuid>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ConversationExchange {
    pub question: ConversationMessage,
    pub answer: ConversationMessage,
    /// The person asked for a change that was not drafted: `viewer` (only editors start
    /// proposals) or `no_documents` (a proposal is drafted from documents).
    pub change_not_started: Option<String>,
}

fn message(emails: &HashMap<Uuid, String>, m: ChatMessage) -> ConversationMessage {
    ConversationMessage {
        id: m.id,
        role: match m.role {
            Role::Person => ConversationRole::Person,
            Role::Assistant => ConversationRole::Assistant,
        },
        author: person(emails, m.author),
        created_at: m.created_at,
        sources: m
            .sources
            .iter()
            .map(|reference| ConversationSource {
                reference: reference.clone(),
                heading: m.headings.get(reference).cloned(),
            })
            .collect(),
        text: m.text,
        documents: m
            .documents
            .into_iter()
            .map(|d| ConversationDocument {
                id: d.id,
                name: d.name,
                version: d.version,
            })
            .collect(),
        proposal_id: m.proposal_id,
    }
}

/// A decision's conversation, oldest first (any member).
#[utoipa::path(
    get,
    path = "/projects/{project_id}/conversation",
    tag = "proposals",
    params(("project_id" = Uuid, Path), ConversationParams),
    responses(
        (status = 200, body = Vec<ConversationMessage>),
        (status = 403, description = "Authoring is off (MODULE_NOT_LICENSED, MODULE_OFF)", body = ErrorBody),
        (status = 404, description = "Not a member (PROJECT_NOT_FOUND)", body = ErrorBody),
    )
)]
pub async fn read(
    State(state): State<AppState>,
    ProjectAccess(access): ProjectAccess,
    Query(params): Query<ConversationParams>,
) -> Result<Json<Vec<ConversationMessage>>, ApiError> {
    model(&state)?;
    let messages = state
        .conversations
        .list(&access, &params.decision_key)
        .await?;
    let emails = emails(&state, messages.iter().map(|m| m.author)).await?;
    Ok(Json(
        messages.into_iter().map(|m| message(&emails, m)).collect(),
    ))
}

/// Asks the assistant about a decision (any member). It answers from the graph, the documents
/// sent and the conversation so far, with sources. A request to change something starts a
/// proposal for an editor, checked and shown as any proposal; nothing is edited.
#[utoipa::path(
    post,
    path = "/projects/{project_id}/conversation",
    tag = "proposals",
    params(("project_id" = Uuid, Path)),
    request_body = ConversationQuestion,
    responses(
        (status = 200, body = ConversationExchange),
        (status = 400, description = "An empty or long question, an invalid key, more than 10 documents (INVALID_REQUEST)", body = ErrorBody),
        (status = 403, description = "Authoring is off (MODULE_NOT_LICENSED, MODULE_OFF)", body = ErrorBody),
        (status = 404, description = "A document is not in the library (DOCUMENT_NOT_FOUND)", body = ErrorBody),
        (status = 502, description = "The model did not answer (ASSISTANT_UNAVAILABLE); the question is kept", body = ErrorBody),
    )
)]
pub async fn ask(
    State(state): State<AppState>,
    ProjectAccess(access): ProjectAccess,
    ApiJson(req): ApiJson<ConversationQuestion>,
) -> Result<Json<ConversationExchange>, ApiError> {
    let client = model(&state)?;
    let key = donka_decision::check_key(&req.decision_key)?;
    let mut chosen: Vec<Uuid> = Vec::new();
    for id in &req.documents {
        if !chosen.contains(id) {
            chosen.push(*id);
        }
    }
    if chosen.len() > MAX_DOCUMENTS {
        return Err(donka_authoring::ProposalsError::InvalidDocuments.into());
    }
    let graph = match state
        .decisions
        .list(&access)
        .await?
        .into_iter()
        .find(|d| d.key == key)
    {
        Some(summary) => Some(state.decisions.get(&access, summary.id).await?.content),
        None => None,
    };
    let mut documents = Vec::new();
    let mut sources = Vec::new();
    let mut headings = BTreeMap::new();
    for id in &chosen {
        let (name, version, sections) = state.library.latest_sections(&access, *id).await?;
        for section in sections {
            let source = Source {
                document: name.clone(),
                section,
            };
            headings.insert(
                source.reference(),
                source.section.heading.clone().unwrap_or_default(),
            );
            sources.push(source);
        }
        documents.push(DocumentRef {
            id: *id,
            name,
            version,
        });
    }
    let history = state.conversations.list(&access, &key).await?;
    let earlier = history.len().saturating_sub(conversation::HISTORY);
    let question = state
        .conversations
        .question(
            &access,
            &key,
            &req.question,
            &documents,
            &client.settings().model,
        )
        .await?;
    let (reply, _, _) = conversation::ask(
        &client,
        &key,
        graph.as_ref(),
        &sources,
        &history[earlier..],
        &question.text,
    )
    .await?;
    let mut change_not_started = None;
    let mut proposal_id = None;
    if reply.kind == ReplyKind::Change {
        if access.role() < ProjectRole::Editor {
            change_not_started = Some("viewer".to_owned());
        } else if chosen.is_empty() {
            change_not_started = Some("no_documents".to_owned());
        } else {
            let request = reply
                .change
                .clone()
                .unwrap_or_else(|| question.text.clone());
            proposal_id =
                Some(start(&state, &access, &client, &key, &request, chosen, None).await?);
        }
    }
    let answer = state
        .conversations
        .answer(&access, &key, &reply, headings, proposal_id)
        .await?;
    let emails = emails(&state, [question.author]).await?;
    Ok(Json(ConversationExchange {
        question: message(&emails, question),
        answer: message(&emails, answer),
        change_not_started,
    }))
}
