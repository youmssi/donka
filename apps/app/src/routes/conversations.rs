//! The conversation about a decision (DNK-112): any member asks the assistant about its rules,
//! form and mappings and reads the answers, with their sources; a request to change something
//! becomes a proposal through DNK-111's checks and diff, started for an editor, never an edit.

use crate::error::{ApiError, ErrorBody};
use crate::extract::{ApiJson, ConversationId, ProjectAccess};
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
    /// Which thread to read (DNK-126). Left out, it is the thread last worked in, and no thread
    /// at all answers an empty conversation.
    pub conversation_id: Option<Uuid>,
}

#[derive(Deserialize, IntoParams)]
#[serde(rename_all = "camelCase")]
pub struct ThreadsParams {
    /// The decision whose threads to list.
    pub decision_key: String,
    /// Also list the threads put aside. Default: false.
    #[serde(default)]
    pub archived: bool,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ConversationThread {
    pub id: Uuid,
    pub decision_key: String,
    /// From its first question, renamable; absent while nothing has been asked in it.
    pub title: Option<String>,
    pub created_at: DateTime<Utc>,
    /// When it was put aside; absent while it is in the list.
    pub archived_at: Option<DateTime<Utc>>,
    /// How many messages it holds.
    pub messages: i64,
    /// When its last message was kept; absent while it holds none.
    pub last_at: Option<DateTime<Utc>>,
}

impl From<conversation::Thread> for ConversationThread {
    fn from(thread: conversation::Thread) -> Self {
        Self {
            id: thread.id,
            decision_key: thread.decision_key,
            title: thread.title,
            created_at: thread.created_at,
            archived_at: thread.archived_at,
            messages: thread.messages,
            last_at: thread.last_at,
        }
    }
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct NewThread {
    pub decision_key: String,
    /// What it is about. Left out, the first question names it.
    pub title: Option<String>,
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ThreadChange {
    /// A new name, 1 to 120 characters.
    pub title: Option<String>,
    /// `true` puts the thread aside, `false` brings it back.
    pub archived: Option<bool>,
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ConversationQuestion {
    pub decision_key: String,
    /// Which thread to ask in (DNK-126). Left out, it is the thread last worked in, and a
    /// decision with none gets one.
    pub conversation_id: Option<Uuid>,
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
    let thread = match params.conversation_id {
        Some(id) => Some(state.conversations.thread(&access, id).await?),
        None => {
            state
                .conversations
                .latest(&access, &params.decision_key)
                .await?
        }
    };
    // A decision nobody has asked about yet has no thread, and so an empty conversation.
    let Some(thread) = thread else {
        return Ok(Json(Vec::new()));
    };
    let messages = state.conversations.list(&access, thread.id).await?;
    let emails = emails(&state, messages.iter().map(|m| m.author)).await?;
    Ok(Json(
        messages.into_iter().map(|m| message(&emails, m)).collect(),
    ))
}

/// A decision's conversation threads, the last one worked in first (any member, DNK-126).
#[utoipa::path(
    get,
    path = "/projects/{project_id}/conversations",
    tag = "proposals",
    params(("project_id" = Uuid, Path), ThreadsParams),
    responses(
        (status = 200, body = Vec<ConversationThread>),
        (status = 403, description = "Authoring is off (MODULE_NOT_LICENSED, MODULE_OFF)", body = ErrorBody),
        (status = 404, description = "Not a member (PROJECT_NOT_FOUND)", body = ErrorBody),
    )
)]
pub async fn threads(
    State(state): State<AppState>,
    ProjectAccess(access): ProjectAccess,
    Query(params): Query<ThreadsParams>,
) -> Result<Json<Vec<ConversationThread>>, ApiError> {
    model(&state)?;
    let threads = state
        .conversations
        .threads(&access, &params.decision_key, params.archived)
        .await?;
    Ok(Json(threads.into_iter().map(Into::into).collect()))
}

/// Starts another conversation thread on a decision (any member, DNK-126), so questions about
/// different matters do not pile into one.
#[utoipa::path(
    post,
    path = "/projects/{project_id}/conversations",
    tag = "proposals",
    params(("project_id" = Uuid, Path)),
    request_body = NewThread,
    responses(
        (status = 201, body = ConversationThread),
        (status = 400, description = "A name longer than 120 characters (INVALID_REQUEST)", body = ErrorBody),
        (status = 403, description = "Authoring is off (MODULE_NOT_LICENSED, MODULE_OFF)", body = ErrorBody),
        (status = 404, description = "Not a member (PROJECT_NOT_FOUND)", body = ErrorBody),
        (status = 409, description = "PROJECT_ARCHIVED", body = ErrorBody),
    )
)]
pub async fn start_thread(
    State(state): State<AppState>,
    ProjectAccess(access): ProjectAccess,
    ApiJson(req): ApiJson<NewThread>,
) -> Result<(axum::http::StatusCode, Json<ConversationThread>), ApiError> {
    model(&state)?;
    let thread = state
        .conversations
        .start(&access, &req.decision_key, req.title.as_deref())
        .await?;
    Ok((axum::http::StatusCode::CREATED, Json(thread.into())))
}

/// Renames a thread, or puts it aside and brings it back (editors and owners, DNK-126). A thread
/// put aside leaves the list and keeps every message: nothing is destroyed.
#[utoipa::path(
    patch,
    path = "/projects/{project_id}/conversations/{conversation_id}",
    tag = "proposals",
    params(("project_id" = Uuid, Path), ("conversation_id" = Uuid, Path)),
    request_body = ThreadChange,
    responses(
        (status = 200, body = ConversationThread),
        (status = 400, description = "An empty or long name, or neither change asked (INVALID_REQUEST)", body = ErrorBody),
        (status = 403, description = "A viewer (FORBIDDEN); authoring is off (MODULE_NOT_LICENSED, MODULE_OFF)", body = ErrorBody),
        (status = 404, description = "CONVERSATION_NOT_FOUND", body = ErrorBody),
        (status = 409, description = "PROJECT_ARCHIVED", body = ErrorBody),
    )
)]
pub async fn change_thread(
    State(state): State<AppState>,
    ProjectAccess(access): ProjectAccess,
    ConversationId(conversation): ConversationId,
    ApiJson(req): ApiJson<ThreadChange>,
) -> Result<Json<ConversationThread>, ApiError> {
    model(&state)?;
    if req.title.is_none() && req.archived.is_none() {
        return Err(ApiError::InvalidRequest(
            "name a new title, or whether to put the conversation aside".to_owned(),
        ));
    }
    let mut thread = state.conversations.thread(&access, conversation).await?;
    if let Some(title) = req.title.as_deref() {
        thread = state
            .conversations
            .rename(&access, conversation, title)
            .await?;
    }
    if let Some(aside) = req.archived {
        thread = state
            .conversations
            .archive(&access, conversation, aside)
            .await?;
    }
    Ok(Json(thread.into()))
}

/// Removes a conversation and its messages for good (owners, DNK-126). Audited. It is refused
/// while a proposal the conversation asked for sits in the decision: what a release rests on has
/// to keep the question it answers. Putting the thread aside is the way to clear the list.
#[utoipa::path(
    delete,
    path = "/projects/{project_id}/conversations/{conversation_id}",
    tag = "proposals",
    params(("project_id" = Uuid, Path), ("conversation_id" = Uuid, Path)),
    responses(
        (status = 204, description = "Removed"),
        (status = 403, description = "Not an owner (FORBIDDEN); authoring is off (MODULE_NOT_LICENSED, MODULE_OFF)", body = ErrorBody),
        (status = 404, description = "CONVERSATION_NOT_FOUND", body = ErrorBody),
        (status = 409, description = "A proposal in the decision rests on it (CONVERSATION_ACCEPTED); PROJECT_ARCHIVED", body = ErrorBody),
    )
)]
pub async fn remove_thread(
    State(state): State<AppState>,
    ProjectAccess(access): ProjectAccess,
    ConversationId(conversation): ConversationId,
) -> Result<axum::http::StatusCode, ApiError> {
    model(&state)?;
    state.conversations.remove(&access, conversation).await?;
    Ok(axum::http::StatusCode::NO_CONTENT)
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
    let asked = prepare(&state, &access, &req).await?;
    let (reply, _, _) = conversation::ask(
        &asked.client,
        &asked.key,
        asked.graph.as_ref(),
        &asked.sources,
        &asked.history,
        &asked.question.text,
    )
    .await?;
    Ok(Json(finish(&state, &access, asked, reply).await?))
}

/// A question checked and kept, with what the assistant reads to answer it.
struct Asked {
    client: donka_model::Client,
    key: String,
    /// The thread the question was kept in, which its answer joins.
    thread: Uuid,
    graph: Option<serde_json::Value>,
    sources: Vec<Source>,
    headings: BTreeMap<String, String>,
    chosen: Vec<Uuid>,
    history: Vec<ChatMessage>,
    question: ChatMessage,
}

/// Checks the question, gathers the graph and the documents' sections, and keeps the question.
async fn prepare(
    state: &AppState,
    access: &donka_project::Access,
    req: &ConversationQuestion,
) -> Result<Asked, ApiError> {
    let client = model(state)?;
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
        .list(access)
        .await?
        .into_iter()
        .find(|d| d.key == key)
    {
        Some(summary) => Some(state.decisions.get(access, summary.id).await?.content),
        None => None,
    };
    let mut documents = Vec::new();
    let mut sources = Vec::new();
    let mut headings = BTreeMap::new();
    for id in &chosen {
        let (name, version, sections) = state.library.latest_sections(access, *id).await?;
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
    // The thread named, the one last worked in, or a new one: the interface may ask without
    // naming a thread, and the question still lands somewhere.
    let thread = state
        .conversations
        .for_question(access, &key, req.conversation_id)
        .await?;
    let mut history = state.conversations.list(access, thread.id).await?;
    let earlier = history.len().saturating_sub(conversation::HISTORY);
    history.drain(..earlier);
    let question = state
        .conversations
        .question(
            access,
            thread.id,
            &key,
            &req.question,
            &documents,
            &client.settings().model,
        )
        .await?;
    Ok(Asked {
        client,
        key,
        thread: thread.id,
        graph,
        sources,
        headings,
        chosen,
        history,
        question,
    })
}

/// Starts the proposal a change asks for, keeps the answer and returns the exchange.
async fn finish(
    state: &AppState,
    access: &donka_project::Access,
    asked: Asked,
    reply: conversation::Reply,
) -> Result<ConversationExchange, ApiError> {
    let Asked {
        client,
        key,
        thread,
        headings,
        chosen,
        question,
        ..
    } = asked;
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
            proposal_id = Some(
                start(state, access, &client, &key, &request, chosen, None)
                    .await?
                    .summary
                    .id,
            );
        }
    }
    let answer = state
        .conversations
        .answer(access, thread, &key, &reply, headings, proposal_id)
        .await?;
    let emails = emails(state, [question.author]).await?;
    Ok(ConversationExchange {
        question: message(&emails, question),
        answer: message(&emails, answer),
        change_not_started,
    })
}

/// The header that tells the AI SDK's `useChat` the body is its UI message stream.
const UI_STREAM_HEADER: &str = "x-vercel-ai-ui-message-stream";

/// One server-sent event of the UI message stream.
fn event(value: serde_json::Value) -> axum::response::sse::Event {
    axum::response::sse::Event::default().data(value.to_string())
}

/// An error as the stream's `error` part: its text is the error body the JSON route returns, so
/// a client reads the same code (`ASSISTANT_UNAVAILABLE`, …).
async fn error_part(error: ApiError) -> serde_json::Value {
    use axum::response::IntoResponse;
    let body = axum::body::to_bytes(error.into_response().into_body(), 64 * 1024)
        .await
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .unwrap_or_default();
    serde_json::json!({ "type": "error", "errorText": body })
}

/// [`ask`], with the answer written as the model writes it (DNK-119): the body is the AI SDK's UI
/// message stream (server-sent events), which `useChat` reads. It sends the kept question as a
/// `data-question` part, a reasoning model's thinking as `reasoning-delta` parts while it thinks
/// (shown, never kept), the answer's text as `text-delta` parts (a model that starts again ends
/// the text and starts a new one, after a `data-restart` part), then the exchange as a
/// `data-exchange` part, exactly what the JSON route returns. A problem found before the model is
/// asked is the JSON route's error and status; one after is an `error` part. Closing the
/// connection stops the model; the question stays, as when the model does not answer.
#[utoipa::path(
    post,
    path = "/projects/{project_id}/conversation/stream",
    tag = "proposals",
    params(("project_id" = Uuid, Path)),
    request_body = ConversationQuestion,
    responses(
        (status = 200, description = "The AI SDK UI message stream (text/event-stream): start, data-question, a reasoning model's thinking as reasoning-start, reasoning-delta… and reasoning-end, text-start, text-delta…, text-end, data-exchange (a ConversationExchange), finish, then [DONE]; or an error part whose errorText is an error body", content_type = "text/event-stream", body = String),
        (status = 400, description = "An empty or long question, an invalid key, more than 10 documents (INVALID_REQUEST)", body = ErrorBody),
        (status = 403, description = "Authoring is off (MODULE_NOT_LICENSED, MODULE_OFF)", body = ErrorBody),
        (status = 404, description = "A document is not in the library (DOCUMENT_NOT_FOUND)", body = ErrorBody),
    )
)]
pub async fn ask_stream(
    State(state): State<AppState>,
    ProjectAccess(access): ProjectAccess,
    ApiJson(req): ApiJson<ConversationQuestion>,
) -> Result<axum::response::Response, ApiError> {
    use axum::response::sse::{Event, KeepAlive, Sse};
    use axum::response::IntoResponse;
    use conversation::Written;
    use serde_json::json;

    let asked = prepare(&state, &access, &req).await?;
    let emails = emails(&state, [asked.question.author]).await?;
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<Event>();
    let message_id = Uuid::new_v4();
    let _ = tx.send(event(json!({ "type": "start", "messageId": message_id })));
    let question = message(&emails, asked.question.clone());
    let _ = tx.send(event(json!({ "type": "data-question", "data": question })));
    tokio::spawn(async move {
        let mut part = 0u32;
        let mut text_id = format!("{message_id}-{part}");
        // The model's thinking, as a reasoning part ended when the answer starts: shown while it
        // comes, never kept. Its text part starts with the first words of the answer.
        let mut thinking: Option<String> = None;
        let mut thought = 0u32;
        let mut writing = false;
        let answered = {
            let sender = tx.clone();
            let end_thinking = |thinking: &mut Option<String>| {
                if let Some(id) = thinking.take() {
                    let _ = sender.send(event(json!({ "type": "reasoning-end", "id": id })));
                }
            };
            let mut on = |written: Written<'_>| match written {
                Written::Thinking(delta) => {
                    let id = thinking.get_or_insert_with(|| {
                        thought += 1;
                        let id = format!("{message_id}-thinking-{thought}");
                        let _ = sender.send(event(json!({ "type": "reasoning-start", "id": id })));
                        id
                    });
                    let _ = sender.send(event(
                        json!({ "type": "reasoning-delta", "id": id, "delta": delta }),
                    ));
                }
                Written::Text(delta) => {
                    end_thinking(&mut thinking);
                    if !writing {
                        writing = true;
                        let _ = sender.send(event(json!({ "type": "text-start", "id": text_id })));
                    }
                    let _ = sender.send(event(
                        json!({ "type": "text-delta", "id": text_id, "delta": delta }),
                    ));
                }
                Written::Restart => {
                    end_thinking(&mut thinking);
                    if writing {
                        writing = false;
                        let _ = sender.send(event(json!({ "type": "text-end", "id": text_id })));
                    }
                    let _ = sender.send(event(
                        json!({ "type": "data-restart", "data": {}, "transient": true }),
                    ));
                    part += 1;
                    text_id = format!("{message_id}-{part}");
                }
            };
            let asking = conversation::ask_streaming(
                &asked.client,
                &asked.key,
                asked.graph.as_ref(),
                &asked.sources,
                &asked.history,
                &asked.question.text,
                &mut on,
            );
            tokio::select! {
                answered = asking => Some(answered),
                () = tx.closed() => None,
            }
        };
        let text_id = format!("{message_id}-{part}");
        let Some(answered) = answered else {
            tracing::info!("the reader left; the assistant was stopped");
            return;
        };
        if let Some(id) = thinking {
            let _ = tx.send(event(json!({ "type": "reasoning-end", "id": id })));
        }
        if writing {
            let _ = tx.send(event(json!({ "type": "text-end", "id": text_id })));
        }
        let done = match answered {
            Ok((reply, _, _)) => finish(&state, &access, asked, reply).await,
            Err(err) => Err(err.into()),
        };
        match done {
            Ok(exchange) => {
                let _ = tx.send(event(json!({ "type": "data-exchange", "data": exchange })));
                let _ = tx.send(event(json!({ "type": "finish" })));
            }
            Err(err) => {
                let _ = tx.send(event(error_part(err).await));
            }
        }
        let _ = tx.send(Event::default().data("[DONE]"));
    });
    let stream = futures_util::stream::unfold(rx, |mut rx| async move {
        rx.recv()
            .await
            .map(|event| (Ok::<_, std::convert::Infallible>(event), rx))
    });
    let mut response = Sse::new(stream)
        .keep_alive(KeepAlive::default())
        .into_response();
    let headers = response.headers_mut();
    headers.insert(UI_STREAM_HEADER, axum::http::HeaderValue::from_static("v1"));
    headers.insert(
        axum::http::header::CACHE_CONTROL,
        axum::http::HeaderValue::from_static("no-cache"),
    );
    // Proxies such as nginx would hold the answer until it is whole.
    headers.insert(
        "x-accel-buffering",
        axum::http::HeaderValue::from_static("no"),
    );
    Ok(response)
}
