//! Proposals drafted from the library's documents and checked before anyone sees them
//! (ADR-013, DNK-111 and DNK-113).
//!
//! The model answers one structured proposal: the decision graph (its input node carries the
//! input contract with its form hints), scenarios, the changes it made with the document
//! sections each comes from, and questions where the documents are silent or disagree. Studio
//! then checks it: the graph must load (JDM schema and engine), the contract must be a valid
//! schema with no card field, and every scenario must give its expected output in the engine.
//! What fails goes back to the model with the errors, a bounded number of times.

use donka_engine::{Bundle, DecisionRuntime, EvaluateOptions};
use donka_model::{Client, JsonRequest, ModelError, Tokens};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::time::{Duration, Instant};

use crate::split::Section;

/// The most characters of the documents sent with one request, so a small local model keeps
/// them in its context. Sections past it are left out and said to be.
pub const MAX_DOCUMENT_CHARS: usize = 60_000;

/// A document section as the model reads it, with the reference it cites.
#[derive(Debug, Clone)]
pub struct Source {
    /// The document's name, as the library keeps it.
    pub document: String,
    pub section: Section,
}

impl Source {
    /// How the model cites it: `document#section`.
    pub fn reference(&self) -> String {
        format!("{}#{}", self.document, self.section.index)
    }
}

/// What an editor asks for.
#[derive(Debug, Clone)]
pub struct Ask {
    /// In their words: "a decision for the salary loan policy".
    pub request: String,
    /// The decision's key, for a new decision or the one to change.
    pub decision_key: String,
    /// The current graph when the ask changes a decision.
    pub current: Option<Value>,
    /// The data an editor confirmed and the rules found section by section (DNK-122): the
    /// proposal's input contract must ask for exactly these fields.
    pub agreed: Option<crate::reading::Agreed>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Proposal {
    /// What the proposal does, in a sentence or two.
    pub summary: String,
    /// The whole decision graph (JDM), its input node holding the input contract.
    pub graph: Value,
    pub scenarios: Vec<ProposedScenario>,
    pub changes: Vec<Change>,
    #[serde(default)]
    pub questions: Vec<Question>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProposedScenario {
    pub name: String,
    pub input: Value,
    /// Fields the output must have; others are free.
    pub expected: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Change {
    /// What changed: a node's name, `contract`, or a rule.
    pub target: String,
    pub description: String,
    /// The sections it comes from, as `document#section`; none makes it the model's assumption.
    #[serde(default)]
    pub sources: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Question {
    pub text: String,
    #[serde(default)]
    pub sources: Vec<String>,
}

/// What the checks found.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Checks {
    /// Why the graph or its contract was refused; `None` when it loads.
    pub graph: Option<String>,
    pub scenarios: Vec<ScenarioCheck>,
    /// Changes citing no section, or only sections that do not exist: the model's assumptions.
    pub assumptions: Vec<String>,
    /// Cited references that name no section the model was given.
    pub unknown_sources: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScenarioCheck {
    pub name: String,
    pub passed: bool,
    /// The fields that differ, or the engine's error.
    pub problems: Vec<String>,
}

impl Checks {
    /// The graph loads and every scenario passes.
    pub fn passed(&self) -> bool {
        self.graph.is_none() && self.scenarios.iter().all(|s| s.passed)
    }

    /// What to tell the model, one line a problem.
    fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(graph) = &self.graph {
            out.push(format!("The graph does not load: {graph}"));
        }
        for scenario in self.scenarios.iter().filter(|s| !s.passed) {
            out.push(format!(
                "Scenario \"{}\" fails: {}",
                scenario.name,
                scenario.problems.join("; ")
            ));
        }
        for reference in &self.unknown_sources {
            out.push(format!("{reference} is not a section you were given"));
        }
        out
    }
}

/// A proposal and how it came to be.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Drafted {
    pub proposal: Proposal,
    pub checks: Checks,
    /// The checks of the first proposal, before any correction.
    pub first_checks: Checks,
    /// Proposals asked for, the first included.
    pub attempts: u32,
    pub model: String,
    #[serde(skip)]
    pub tokens: Tokens,
    #[serde(skip)]
    pub elapsed: Duration,
}

#[derive(Debug, thiserror::Error)]
pub enum ProposalError {
    #[error(transparent)]
    Model(#[from] ModelError),
    #[error("the model's answer is not a proposal: {0}")]
    Unreadable(String),
    #[error("no document section to draft from")]
    NoSources,
}

/// The JSON Schema of a proposal: what the model must answer.
pub fn schema() -> Value {
    let references = json!({ "type": "array", "items": { "type": "string" } });
    json!({
        "type": "object",
        "required": ["summary", "graph", "scenarios", "changes", "questions"],
        "properties": {
            "summary": { "type": "string" },
            "graph": {
                "type": "object",
                "required": ["nodes", "edges"],
                "properties": {
                    "nodes": { "type": "array", "items": { "type": "object" } },
                    "edges": { "type": "array", "items": { "type": "object" } }
                }
            },
            "scenarios": {
                "type": "array",
                "items": {
                    "type": "object",
                    "required": ["name", "input", "expected"],
                    "properties": {
                        "name": { "type": "string" },
                        "input": { "type": "object" },
                        "expected": { "type": "object" }
                    }
                }
            },
            "changes": {
                "type": "array",
                "items": {
                    "type": "object",
                    "required": ["target", "description", "sources"],
                    "properties": {
                        "target": { "type": "string" },
                        "description": { "type": "string" },
                        "sources": references
                    }
                }
            },
            "questions": {
                "type": "array",
                "items": {
                    "type": "object",
                    "required": ["text", "sources"],
                    "properties": {
                        "text": { "type": "string" },
                        "sources": references
                    }
                }
            }
        }
    })
}

/// What the model is told once: the graph format, and how to cite and ask.
pub const SYSTEM: &str = r#"You draft business rules for Donka, a decision engine, from a lender's own policy documents.

You answer one proposal: the whole decision graph in JDM (the JSON format of GoRules zen-engine), scenarios that show it works, the changes you made with the document sections each comes from, and questions.

The graph has "nodes" and "edges". Each node has a unique "id", a "type", a "name" and a "position" {"x": number, "y": number}. Use these node types:
- "inputNode" (exactly one): its "content" is {"schema": "<the input contract as a JSON Schema string>"}. The schema describes the request: {"type": "object", "required": [...], "properties": {...}}, each property with "type" and, for a form, "x-donka": {"label": {"en": "...", "fr": "..."}}. Never ask for a card number.
- "decisionTableNode": "content" is {"hitPolicy": "first" or "collect", "passThrough": true, "inputs": [{"id": "i1", "name": "...", "field": "applicant.age"}], "outputs": [{"id": "o1", "name": "...", "field": "decision"}], "rules": [{"_id": "r1", "i1": "< 21", "o1": "\"decline\""}]}. A cell tests the input field with an expression ("> 10", "[1..5]", "\"gold\"", or "" for any value); an output cell is an expression, so text is quoted: "\"approve\"". With "first", rules are tried in order and the last rule with empty input cells is the default.
- "expressionNode": "content" is {"expressions": [{"id": "e1", "key": "ratio", "value": "loan.amount / applicant.monthlyIncome"}], "passThrough": true}.
- "outputNode" (exactly one).
Each edge is {"id": "...", "type": "edge", "sourceId": "<node id>", "targetId": "<node id>"}; connect the input node to the first node and the last node to the output node, in a chain. With "passThrough": true a node passes on everything it received plus what it adds, so a later node can read both; the output node answers what the last node passed on.

Use the field names the documents give for the request and the answer. Every change cites the sections it comes from as "document#section", exactly as written before each section; never cite a section you were not given. When the documents leave something open or contradict each other, do not guess: ask a question, citing the sections concerned. Write at least one scenario per rule, with the expected output fields."#;

/// The prompt: the ask, then the sections, each under its reference.
pub fn prompt(ask: &Ask, sources: &[Source], problems: &[String]) -> String {
    let mut text = String::new();
    let _ = writeln!(text, "Request: {}", ask.request);
    let _ = writeln!(text, "Decision key: {}", ask.decision_key);
    if let Some(current) = &ask.current {
        let _ = writeln!(text, "\nThe current graph, to change:\n{current}");
    }
    if let Some(agreed) = &ask.agreed {
        // A plan drafted before any data was agreed (DNK-123) passes its rules without a contract.
        if !agreed.contract.is_null() {
            let _ = writeln!(
                text,
                "\nThe input contract an editor agreed: the input node's schema is exactly this, \
                 with these field names and types:\n{}",
                agreed.contract
            );
        }
        if !agreed.rules.is_empty() {
            text.push_str(
                "\nThe rules found in the documents, section by section; implement each:\n",
            );
            for rule in &agreed.rules {
                let _ = writeln!(
                    text,
                    "- [{}] When {}: {}",
                    rule.source, rule.condition, rule.action
                );
            }
        }
    }
    text.push_str("\nDocuments:\n");
    let mut used = 0;
    let mut left_out = 0;
    for source in sources {
        let block = format!(
            "\n[{}] {}{}\n{}\n",
            source.reference(),
            source.section.heading.as_deref().unwrap_or("(no heading)"),
            source
                .section
                .page
                .map(|page| format!(" (page {page})"))
                .unwrap_or_default(),
            source.section.text
        );
        if used + block.len() > MAX_DOCUMENT_CHARS {
            left_out += 1;
            continue;
        }
        used += block.len();
        text.push_str(&block);
    }
    if left_out > 0 {
        let _ = writeln!(
            text,
            "\n({left_out} more sections were left out for length; ask about what they may hold.)"
        );
    }
    if !problems.is_empty() {
        text.push_str("\nYour previous proposal failed these checks. Correct them and answer the whole proposal again:\n");
        for problem in problems {
            let _ = writeln!(text, "- {problem}");
        }
    }
    text
}

/// Checks a proposal: the graph and its contract, then every scenario in the engine, then the
/// sources each change cites against the sections given.
pub async fn check(
    runtime: &dyn DecisionRuntime,
    key: &str,
    proposal: &Proposal,
    sources: &[Source],
    agreed: Option<&crate::reading::Agreed>,
) -> Checks {
    let known: BTreeSet<String> = sources.iter().map(Source::reference).collect();
    let mut checks = Checks::default();
    for change in &proposal.changes {
        let cited: Vec<&String> = change
            .sources
            .iter()
            .filter(|r| known.contains(*r))
            .collect();
        if cited.is_empty() {
            checks.assumptions.push(change.description.clone());
        }
    }
    for reference in proposal
        .changes
        .iter()
        .flat_map(|c| &c.sources)
        .chain(proposal.questions.iter().flat_map(|q| &q.sources))
    {
        if !known.contains(reference) && !checks.unknown_sources.contains(reference) {
            checks.unknown_sources.push(reference.clone());
        }
    }

    if let Err(err) = donka_decision::check_decision(key, &proposal.graph) {
        checks.graph = Some(err.to_string());
        return checks;
    }
    if let Some(problem) = shape(&proposal.graph) {
        checks.graph = Some(problem);
        return checks;
    }
    if let Some(problem) = agreed.and_then(|agreed| contract_problem(&proposal.graph, agreed)) {
        checks.graph = Some(problem);
        return checks;
    }
    let bundle = match Bundle::from_json(BTreeMap::from([(key.to_owned(), proposal.graph.clone())]))
    {
        Ok(bundle) => bundle,
        Err(err) => {
            checks.graph = Some(err.to_string());
            return checks;
        }
    };
    for scenario in &proposal.scenarios {
        checks
            .scenarios
            .push(run(runtime, &bundle, key, scenario).await);
    }
    checks
}

/// The agreed fields the graph's input contract leaves out, when an editor agreed some.
fn contract_problem(graph: &Value, agreed: &crate::reading::Agreed) -> Option<String> {
    let schema = graph["nodes"]
        .as_array()?
        .iter()
        .find(|n| n["type"] == "inputNode")
        .and_then(|n| n["content"]["schema"].as_str())
        .and_then(|text| serde_json::from_str::<Value>(text).ok())
        .unwrap_or(Value::Null);
    let asked = crate::reading::Agreed {
        contract: schema,
        rules: Vec::new(),
    }
    .fields();
    let missing: Vec<String> = agreed
        .fields()
        .into_iter()
        .filter(|field| !asked.contains(field))
        .collect();
    (!missing.is_empty()).then(|| {
        format!(
            "The input node's schema leaves out the agreed fields {}; use the agreed contract as it is.",
            missing.join(", ")
        )
    })
}

/// What the engine accepts but a decision cannot do without: one request node, an answer node.
fn shape(graph: &Value) -> Option<String> {
    let count = |kind: &str| {
        graph["nodes"].as_array().map_or(0, |nodes| {
            nodes.iter().filter(|n| n["type"] == kind).count()
        })
    };
    match (count("inputNode"), count("outputNode")) {
        (1, 0) => Some("The graph has no outputNode, so the decision answers nothing.".into()),
        (1, _) => None,
        (inputs, _) => Some(format!(
            "The graph needs exactly one inputNode, it has {inputs}."
        )),
    }
}

/// Runs one scenario and compares the fields it expects.
pub async fn run(
    runtime: &dyn DecisionRuntime,
    bundle: &Bundle,
    key: &str,
    scenario: &ProposedScenario,
) -> ScenarioCheck {
    let problems = match runtime
        .evaluate(
            bundle,
            key,
            scenario.input.clone(),
            EvaluateOptions::default(),
        )
        .await
    {
        Ok(evaluation) => donka_decision::compare(
            &scenario.expected,
            &evaluation.result,
            donka_decision::Match::Partial,
        )
        .into_iter()
        .map(|m| {
            format!(
                "{}: expected {}, got {}",
                if m.path.is_empty() { "output" } else { &m.path },
                m.expected
                    .map_or_else(|| "nothing".to_owned(), |v| v.to_string()),
                m.actual
                    .map_or_else(|| "nothing".to_owned(), |v| v.to_string())
            )
        })
        .collect(),
        Err(err) => vec![format!("the engine refused it: {err}")],
    };
    ScenarioCheck {
        name: scenario.name.clone(),
        passed: problems.is_empty(),
        problems,
    }
}

/// Asks the model for a proposal and checks it, sending what failed back at most `attempts`
/// times in all. The last proposal is returned with its checks, passed or not.
pub async fn draft(
    model: &Client,
    runtime: &dyn DecisionRuntime,
    ask: &Ask,
    sources: &[Source],
    attempts: u32,
) -> Result<Drafted, ProposalError> {
    if sources.is_empty() {
        return Err(ProposalError::NoSources);
    }
    let started = Instant::now();
    let schema = schema();
    let mut problems = Vec::new();
    let mut tokens = Tokens::default();
    let mut first_checks = None;
    let mut last = None;
    let attempts = attempts.max(1);
    for attempt in 1..=attempts {
        let text = prompt(ask, sources, &problems);
        let answer = model
            .ask_json(&JsonRequest {
                system: SYSTEM,
                prompt: &text,
                schema: &schema,
                name: "proposal",
                attempts: 2,
            })
            .await?;
        tokens += answer.tokens;
        let proposal: Proposal = serde_json::from_value(answer.value)
            .map_err(|err| ProposalError::Unreadable(err.to_string()))?;
        let checks = check(
            runtime,
            &ask.decision_key,
            &proposal,
            sources,
            ask.agreed.as_ref(),
        )
        .await;
        if first_checks.is_none() {
            first_checks = Some(checks.clone());
        }
        let passed = checks.passed() && checks.unknown_sources.is_empty();
        problems = checks.problems();
        last = Some((proposal, checks, attempt, answer.model));
        if passed {
            break;
        }
    }
    let (proposal, checks, attempts, model) = last.ok_or(ProposalError::NoSources)?;
    Ok(Drafted {
        proposal,
        first_checks: first_checks.unwrap_or_default(),
        checks,
        attempts,
        model,
        tokens,
        elapsed: started.elapsed(),
    })
}

#[cfg(test)]
pub(crate) mod tests;
