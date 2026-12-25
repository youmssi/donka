#![allow(clippy::unwrap_used)] // tests fail loudly on purpose

use super::*;
use crate::proposal::tests::{credit, model, GOOD, WRONG_AGE};
use donka_engine::ZenRuntime;

fn rule(source: &str, condition: &str, action: &str) -> SectionRule {
    SectionRule {
        condition: condition.into(),
        action: action.into(),
        source: source.into(),
    }
}

/// The credit policy as a reading would find it: rules in sections 4 and 5, none elsewhere.
fn credit_reading(sources: &[Source]) -> Vec<SectionRead> {
    sources
        .iter()
        .map(|s| {
            let reference = s.reference();
            let rules = match s.section.index {
                4 => vec![
                    rule(&reference, "the applicant is under 21", "decline"),
                    rule(
                        &reference,
                        "the monthly income is under 1 500 000 GNF",
                        "decline",
                    ),
                ],
                5 => vec![rule(&reference, "the term is over 36 months", "decline")],
                _ => Vec::new(),
            };
            SectionRead {
                reference,
                heading: s.section.heading.clone(),
                rules,
                data: Vec::new(),
                skipped: false,
                error: None,
            }
        })
        .collect()
}

fn any_contract() -> Value {
    json!({ "type": "object", "properties": {} })
}

#[test]
fn a_name_becomes_a_key_part() {
    assert_eq!(slug("Eligibility"), "eligibility");
    assert_eq!(slug("  Loan limit (GNF) "), "loan-limit-gnf");
    assert_eq!(slug("Éligibilité"), "eligibilite");
    assert_eq!(slug("Niveau d'approbation"), "niveau-d-approbation");
    assert_eq!(slug("—"), "decision");
}

#[test]
fn the_grouping_keeps_each_rule_once_and_numbers_in_range() {
    let answer: GroupAnswer = serde_json::from_value(json!({
        "decisions": [
            { "name": "Eligibility", "rules": [1, 2, 2, 9, 0] },
            { "name": "Limit", "rules": [2, 3] },
            { "name": "Nothing", "rules": [] },
            { "name": "Limit", "rules": [4] }
        ],
        "conflicts": [{ "text": "21 or 18 years", "rules": [1, 7] }],
        "gaps": [{ "text": "  ", "rules": [] }]
    }))
    .unwrap();
    let grouping = tidy(answer, "credit/salary-loan", 5).unwrap();
    let keys: Vec<&str> = grouping.decisions.iter().map(|d| d.key.as_str()).collect();
    assert_eq!(
        keys,
        [
            "credit/salary-loan-eligibility",
            "credit/salary-loan-limit",
            "credit/salary-loan-limit-2"
        ]
    );
    assert_eq!(grouping.decisions[0].rules, [0, 1]);
    assert_eq!(grouping.decisions[1].rules, [2]);
    assert_eq!(grouping.decisions[2].rules, [3]);
    assert_eq!(grouping.unassigned, [4]);
    assert_eq!(grouping.conflicts[0].rules, [0]);
    assert!(grouping.gaps.is_empty());

    // One decision keeps the key asked for.
    let answer: GroupAnswer =
        serde_json::from_value(json!({ "decisions": [{ "name": "Eligibility", "rules": [1] }] }))
            .unwrap();
    assert_eq!(
        tidy(answer, "credit", 1).unwrap().decisions[0].key,
        "credit"
    );
    let none: GroupAnswer = serde_json::from_value(json!({ "decisions": [] })).unwrap();
    assert!(tidy(none, "credit", 1).is_none());
}

#[tokio::test]
async fn an_unusable_grouping_puts_every_rule_in_one_decision_and_says_why() {
    let (client, _) = model(&[r#"{"decisions":[],"conflicts":[],"gaps":[]}"#]).await;
    let rules = vec![rule("policy.md#4", "under 21", "decline"); 3];
    let grouping = group(&client, "The salary loan", "credit", &rules).await;
    assert_eq!(grouping.decisions.len(), 1);
    assert_eq!(grouping.decisions[0].key, "credit");
    assert_eq!(grouping.decisions[0].rules, [0, 1, 2]);
    assert!(grouping.error.unwrap().contains("no decision"));
}

#[tokio::test]
async fn three_drafts_keep_the_one_passing_the_most_scenarios_of_all() {
    let (case, sources) = credit();
    let sections = credit_reading(&sources);
    let rules: Vec<SectionRule> = sections.iter().flat_map(|s| s.rules.clone()).collect();
    let planned = PlannedDecision {
        key: case.decision_key.clone(),
        name: "Eligibility".into(),
        rules: vec![0, 1, 2],
    };
    let (client, seen) = model(&[WRONG_AGE, GOOD, WRONG_AGE]).await;
    let runtime = ZenRuntime::new(1);
    let done = draft(
        &client,
        &runtime,
        &case.request,
        &any_contract(),
        &rules,
        &planned,
        &sources,
        1,
        3,
    )
    .await
    .unwrap();
    assert_eq!(done.scores.len(), 3);
    assert_eq!(done.kept, 1, "{:?}", done.scores);
    assert!(
        done.scores[1].passed > done.scores[0].passed,
        "{:?}",
        done.scores
    );
    assert_eq!(
        done.drafted.proposal.summary,
        serde_json::from_str::<proposal::Proposal>(GOOD)
            .unwrap()
            .summary
    );
    // Three drafts' tokens.
    assert_eq!(done.drafted.tokens.input, 3000);
    // Each was asked from the decision's own rules, its sections only, and for boundary scenarios.
    let asked = seen.lock().unwrap()[0]["messages"][1]["content"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(asked.contains("This decision: Eligibility."));
    assert!(asked.contains("at each rule's boundaries"));
    assert!(asked.contains("[policy.md#4]"));
    assert!(!asked.contains("[policy.md#6]"), "{asked}");
}

#[tokio::test]
async fn one_draft_is_the_default_and_a_failed_decision_says_why() {
    let (case, sources) = credit();
    let sections = credit_reading(&sources);
    let rules: Vec<SectionRule> = sections.iter().flat_map(|s| s.rules.clone()).collect();
    let planned = PlannedDecision {
        key: case.decision_key.clone(),
        name: "Eligibility".into(),
        rules: vec![0],
    };
    let (client, seen) = model(&[GOOD]).await;
    let runtime = ZenRuntime::new(1);
    let done = draft(
        &client,
        &runtime,
        "r",
        &any_contract(),
        &rules,
        &planned,
        &sources,
        1,
        0,
    )
    .await
    .unwrap();
    assert_eq!(done.scores.len(), 1);
    assert_eq!(seen.lock().unwrap().len(), 1);

    let (client, _) = model(&["not json at all"]).await;
    let err = draft(
        &client,
        &runtime,
        "r",
        &any_contract(),
        &rules,
        &planned,
        &sources,
        1,
        2,
    )
    .await
    .unwrap_err();
    assert!(!err.to_string().is_empty());
}

#[tokio::test]
async fn a_plan_groups_drafts_and_reports_the_coverage() {
    let (case, sources) = credit();
    let sections = credit_reading(&sources);
    let grouping = r#"{"decisions":[{"name":"Eligibility","rules":[1,2]},{"name":"Term","rules":[3]}],
        "conflicts":[{"text":"Civil servants may borrow over 48 months, the maximum is 36","rules":[3]}],
        "gaps":[{"text":"Nothing says how self-employed applicants are treated","rules":[]}]}"#;
    let (client, _) = model(&[grouping, GOOD]).await;
    let runtime = ZenRuntime::new(1);
    let mut heard = Vec::new();
    let plan = plan(
        &client,
        &runtime,
        &PlanAsk {
            request: &case.request,
            base_key: &case.decision_key,
            contract: &any_contract(),
            attempts: 1,
            drafts: 1,
        },
        &sections,
        &sources,
        &mut |n, total, outcome| heard.push((n, total, outcome.is_ok())),
    )
    .await;
    assert_eq!(heard, [(1, 2, true), (2, 2, true)]);
    let keys: Vec<&str> = plan.drafts.iter().map(|d| d.planned.key.as_str()).collect();
    assert_eq!(
        keys,
        [
            format!("{}-eligibility", case.decision_key),
            format!("{}-term", case.decision_key)
        ]
    );
    assert!(plan.failed.is_empty());

    let coverage = &plan.coverage;
    // Sections 4 and 5 state rules, and the kept drafts cite both.
    assert_eq!(coverage.with_rules, 2);
    assert_eq!(coverage.covered, 2);
    assert!(coverage.without_rules.contains(&"policy.md#1".to_owned()));
    let four = coverage
        .sections
        .iter()
        .find(|s| s.reference == "policy.md#4")
        .unwrap();
    assert_eq!(four.rules.len(), 2);
    assert_eq!(
        four.rules[0].decision.as_deref(),
        Some(format!("{}-eligibility", case.decision_key).as_str())
    );
    assert!(four.rules[0].cited);
    let kinds: BTreeSet<&str> = coverage.questions.iter().map(|q| q.kind.as_str()).collect();
    assert!(kinds.contains("conflict") && kinds.contains("gap") && kinds.contains("question"));
    let conflict = coverage
        .questions
        .iter()
        .find(|q| q.kind == "conflict")
        .unwrap();
    assert_eq!(conflict.sources, ["policy.md#5"]);
    assert!(plan.tokens.input >= 3000);
}

#[test]
fn table_findings_read_as_sentences() {
    let graph = json!({
        "nodes": [
            { "id": "in", "type": "inputNode", "name": "Request", "position": { "x": 0, "y": 0 }, "content": { "schema": "" } },
            { "id": "t", "type": "decisionTableNode", "name": "Eligibility", "position": { "x": 1, "y": 0 },
              "content": { "hitPolicy": "first", "passThrough": true,
                "inputs": [{ "id": "i1", "name": "Age", "field": "age" }],
                "outputs": [{ "id": "o1", "name": "Decision", "field": "decision" }],
                "rules": [
                    { "_id": "r1", "i1": "< 21", "o1": "\"decline\"" },
                    { "_id": "r2", "i1": "< 18", "o1": "\"decline\"" },
                    { "_id": "r3", "i1": "> 30", "o1": "\"approve\"" }
                ] } },
            { "id": "out", "type": "outputNode", "name": "Answer", "position": { "x": 2, "y": 0 } }
        ],
        "edges": [
            { "id": "e1", "type": "edge", "sourceId": "in", "targetId": "t" },
            { "id": "e2", "type": "edge", "sourceId": "t", "targetId": "out" }
        ]
    });
    let findings: Vec<Finding> = tables::check(&graph).iter().map(Finding::from).collect();
    let kinds: Vec<&str> = findings.iter().map(|f| f.kind.as_str()).collect();
    assert!(kinds.contains(&"overlap"), "{findings:?}");
    assert!(kinds.contains(&"gap"), "{findings:?}");
    let overlap = findings.iter().find(|f| f.kind == "overlap").unwrap();
    assert!(
        overlap.text.starts_with("Eligibility: row 2 never applies"),
        "{}",
        overlap.text
    );
}
