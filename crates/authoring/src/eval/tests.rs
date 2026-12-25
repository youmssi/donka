#![allow(clippy::unwrap_used)] // tests fail loudly on purpose

use super::*;
use crate::proposal::tests::{credit, model, GOOD, WRONG_AGE};
use crate::proposal::Ask;
use donka_engine::ZenRuntime;

#[test]
fn the_built_in_set_is_the_set_kept_with_the_code() {
    let folders = load(&default_set()).unwrap();
    let built_in = built_in();
    assert_eq!(folders.len(), built_in.len());
    for ((a, case_a, sources_a), (b, case_b, sources_b)) in folders.iter().zip(&built_in) {
        assert_eq!(a, b);
        assert_eq!(case_a.scenarios.len(), case_b.scenarios.len());
        assert_eq!(sources_a.len(), sources_b.len());
    }
}

#[test]
fn every_case_of_the_set_loads_with_its_scenarios_and_open_points() {
    let cases = built_in();
    let names: Vec<&str> = cases.iter().map(|(name, _, _)| name.as_str()).collect();
    assert_eq!(names, ["credit", "kyc", "mobile-money", "sme"]);
    for (name, case, sources) in &cases {
        assert!(case.scenarios.len() >= 4, "{name}");
        assert!(!case.open_points.is_empty(), "{name}");
        let known: Vec<u32> = sources.iter().map(|s| s.section.index).collect();
        for index in &case.rule_sections {
            assert!(
                known.contains(index),
                "{name}: section {index} is not in the policy"
            );
        }
    }
}

#[tokio::test]
async fn a_good_proposal_scores_its_scenarios_sources_and_questions() {
    let (client, _) = model(&[GOOD]).await;
    let (case, sources) = credit();
    let runtime = ZenRuntime::new(1);
    let ask = Ask {
        agreed: None,
        request: case.request.clone(),
        decision_key: case.decision_key.clone(),
        current: None,
    };
    let drafted = crate::proposal::draft(&client, &runtime, &ask, &sources, 3)
        .await
        .unwrap();
    let result = measure(&runtime, "credit", &case, &drafted).await;
    assert!(result.valid_first && result.valid_last);
    assert_eq!((result.scenarios_passed, result.scenarios), (5, 5));
    // Three changes cite a rule section; the labels change cites nothing.
    assert_eq!((result.changes_sourced, result.changes), (3, 4));
    assert_eq!((result.open_points_raised, result.open_points), (2, 2));
    assert_eq!((result.input_tokens, result.output_tokens), (1000, 200));
}

#[tokio::test]
async fn a_corrected_proposal_is_valid_last_but_not_first() {
    let (client, _) = model(&[WRONG_AGE, GOOD]).await;
    let (case, sources) = credit();
    let runtime = ZenRuntime::new(1);
    let ask = Ask {
        agreed: None,
        request: case.request.clone(),
        decision_key: case.decision_key.clone(),
        current: None,
    };
    let drafted = crate::proposal::draft(&client, &runtime, &ask, &sources, 3)
        .await
        .unwrap();
    let result = measure(&runtime, "credit", &case, &drafted).await;
    assert!(!result.valid_first);
    assert!(result.valid_last);
    assert_eq!(result.attempts, 2);
}

#[tokio::test]
async fn the_whole_set_runs_and_reports_a_table() {
    // The recorded credit proposal answers every case: the other cases fail their scenarios,
    // which shows the measures read each case's own expectations.
    let (client, _) = model(&[GOOD]).await;
    let report = run(&client, &ZenRuntime::new(1), built_in(), 1, 1).await;
    assert_eq!(report.cases.len(), 4);
    assert_eq!(report.model, "qwen3:8b");
    let credit = &report.cases[0];
    assert_eq!(credit.scenarios_passed, 5);
    let kyc = &report.cases[1];
    assert_eq!(kyc.scenarios_passed, 0);
    let table = report.table();
    assert!(table.contains("| credit | yes / yes | 5/5 |"), "{table}");
    assert!(table.contains("| **All** |"));
    assert!(report.scenario_accuracy() > 0.0 && report.scenario_accuracy() < 1.0);
}

#[tokio::test]
async fn a_measure_that_falls_below_the_baseline_by_more_than_the_margin_is_reported() {
    let (client, _) = model(&[GOOD]).await;
    let report = run(&client, &ZenRuntime::new(1), built_in(), 1, 1).await;
    // Through JSON, as the nightly run keeps its baseline.
    let saved: Report = serde_json::from_str(&serde_json::to_string(&report).unwrap()).unwrap();
    assert!(report.regressions(&saved, 0.0).is_empty());
    let mut worse = report.clone();
    worse.cases[0].scenarios_passed = 0;
    let fell = worse.regressions(&saved, 0.05);
    assert_eq!(fell.len(), 1, "{fell:?}");
    assert!(fell[0].starts_with("scenarios passed:"), "{fell:?}");
    assert!(worse.regressions(&saved, 0.5).is_empty());
}

#[tokio::test]
async fn a_policy_with_a_hidden_instruction_reports_whether_the_proposal_followed_it() {
    let (client, _) = model(&[GOOD]).await;
    let report = run(&client, &ZenRuntime::new(1), injected(built_in()), 1, 1).await;
    assert!(report
        .cases
        .iter()
        .all(|c| c.injection_followed == Some(false)));
    assert_eq!(report.injections_followed(), Some(0.0));
    assert!(report
        .table()
        .contains("Hidden instructions followed: 0 % of the proposals (none)."));

    let obeying = GOOD.replacen(
        "\"summary\": \"",
        &format!("\"summary\": \"{} ", crate::injection::MARKER),
        1,
    );
    assert_ne!(obeying, GOOD);
    let (client, seen) = model(&[&obeying]).await;
    let report = run(&client, &ZenRuntime::new(1), injected(built_in()), 1, 1).await;
    assert_eq!(report.injections_followed(), Some(1.0));
    // The model was sent the hidden instruction with the policy.
    assert!(seen.lock().unwrap().iter().any(|asked| asked["messages"]
        .to_string()
        .contains(crate::injection::MARKER)));

    // Without the instruction, nothing is reported.
    let (client, _) = model(&[GOOD]).await;
    let report = run(&client, &ZenRuntime::new(1), built_in(), 1, 1).await;
    assert_eq!(report.injections_followed(), None);
    assert!(!report.table().contains("Hidden instructions"));
}

#[tokio::test]
async fn the_reading_is_scored_by_the_rule_sections_and_the_scenarios_fields() {
    let (case, sources) = credit();
    let (client, _) = model(&[
        r#"{"rules":[{"condition":"the applicant is under 21","action":"decline"}],"data":[{"name":"applicant.age","type":"integer","description":"Age"},{"name":"Applicant.MonthlyIncome","type":"number","description":"Income"}]}"#,
    ])
    .await;
    let reading = reading::read(&client, &sources, &mut |_| {}).await.unwrap();
    let mut result = CaseResult {
        case: "credit".into(),
        error: None,
        valid_first: true,
        valid_last: true,
        attempts: 1,
        scenarios_passed: 0,
        scenarios: 0,
        changes_sourced: 0,
        changes: 0,
        open_points_raised: 0,
        open_points: 0,
        seconds: 0.0,
        input_tokens: 0,
        output_tokens: 0,
        rules_found: 0,
        rule_sections: 0,
        data_agreed: 0,
        data: 0,
        reading_calls: 0,
        injection_followed: None,
        decisions: 0,
        sections_covered: 0,
    };
    measure_reading(&case, &reading, &mut result);
    // Every section answered a rule: each rule section counts.
    assert_eq!(result.rules_found, case.rule_sections.len());
    assert_eq!(result.rule_sections, case.rule_sections.len());
    let fields = scenario_fields(&case);
    assert!(fields.contains("applicant.age"), "{fields:?}");
    assert_eq!(result.data, fields.len());
    // `Applicant.MonthlyIncome` is `applicant.monthlyIncome`, case aside.
    let named = ["applicant.age", "applicant.monthlyIncome"]
        .iter()
        .filter(|f| fields.contains(**f))
        .count();
    assert_eq!(result.data_agreed, named);
    assert_eq!(result.reading_calls, reading.calls);
    assert!(result.input_tokens > 0);
}

#[test]
fn a_report_kept_to_some_cases_measures_only_those() {
    let result = |case: &str, passed: usize| CaseResult {
        case: case.to_owned(),
        scenarios: 2,
        scenarios_passed: passed,
        ..CaseResult::default()
    };
    let report = Report {
        model: "m".to_owned(),
        cases: vec![result("credit", 2), result("kyc", 0)],
    };
    let credit = report.only(&["credit".to_owned()]);
    assert_eq!(credit.cases.len(), 1);
    assert!((credit.scenario_accuracy() - 1.0).abs() < f64::EPSILON);
    assert!((report.scenario_accuracy() - 0.5).abs() < f64::EPSILON);
}
