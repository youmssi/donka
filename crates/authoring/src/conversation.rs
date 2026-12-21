//! A conversation per decision with the assistant (DNK-112): it explains the rules, forms and
//! mappings from the graph and the documents, with sources, and turns a request to change
//! something into a proposal (DNK-111), never a direct edit.
//!
//! Messages are kept per decision key with who asked; any member reads them; every question is
//! audited with the documents sent to the model. The text is sealed, since it quotes the documents.

use crate::proposal::Source;
use crate::proposals::DocumentRef;
use chrono::{DateTime, Utc};
use donka_audit::{Action, Event};
use donka_db::PgPool;
use donka_model::{Client, JsonRequest, ModelError, Tokens};
use donka_project::{Access, ProjectError};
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

/// One message of a conversation.
#[derive(Debug, Clone)]
pub struct ChatMessage {
    pub id: Uuid,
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
    let answer = model
        .ask_json(&JsonRequest {
            system: SYSTEM,
            prompt: &text,
            schema: &schema,
            name: "reply",
            attempts: 2,
        })
        .await?;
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

#[derive(sqlx::FromRow)]
struct Row {
    id: Uuid,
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

    /// A decision's conversation, oldest first (any member).
    pub async fn list(
        &self,
        access: &Access,
        decision_key: &str,
    ) -> Result<Vec<ChatMessage>, ConversationError> {
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT id, decision_key, role, author_id, proposal_id, created_at, key_id, nonce, payload \
             FROM authoring_messages WHERE project_id = $1 AND decision_key = $2 \
             ORDER BY position",
        )
        .bind(access.project_id())
        .bind(decision_key)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(|row| self.open(row)).collect()
    }

    /// Keeps a question, audited with the documents sent with it to `model` (any member).
    pub async fn question(
        &self,
        access: &Access,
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
                "decisionKey": decision_key,
                "documents": documents,
                "model": model,
            })),
        )
        .await?;
        tx.commit().await?;
        Ok(message)
    }

    /// Keeps the assistant's answer to a question.
    pub async fn answer(
        &self,
        access: &Access,
        decision_key: &str,
        reply: &Reply,
        headings: std::collections::BTreeMap<String, String>,
        proposal_id: Option<Uuid>,
    ) -> Result<ChatMessage, ConversationError> {
        let message = ChatMessage {
            id: Uuid::new_v4(),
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
            "INSERT INTO authoring_messages (id, project_id, decision_key, role, author_id, \
             proposal_id, created_at, key_id, nonce, payload) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(message.id)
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
#[allow(clippy::unwrap_used)] // tests fail loudly on purpose
mod tests {
    use super::*;
    use crate::split::Section;

    fn source(index: u32, heading: &str, text: &str) -> Source {
        Source {
            document: "policy.md".into(),
            section: Section {
                index,
                heading: Some(heading.into()),
                page: None,
                text: text.into(),
            },
        }
    }

    fn said(role: Role, text: &str) -> ChatMessage {
        ChatMessage {
            id: Uuid::new_v4(),
            decision_key: "credit/loan".into(),
            role,
            author: None,
            created_at: Utc::now(),
            text: text.into(),
            sources: Vec::new(),
            documents: Vec::new(),
            headings: Default::default(),
            proposal_id: None,
        }
    }

    #[test]
    fn only_the_nodes_and_sections_given_are_kept_as_sources() {
        let graph = json!({ "nodes": [{ "name": "Eligibility" }, { "name": "Answer" }] });
        let sources = [source(4, "Eligibility", "21 to 65")];
        let kept = known_sources(
            &[
                "policy.md#4".into(),
                "node:Eligibility".into(),
                "policy.md#99".into(),
                "node:Nowhere".into(),
                "policy.md#4".into(),
            ],
            Some(&graph),
            &sources,
        );
        assert_eq!(kept, ["policy.md#4", "node:Eligibility"]);
        assert!(known_sources(&["node:Eligibility".into()], None, &[]).is_empty());
    }

    #[test]
    fn the_prompt_holds_the_graph_the_sections_the_conversation_and_the_question() {
        let graph = json!({ "nodes": [{ "name": "Eligibility" }] });
        let history = [
            said(Role::Person, "Who is eligible?"),
            said(Role::Assistant, "21 to 65."),
        ];
        let text = prompt(
            "credit/loan",
            Some(&graph),
            &[source(4, "Eligibility", "Applicants are 21 to 65.")],
            &history,
            "And the amount?",
        );
        assert!(text.contains("Decision key: credit/loan"));
        assert!(text.contains("\"name\":\"Eligibility\""));
        assert!(text.contains("[policy.md#4] Eligibility\nApplicants are 21 to 65."));
        assert!(text.contains("Person: Who is eligible?\nAssistant: 21 to 65."));
        assert!(text.ends_with("Question: And the amount?\n"));
        assert!(prompt("credit/loan", None, &[], &[], "Why?").contains("does not exist yet"));
    }

    #[test]
    fn long_documents_are_cut_to_the_context() {
        let long = "x".repeat(MAX_CONTEXT_CHARS);
        let text = prompt(
            "credit/loan",
            None,
            &[source(1, "One", "short"), source(2, "Two", &long)],
            &[],
            "Why?",
        );
        assert!(text.contains("[policy.md#1]"));
        assert!(!text.contains("[policy.md#2]"));
    }

    #[test]
    fn replies_are_read_as_answers_or_changes() {
        let reply: Reply = serde_json::from_value(
            json!({ "kind": "change", "text": "I will propose it.", "sources": [], "change": "Raise it" }),
        )
        .unwrap();
        assert_eq!(reply.kind, ReplyKind::Change);
        assert_eq!(reply.change.as_deref(), Some("Raise it"));
        assert!(schema()["properties"]["kind"]["enum"]
            .as_array()
            .unwrap()
            .contains(&json!("answer")));
    }
}
