#![allow(clippy::unwrap_used)] // tests fail loudly on purpose

//! Proposals with recorded model answers (DNK-111, DNK-113): a fake endpoint answers what a model
//! answered, in Ollama's OpenAI-compatible shape.

use super::*;
use axum::extract::State;
use axum::routing::post;
use axum::{Json, Router};
use donka_engine::ZenRuntime;
use donka_model::{Protocol, Settings};
use std::sync::{Arc, Mutex};

pub(crate) const GOOD: &str = include_str!("../../tests/recorded/credit-good.json");
pub(crate) const WRONG_AGE: &str = include_str!("../../tests/recorded/credit-wrong-age.json");
pub(crate) const BROKEN: &str = include_str!("../../tests/recorded/credit-broken.json");

#[derive(Clone)]
struct Endpoint {
    answers: Arc<Vec<String>>,
    seen: Arc<Mutex<Vec<Value>>>,
}

async fn answer(State(endpoint): State<Endpoint>, Json(body): Json<Value>) -> Json<Value> {
    let index = {
        let mut seen = endpoint.seen.lock().unwrap();
        seen.push(body);
        seen.len() - 1
    };
    let text = &endpoint.answers[index.min(endpoint.answers.len() - 1)];
    Json(json!({
        "model": "qwen3:8b",
        "choices": [{ "index": 0, "message": { "role": "assistant", "content": text }, "finish_reason": "stop" }],
        "usage": { "prompt_tokens": 1000, "completion_tokens": 200 }
    }))
}

/// A model that answers `answers` in turn, the last one again once they run out.
pub(crate) async fn model(answers: &[&str]) -> (Client, Arc<Mutex<Vec<Value>>>) {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let app = Router::new()
        .route("/v1/chat/completions", post(answer))
        .with_state(Endpoint {
            answers: Arc::new(answers.iter().map(|a| (*a).to_owned()).collect()),
            seen: seen.clone(),
        });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let client = Client::new(Settings {
        url: format!("http://{address}/v1/chat/completions"),
        api_key: "ollama".into(),
        protocol: Protocol::OpenAi,
        model: "qwen3:8b".into(),
        timeout: Duration::from_secs(10),
        fallbacks: false,
    })
    .unwrap();
    (client, seen)
}

pub(crate) fn credit() -> (crate::eval::Case, Vec<Source>) {
    let mut cases = crate::eval::built_in();
    let index = cases
        .iter()
        .position(|(name, _, _)| name == "credit")
        .unwrap();
    let (_, case, sources) = cases.swap_remove(index);
    (case, sources)
}

fn ask() -> Ask {
    Ask {
        agreed: None,
        request: "Create the salary loan eligibility decision from the policy.".into(),
        decision_key: "credit/salary-loan".into(),
        current: None,
    }
}

#[test]
fn the_policy_sections_are_numbered_as_the_case_cites_them() {
    let (_, sources) = credit();
    let headings: Vec<(String, Option<String>)> = sources
        .iter()
        .map(|s| (s.reference(), s.section.heading.clone()))
        .collect();
    assert!(
        headings.contains(&("policy.md#4".into(), Some("Eligibility".into()))),
        "{headings:?}"
    );
    assert!(headings.contains(&("policy.md#6".into(), Some("Civil servants".into()))));
}

#[test]
fn the_prompt_carries_each_section_under_its_reference_and_the_failures() {
    let (_, sources) = credit();
    let text = prompt(&ask(), &sources, &["Scenario \"Too young\" fails".into()]);
    assert!(text.contains("[policy.md#4] Eligibility"));
    assert!(text.contains("at least 21"));
    assert!(text.contains("Decision key: credit/salary-loan"));
    assert!(text.contains("failed these checks"));
    assert!(text.contains("- Scenario \"Too young\" fails"));
}

#[tokio::test]
async fn a_proposal_that_passes_its_checks_is_kept_at_the_first_attempt() {
    let (client, seen) = model(&[GOOD]).await;
    let (_, sources) = credit();
    let drafted = draft(&client, &ZenRuntime::new(1), &ask(), &sources, 3)
        .await
        .unwrap();
    assert_eq!(drafted.attempts, 1);
    assert!(drafted.checks.passed(), "{:?}", drafted.checks);
    assert!(drafted.first_checks.passed());
    assert_eq!(drafted.checks.scenarios.len(), 2);
    // The labels change cites nothing: shown as the model's assumption.
    assert_eq!(drafted.checks.assumptions, ["Labels in English and French"]);
    assert_eq!(drafted.proposal.questions.len(), 2);
    assert_eq!(
        drafted.tokens,
        Tokens {
            input: 1000,
            output: 200
        }
    );
    let body = seen.lock().unwrap()[0].clone();
    assert_eq!(body["response_format"]["json_schema"]["name"], "proposal");
    assert!(body["messages"][0]["content"]
        .as_str()
        .unwrap()
        .contains("JDM"));
}

#[tokio::test]
async fn failures_go_back_to_the_model_until_the_proposal_passes() {
    let (client, seen) = model(&[WRONG_AGE, GOOD]).await;
    let (_, sources) = credit();
    let drafted = draft(&client, &ZenRuntime::new(1), &ask(), &sources, 3)
        .await
        .unwrap();
    assert_eq!(drafted.attempts, 2);
    assert!(!drafted.first_checks.passed());
    assert_eq!(drafted.first_checks.unknown_sources, ["policy.md#99"]);
    assert!(drafted.checks.passed());
    let second = seen.lock().unwrap()[1].clone();
    let prompt = second["messages"][1]["content"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(
        prompt.contains(
            "Scenario \"Too young\" fails: decision: expected \"decline\", got \"approve\""
        ),
        "{prompt}"
    );
    assert!(prompt.contains("policy.md#99 is not a section you were given"));
}

#[tokio::test]
async fn what_still_fails_after_the_last_attempt_is_returned_as_failed() {
    let (client, seen) = model(&[BROKEN]).await;
    let (_, sources) = credit();
    let drafted = draft(&client, &ZenRuntime::new(1), &ask(), &sources, 2)
        .await
        .unwrap();
    assert_eq!(drafted.attempts, 2);
    assert!(drafted.checks.graph.is_some());
    assert!(!drafted.checks.passed());
    assert_eq!(seen.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn nothing_is_asked_without_a_section_to_draft_from() {
    let (client, seen) = model(&[GOOD]).await;
    let refused = draft(&client, &ZenRuntime::new(1), &ask(), &[], 3).await;
    assert!(matches!(refused, Err(ProposalError::NoSources)));
    assert!(seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_agreed_contract_is_drafted_with_and_its_fields_are_checked() {
    let (_, sources) = credit();
    let good: Proposal = serde_json::from_str(GOOD).unwrap();
    let schema: Value = serde_json::from_str(
        good.graph["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["type"] == "inputNode")
            .unwrap()["content"]["schema"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    let rule = crate::reading::SectionRule {
        condition: "the applicant is under 21".into(),
        action: "decline".into(),
        source: "policy.md#4".into(),
    };
    let same = crate::reading::Agreed {
        contract: schema.clone(),
        rules: vec![rule.clone()],
    };
    let mut asked = ask();
    asked.agreed = Some(same.clone());
    let text = prompt(&asked, &sources, &[]);
    assert!(text.contains("The input contract an editor agreed"));
    assert!(text.contains("- [policy.md#4] When the applicant is under 21: decline"));
    let checks = check(
        &ZenRuntime::new(1),
        "credit/salary-loan",
        &good,
        &sources,
        Some(&same),
    )
    .await;
    assert!(checks.passed(), "{checks:?}");

    // A contract that leaves out an agreed field goes back to the model.
    let mut wider = schema;
    wider["properties"]["applicant"]["properties"]["nationality"] = json!({ "type": "string" });
    let more = crate::reading::Agreed {
        contract: wider,
        rules: vec![rule],
    };
    let checks = check(
        &ZenRuntime::new(1),
        "credit/salary-loan",
        &good,
        &sources,
        Some(&more),
    )
    .await;
    let problem = checks.graph.unwrap();
    assert!(problem.contains("applicant.nationality"), "{problem}");
}
