#![allow(clippy::unwrap_used)] // tests fail loudly on purpose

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
        conversation_id: Uuid::new_v4(),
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
