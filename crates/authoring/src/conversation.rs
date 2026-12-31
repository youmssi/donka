//! A conversation per decision with the assistant (DNK-112): it explains the rules, forms and
//! mappings from the graph and the documents, with sources, and turns a request to change
//! something into a proposal (DNK-111), never a direct edit.
//!
//! Messages are kept per decision key with who asked; any member reads them; every question is
//! audited with the documents sent to the model. The text is sealed, since it quotes the documents.
//! [`ask_streaming`] hands the answer's text over as the model writes it (DNK-119).

use crate::proposal::Source;
use crate::proposals::DocumentRef;
use chrono::{DateTime, Utc};
use donka_audit::{Action, Event};
use donka_db::PgPool;
use donka_model::{
    streamed_field, streamed_thinking, Client, JsonRequest, ModelError, Streamed, Structured,
    Tokens,
};
use donka_project::{authorize_change, Access, ProjectError, Role as ProjectRole};
use donka_shared::cipher::{Cipher, CipherError, Sealed};
use donka_shared::clock::Clock;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::sync::Arc;
use uuid::Uuid;

/// The longest question.
pub const MAX_QUESTION_CHARS: usize = 2000;
/// The longest name a thread carries.
pub const MAX_TITLE_CHARS: usize = 120;
/// How many earlier messages go back to the model with a question.
pub const HISTORY: usize = 10;
/// The most characters of the graph and the documents sent with one question.
pub const MAX_CONTEXT_CHARS: usize = 60_000;

#[derive(Debug, thiserror::Error)]
pub enum ConversationError {
    #[error(transparent)]
    Project(#[from] ProjectError),
    #[error("a question is 1 to {MAX_QUESTION_CHARS} characters")]
    InvalidQuestion,
    #[error("a name is 1 to {MAX_TITLE_CHARS} characters")]
    InvalidTitle,
    #[error("no such conversation in this decision")]
    ThreadNotFound,
    /// Removing would take away what a proposal already in the decision was asked for.
    #[error("a proposal taken into the decision rests on this conversation")]
    ThreadAccepted,
    #[error(transparent)]
    Model(#[from] ModelError),
    #[error("the model's answer could not be read: {0}")]
    Unreadable(String),
    #[error("the conversation could not be sealed or opened")]
    Cipher(#[from] CipherError),
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Person,
    Assistant,
}

/// One thread of a decision's conversation (DNK-126): a decision holds as many as the work needs,
/// each named after its first question, and an owner puts one aside or removes it.
#[derive(Debug, Clone)]
pub struct Thread {
    pub id: Uuid,
    pub decision_key: String,
    /// What it is about, from its first question. `None` where no one named it: the threads the
    /// migration took over, which the interface shows by their date.
    pub title: Option<String>,
    pub created_at: DateTime<Utc>,
    /// Put aside: hidden from the list, kept whole.
    pub archived_at: Option<DateTime<Utc>>,
    /// How many messages it holds, so a list reads without opening a single sealed payload.
    pub messages: i64,
    /// When the last message was kept, `None` while the thread holds none.
    pub last_at: Option<DateTime<Utc>>,
}

/// One message of a conversation.
#[derive(Debug, Clone)]
pub struct ChatMessage {
    pub id: Uuid,
    /// The thread it belongs to.
    pub conversation_id: Uuid,
    pub decision_key: String,
    pub role: Role,
    pub author: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub text: String,
    /// What an answer rests on: `node:<name>` for a node of the graph, `document#section`.
    pub sources: Vec<String>,
    /// The documents a question was asked with.
    pub documents: Vec<DocumentRef>,
    /// The heading of each document section cited.
    pub headings: std::collections::BTreeMap<String, String>,
    pub proposal_id: Option<Uuid>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct Payload {
    text: String,
    #[serde(default)]
    sources: Vec<String>,
    #[serde(default)]
    documents: Vec<DocumentRef>,
    #[serde(default)]
    headings: std::collections::BTreeMap<String, String>,
}

/// What the model answers.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Reply {
    /// `answer` to a question, or `change` when the person asks to change something.
    pub kind: ReplyKind,
    /// The answer, or for a change what will be proposed, in the person's language.
    pub text: String,
    #[serde(default)]
    pub sources: Vec<String>,
    /// For a change: the request to draft, in full.
    #[serde(default)]
    pub change: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReplyKind {
    Answer,
    Change,
}

pub const SYSTEM: &str = "You are the authoring assistant of Donka Studio, a decision engine for \
lenders. You explain one decision: its graph (JDM: input node with the input contract and its form \
hints, decision tables, expressions, connectors that call outside services, output node), the form \
an applicant fills, and the mappings between them, from the graph and the documents you are given. \
Answer in the language of the question, briefly and exactly. Cite what each statement rests on in \
`sources`: `node:<node name>` for a node of the graph, or the document reference given in brackets \
(`name#section`). Never invent a rule, a value or a source; say what the graph and the documents do \
not settle. When the person asks to change the decision (a rule, a field, a threshold, a mapping), \
do not describe the edit as done: answer with kind `change`, `text` saying in one or two sentences \
what will be proposed, and `change` holding the full request to draft. Otherwise answer with kind \
`answer`.";

pub fn schema() -> Value {
    json!({
        "type": "object",
        "required": ["kind", "text", "sources"],
        "additionalProperties": false,
        "properties": {
            "kind": { "type": "string", "enum": ["answer", "change"] },
            "text": { "type": "string", "minLength": 1 },
            "sources": { "type": "array", "items": { "type": "string" } },
            "change": { "type": "string" }
        }
    })
}

/// The prompt for one question: the graph, the documents, the conversation so far, the question.
pub fn prompt(
    decision_key: &str,
    graph: Option<&Value>,
    sources: &[Source],
    history: &[ChatMessage],
    question: &str,
) -> String {
    let mut text = String::new();
    let _ = writeln!(text, "Decision key: {decision_key}");
    match graph {
        Some(graph) => {
            let graph = graph.to_string();
            let cut: String = graph.chars().take(MAX_CONTEXT_CHARS / 2).collect();
            let _ = writeln!(text, "\nThe decision's graph:\n{cut}");
        }
        None => text.push_str("\nThe decision does not exist yet.\n"),
    }
    if !sources.is_empty() {
        text.push_str("\nDocuments:\n");
        let mut used = 0;
        for source in sources {
            let block = format!(
                "\n[{}] {}\n{}\n",
                source.reference(),
                source.section.heading.as_deref().unwrap_or("(no heading)"),
                source.section.text
            );
            if used + block.len() > MAX_CONTEXT_CHARS / 2 {
                break;
            }
            used += block.len();
            text.push_str(&block);
        }
    }
    if !history.is_empty() {
        text.push_str("\nThe conversation so far:\n");
        for message in history {
            let who = match message.role {
                Role::Person => "Person",
                Role::Assistant => "Assistant",
            };
            let _ = writeln!(text, "{who}: {}", message.text);
        }
    }
    let _ = writeln!(text, "\nQuestion: {question}");
    text
}

/// The sources of a reply that name a node of `graph` or a section given; the others are dropped,
/// since the person would follow them to nothing.
pub fn known_sources(
    reply_sources: &[String],
    graph: Option<&Value>,
    sources: &[Source],
) -> Vec<String> {
    let mut known: BTreeSet<String> = sources.iter().map(Source::reference).collect();
    if let Some(nodes) = graph.and_then(|g| g.get("nodes")).and_then(Value::as_array) {
        for node in nodes {
            if let Some(name) = node.get("name").and_then(Value::as_str) {
                known.insert(format!("node:{name}"));
            }
        }
    }
    let mut kept = Vec::new();
    for source in reply_sources {
        if known.contains(source) && !kept.contains(source) {
            kept.push(source.clone());
        }
    }
    kept
}

/// Asks the model one question.
pub async fn ask(
    model: &Client,
    decision_key: &str,
    graph: Option<&Value>,
    sources: &[Source],
    history: &[ChatMessage],
    question: &str,
) -> Result<(Reply, Tokens, String), ConversationError> {
    let schema = schema();
    let text = prompt(decision_key, graph, sources, history, question);
    let answer = model.ask_json(&request(&text, &schema)).await?;
    read_reply(answer, graph, sources, question)
}

/// What [`ask_streaming`] reports while the answer is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Written<'a> {
    /// The text shown so far is not the answer: the model is asked again.
    Restart,
    /// The next words of the answer's text.
    Text(&'a str),
    /// The next words of a reasoning model's thinking before it answers: shown while it thinks,
    /// never kept or checked.
    Thinking(&'a str),
}

/// [`ask`], with the answer's text handed to `on` as the model writes it (DNK-119), so the person
/// reads it while the rest comes. The reply is checked and returned exactly as [`ask`] returns it.
pub async fn ask_streaming(
    model: &Client,
    decision_key: &str,
    graph: Option<&Value>,
    sources: &[Source],
    history: &[ChatMessage],
    question: &str,
    on: &mut (dyn FnMut(Written<'_>) + Send),
) -> Result<(Reply, Tokens, String), ConversationError> {
    let schema = schema();
    let text = prompt(decision_key, graph, sources, history, question);
    let mut written = String::new();
    let mut shown = 0usize;
    // Thinking written in the answer between `<think>` tags, shown so far.
    let mut thought = 0usize;
    let mut adapter = |event: Streamed<'_>| match event {
        Streamed::Restart => {
            written.clear();
            thought = 0;
            if shown > 0 {
                shown = 0;
                on(Written::Restart);
            }
        }
        Streamed::Thinking(piece) => on(Written::Thinking(piece)),
        Streamed::Text(piece) => {
            written.push_str(piece);
            if let Some((thinking, _)) = streamed_thinking(&written) {
                if thinking.len() > thought && thinking.is_char_boundary(thought) {
                    on(Written::Thinking(&thinking[thought..]));
                    thought = thinking.len();
                }
            }
            if let Some(answer) = streamed_field(&written, "text") {
                if answer.len() > shown && answer.is_char_boundary(shown) {
                    on(Written::Text(&answer[shown..]));
                    shown = answer.len();
                }
            }
        }
    };
    let answer = model
        .ask_json_streaming(&request(&text, &schema), &mut adapter)
        .await?;
    read_reply(answer, graph, sources, question)
}

fn request<'a>(prompt: &'a str, schema: &'a Value) -> JsonRequest<'a> {
    JsonRequest {
        system: SYSTEM,
        prompt,
        schema,
        name: "reply",
        attempts: 2,
    }
}

fn read_reply(
    answer: Structured,
    graph: Option<&Value>,
    sources: &[Source],
    question: &str,
) -> Result<(Reply, Tokens, String), ConversationError> {
    let mut reply: Reply = serde_json::from_value(answer.value)
        .map_err(|err| ConversationError::Unreadable(err.to_string()))?;
    reply.sources = known_sources(&reply.sources, graph, sources);
    if reply.kind == ReplyKind::Change
        && reply.change.as_deref().is_none_or(|c| c.trim().is_empty())
    {
        reply.change = Some(question.to_owned());
    }
    Ok((reply, answer.tokens, answer.model))
}

/// Names a thread after its first question: one line, cut at a word to [`MAX_TITLE_CHARS`] with an
/// ellipsis, so a long question does not become a long name.
fn name_from(question: &str) -> String {
    let line: String = question.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= MAX_TITLE_CHARS {
        return line;
    }
    // One character is left for the ellipsis.
    let room = MAX_TITLE_CHARS - 1;
    let cut: String = line.chars().take(room).collect();
    let kept = match cut.rsplit_once(' ') {
        // A last word of its own is kept whole only when enough of the name is left without it.
        Some((start, _)) if start.chars().count() >= room / 2 => start,
        _ => cut.trim_end(),
    };
    format!("{kept}…")
}

#[derive(sqlx::FromRow)]
struct ThreadRow {
    id: Uuid,
    decision_key: String,
    title: Option<String>,
    created_at: DateTime<Utc>,
    archived_at: Option<DateTime<Utc>>,
    messages: i64,
    last_at: Option<DateTime<Utc>>,
}

impl From<ThreadRow> for Thread {
    fn from(row: ThreadRow) -> Self {
        Self {
            id: row.id,
            decision_key: row.decision_key,
            title: row.title,
            created_at: row.created_at,
            archived_at: row.archived_at,
            messages: row.messages,
            last_at: row.last_at,
        }
    }
}

#[derive(sqlx::FromRow)]
struct Row {
    id: Uuid,
    conversation_id: Uuid,
    decision_key: String,
    role: String,
    author_id: Option<Uuid>,
    proposal_id: Option<Uuid>,
    created_at: DateTime<Utc>,
    key_id: String,
    nonce: Vec<u8>,
    payload: Vec<u8>,
}

#[derive(Clone)]
pub struct Conversations {
    pool: PgPool,
    clock: Arc<dyn Clock>,
    cipher: Arc<Cipher>,
}

impl Conversations {
    pub fn new(pool: PgPool, clock: Arc<dyn Clock>, cipher: Arc<Cipher>) -> Self {
        Self {
            pool,
            clock,
            cipher,
        }
    }

    /// A thread's messages, oldest first (any member).
    pub async fn list(
        &self,
        access: &Access,
        thread: Uuid,
    ) -> Result<Vec<ChatMessage>, ConversationError> {
        // The thread is read first, so a thread of another project answers "no such conversation"
        // rather than an empty conversation.
        self.thread(access, thread).await?;
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT id, conversation_id, decision_key, role, author_id, proposal_id, created_at, \
             key_id, nonce, payload \
             FROM authoring_messages WHERE project_id = $1 AND conversation_id = $2 \
             ORDER BY position",
        )
        .bind(access.project_id())
        .bind(thread)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(|row| self.open(row)).collect()
    }

    /// A decision's threads, the last one worked in first; the ones put aside come after, unless
    /// `archived` is false, which leaves them out (any member).
    pub async fn threads(
        &self,
        access: &Access,
        decision_key: &str,
        archived: bool,
    ) -> Result<Vec<Thread>, ConversationError> {
        let rows: Vec<ThreadRow> = sqlx::query_as(
            "SELECT c.id, c.decision_key, c.title, c.created_at, c.archived_at, \
             count(m.id) AS messages, max(m.created_at) AS last_at \
             FROM authoring_conversations AS c \
             LEFT JOIN authoring_messages AS m ON m.conversation_id = c.id \
             WHERE c.project_id = $1 AND c.decision_key = $2 \
               AND ($3 OR c.archived_at IS NULL) \
             GROUP BY c.id \
             ORDER BY c.archived_at IS NOT NULL, \
                      coalesce(max(m.created_at), c.created_at) DESC",
        )
        .bind(access.project_id())
        .bind(decision_key)
        .bind(archived)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(Thread::from).collect())
    }

    /// One thread of this project (any member).
    pub async fn thread(&self, access: &Access, id: Uuid) -> Result<Thread, ConversationError> {
        let row: Option<ThreadRow> = sqlx::query_as(
            "SELECT c.id, c.decision_key, c.title, c.created_at, c.archived_at, \
             count(m.id) AS messages, max(m.created_at) AS last_at \
             FROM authoring_conversations AS c \
             LEFT JOIN authoring_messages AS m ON m.conversation_id = c.id \
             WHERE c.project_id = $1 AND c.id = $2 \
             GROUP BY c.id",
        )
        .bind(access.project_id())
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        row.map(Thread::from)
            .ok_or(ConversationError::ThreadNotFound)
    }

    /// The thread of a decision last worked in, leaving out the ones put aside; `None` where the
    /// decision has none yet. It is what a question with no thread of its own goes to, so the
    /// interface keeps working while it learns about threads.
    pub async fn latest(
        &self,
        access: &Access,
        decision_key: &str,
    ) -> Result<Option<Thread>, ConversationError> {
        Ok(self
            .threads(access, decision_key, false)
            .await?
            .into_iter()
            .next())
    }

    /// The thread a question goes to: the one named, the last one worked in, or a new one.
    pub async fn for_question(
        &self,
        access: &Access,
        decision_key: &str,
        thread: Option<Uuid>,
    ) -> Result<Thread, ConversationError> {
        match thread {
            Some(id) => {
                let found = self.thread(access, id).await?;
                if found.decision_key != decision_key {
                    return Err(ConversationError::ThreadNotFound);
                }
                Ok(found)
            }
            None => match self.latest(access, decision_key).await? {
                Some(found) => Ok(found),
                None => self.start(access, decision_key, None).await,
            },
        }
    }

    /// Starts a thread on a decision (any member). A name is optional: the first question names
    /// the thread that has none.
    pub async fn start(
        &self,
        access: &Access,
        decision_key: &str,
        title: Option<&str>,
    ) -> Result<Thread, ConversationError> {
        let title = title.map(str::trim).filter(|name| !name.is_empty());
        if title.is_some_and(|name| name.chars().count() > MAX_TITLE_CHARS) {
            return Err(ConversationError::InvalidTitle);
        }
        let thread = Thread {
            id: Uuid::new_v4(),
            decision_key: decision_key.to_owned(),
            title: title.map(str::to_owned),
            created_at: self.clock.now(),
            archived_at: None,
            messages: 0,
            last_at: None,
        };
        let mut tx = self.pool.begin().await?;
        authorize_change(&mut tx, access, ProjectRole::Viewer).await?;
        sqlx::query(
            "INSERT INTO authoring_conversations \
             (id, project_id, decision_key, title, created_at, archived_at) \
             VALUES ($1, $2, $3, $4, $5, NULL)",
        )
        .bind(thread.id)
        .bind(access.project_id())
        .bind(decision_key)
        .bind(thread.title.as_deref())
        .bind(thread.created_at)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(thread)
    }

    /// Renames a thread (editors and owners).
    pub async fn rename(
        &self,
        access: &Access,
        id: Uuid,
        title: &str,
    ) -> Result<Thread, ConversationError> {
        let title = title.trim();
        if title.is_empty() || title.chars().count() > MAX_TITLE_CHARS {
            return Err(ConversationError::InvalidTitle);
        }
        let mut tx = self.pool.begin().await?;
        authorize_change(&mut tx, access, ProjectRole::Editor).await?;
        let done = sqlx::query(
            "UPDATE authoring_conversations SET title = $3 WHERE project_id = $1 AND id = $2",
        )
        .bind(access.project_id())
        .bind(id)
        .bind(title)
        .execute(&mut *tx)
        .await?;
        if done.rows_affected() == 0 {
            return Err(ConversationError::ThreadNotFound);
        }
        tx.commit().await?;
        self.thread(access, id).await
    }

    /// Puts a thread aside, or brings it back (editors and owners). Nothing is destroyed: the
    /// thread leaves the list and keeps every message.
    pub async fn archive(
        &self,
        access: &Access,
        id: Uuid,
        aside: bool,
    ) -> Result<Thread, ConversationError> {
        let when = aside.then(|| self.clock.now());
        let mut tx = self.pool.begin().await?;
        authorize_change(&mut tx, access, ProjectRole::Editor).await?;
        let done = sqlx::query(
            "UPDATE authoring_conversations SET archived_at = $3 WHERE project_id = $1 AND id = $2",
        )
        .bind(access.project_id())
        .bind(id)
        .bind(when)
        .execute(&mut *tx)
        .await?;
        if done.rows_affected() == 0 {
            return Err(ConversationError::ThreadNotFound);
        }
        tx.commit().await?;
        self.thread(access, id).await
    }

    /// Removes a thread and its messages for good (owners), audited. It is refused while a
    /// proposal the thread asked for sits in the decision: removing it would take away the
    /// question that proposal answers, which the audit is there to keep.
    pub async fn remove(&self, access: &Access, id: Uuid) -> Result<(), ConversationError> {
        let thread = self.thread(access, id).await?;
        let mut tx = self.pool.begin().await?;
        authorize_change(&mut tx, access, ProjectRole::Owner).await?;
        // Read under the same transaction as the delete, so a proposal accepted meanwhile cannot
        // slip past this check.
        let accepted: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM authoring_messages AS m \
             JOIN authoring_proposals AS p ON p.id = m.proposal_id \
             WHERE m.conversation_id = $1 AND p.status = 'accepted'",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        if accepted > 0 {
            return Err(ConversationError::ThreadAccepted);
        }
        // The messages go with it: `conversation_id` cascades.
        sqlx::query("DELETE FROM authoring_conversations WHERE project_id = $1 AND id = $2")
            .bind(access.project_id())
            .bind(id)
            .execute(&mut *tx)
            .await?;
        donka_audit::record(
            &mut tx,
            Event::new(
                self.clock.now(),
                Some(access.user_id()),
                Action::ConversationRemoved,
            )
            .in_project(access.project_id())
            .with_details(json!({
                "conversationId": id,
                "decisionKey": thread.decision_key,
                "messages": thread.messages,
            })),
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Keeps a question in a thread, audited with the documents sent with it to `model` (any
    /// member). A thread no one named takes its name from this question, cut to fit.
    pub async fn question(
        &self,
        access: &Access,
        thread: Uuid,
        decision_key: &str,
        text: &str,
        documents: &[DocumentRef],
        model: &str,
    ) -> Result<ChatMessage, ConversationError> {
        let text = text.trim();
        if text.is_empty() || text.chars().count() > MAX_QUESTION_CHARS {
            return Err(ConversationError::InvalidQuestion);
        }
        let message = ChatMessage {
            id: Uuid::new_v4(),
            conversation_id: thread,
            decision_key: decision_key.to_owned(),
            role: Role::Person,
            author: Some(access.user_id()),
            created_at: self.clock.now(),
            text: text.to_owned(),
            sources: Vec::new(),
            documents: documents.to_vec(),
            headings: Default::default(),
            proposal_id: None,
        };
        let mut tx = self.pool.begin().await?;
        self.insert(&mut tx, access, &message).await?;
        // A thread no one named is named by its first question, so the list reads without opening
        // a sealed payload. Only the first question names it: later ones leave the name alone.
        sqlx::query(
            "UPDATE authoring_conversations SET title = $3 \
             WHERE project_id = $1 AND id = $2 AND title IS NULL",
        )
        .bind(access.project_id())
        .bind(thread)
        .bind(name_from(text))
        .execute(&mut *tx)
        .await?;
        donka_audit::record(
            &mut tx,
            Event::new(
                message.created_at,
                Some(access.user_id()),
                Action::ConversationAsked,
            )
            .in_project(access.project_id())
            .with_details(json!({
                "messageId": message.id,
                "conversationId": thread,
                "decisionKey": decision_key,
                "documents": documents,
                "model": model,
            })),
        )
        .await?;
        tx.commit().await?;
        Ok(message)
    }

    /// Keeps the assistant's answer to a question, in the same thread.
    pub async fn answer(
        &self,
        access: &Access,
        thread: Uuid,
        decision_key: &str,
        reply: &Reply,
        headings: std::collections::BTreeMap<String, String>,
        proposal_id: Option<Uuid>,
    ) -> Result<ChatMessage, ConversationError> {
        let message = ChatMessage {
            id: Uuid::new_v4(),
            conversation_id: thread,
            decision_key: decision_key.to_owned(),
            role: Role::Assistant,
            author: None,
            created_at: self.clock.now(),
            text: reply.text.clone(),
            sources: reply.sources.clone(),
            documents: Vec::new(),
            headings: headings
                .into_iter()
                .filter(|(reference, _)| reply.sources.contains(reference))
                .collect(),
            proposal_id,
        };
        let mut tx = self.pool.begin().await?;
        self.insert(&mut tx, access, &message).await?;
        tx.commit().await?;
        Ok(message)
    }

    async fn insert(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        access: &Access,
        message: &ChatMessage,
    ) -> Result<(), ConversationError> {
        let payload = serde_json::to_vec(&Payload {
            text: message.text.clone(),
            sources: message.sources.clone(),
            documents: message.documents.clone(),
            headings: message.headings.clone(),
        })
        .map_err(|_| CipherError::Corrupt)?;
        let sealed = self.cipher.seal(message.id, &payload)?;
        sqlx::query(
            "INSERT INTO authoring_messages (id, conversation_id, project_id, decision_key, role, \
             author_id, proposal_id, created_at, key_id, nonce, payload) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
        )
        .bind(message.id)
        .bind(message.conversation_id)
        .bind(access.project_id())
        .bind(&message.decision_key)
        .bind(match message.role {
            Role::Person => "person",
            Role::Assistant => "assistant",
        })
        .bind(message.author)
        .bind(message.proposal_id)
        .bind(message.created_at)
        .bind(&sealed.key_id)
        .bind(&sealed.nonce)
        .bind(&sealed.ciphertext)
        .execute(&mut **tx)
        .await?;
        Ok(())
    }

    fn open(&self, row: Row) -> Result<ChatMessage, ConversationError> {
        let plaintext = self.cipher.open(
            row.id,
            &Sealed {
                key_id: row.key_id,
                nonce: row.nonce,
                ciphertext: row.payload,
            },
        )?;
        let payload: Payload =
            serde_json::from_slice(&plaintext).map_err(|_| CipherError::Corrupt)?;
        Ok(ChatMessage {
            id: row.id,
            conversation_id: row.conversation_id,
            decision_key: row.decision_key,
            role: if row.role == "assistant" {
                Role::Assistant
            } else {
                Role::Person
            },
            author: row.author_id,
            created_at: row.created_at,
            text: payload.text,
            sources: payload.sources,
            documents: payload.documents,
            headings: payload.headings,
            proposal_id: row.proposal_id,
        })
    }
}

#[cfg(test)]
#[path = "conversation/tests.rs"]
mod tests;
