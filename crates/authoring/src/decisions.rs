//! Decisions found across documents, drafted one by one, with coverage (DNK-123, ADR-015).
//!
//! Once an editor confirmed what a reading found (DNK-122), the rules from every section are
//! grouped into decisions (eligibility, limit, pricing, approval level), and the conflicts and
//! gaps the model sees between documents are listed with the rules concerned. Each decision is
//! then drafted alone, from its own rules and against the confirmed contract, with scenarios at
//! each rule's boundaries. When the installation allows it, several drafts are made and the one
//! that passes the most of all the drafts' scenarios is kept. The engine's table checks (DNK-76)
//! then list the gaps and overlaps left in each kept graph, and a coverage report shows which
//! sections became which rules and decisions, which gave none, and the questions still open.

use donka_engine::tables::{self, FindingKind, TableFinding};
use donka_engine::{Bundle, DecisionRuntime};
use donka_model::{Client, JsonRequest, Tokens};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::time::{Duration, Instant};

use crate::proposal::{self, Ask, Drafted, ProposalError, ProposedScenario, Source};
use crate::reading::{Agreed, SectionRead, SectionRule};

/// The most decisions one plan drafts; the rules of any further one stay unassigned.
pub const MAX_DECISIONS: usize = 8;
/// The most drafts made of one decision.
pub const MAX_DRAFTS: u32 = 3;

/// A decision the rules were grouped into: its key, its name and the rules it implements, by
/// their place in the reading (from 0).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlannedDecision {
    pub key: String,
    pub name: String,
    pub rules: Vec<usize>,
}

/// A conflict or a gap between documents, with the rules concerned (from 0).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Issue {
    pub text: String,
    #[serde(default)]
    pub rules: Vec<usize>,
}

/// How the rules were grouped.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Grouping {
    pub decisions: Vec<PlannedDecision>,
    pub conflicts: Vec<Issue>,
    pub gaps: Vec<Issue>,
    /// Rules no decision took.
    pub unassigned: Vec<usize>,
    /// Why the model's grouping could not be used: every rule then goes to one decision.
    #[serde(default)]
    pub error: Option<String>,
    #[serde(skip)]
    pub tokens: Tokens,
}

/// The JSON Schema of the grouping answer.
pub fn group_schema() -> Value {
    let text = json!({ "type": "string" });
    let numbers = json!({ "type": "array", "items": { "type": "integer" } });
    let issues = json!({
        "type": "array",
        "items": {
            "type": "object",
            "required": ["text", "rules"],
            "properties": { "text": text, "rules": numbers }
        }
    });
    json!({
        "type": "object",
        "required": ["decisions", "conflicts", "gaps"],
        "properties": {
            "decisions": {
                "type": "array",
                "items": {
                    "type": "object",
                    "required": ["name", "rules"],
                    "properties": { "name": text, "rules": numbers }
                }
            },
            "conflicts": issues,
            "gaps": issues
        }
    })
}

pub const GROUP_SYSTEM: &str = r#"You group the business rules found in a lender's documents into decisions, as a rules analyst would before writing them.

A decision answers one question about a request: whether it is eligible, how much may be lent, at what price, who must approve it. Put each rule, by its number, in the one decision it belongs to; a rule that answers none of them goes in no decision. Name each decision in a few words. Few decisions are better than many: rules about the same question belong together even when they come from different documents.

Then list, with the numbers of the rules concerned:
- "conflicts": rules from different places that answer the same case differently (one says 21 years, another 18);
- "gaps": cases the rules leave without an answer (no rule says what happens between two thresholds, or for a value one document allows and another never mentions).
Answer only from the rules given; do not invent rules."#;

/// The grouping prompt: the request, then each rule numbered from 1 with its section.
pub fn group_prompt(request: &str, rules: &[SectionRule]) -> String {
    let mut text = String::new();
    let _ = writeln!(text, "Request: {request}\n\nThe rules found, by number:");
    for (n, rule) in rules.iter().enumerate() {
        let condition = if rule.condition.is_empty() {
            "always"
        } else {
            &rule.condition
        };
        let _ = writeln!(
            text,
            "{}. [{}] When {}: {}",
            n + 1,
            rule.source,
            condition,
            rule.action
        );
    }
    text
}

#[derive(Deserialize)]
struct GroupAnswer {
    #[serde(default)]
    decisions: Vec<AnswerDecision>,
    #[serde(default)]
    conflicts: Vec<AnswerIssue>,
    #[serde(default)]
    gaps: Vec<AnswerIssue>,
}

#[derive(Deserialize)]
struct AnswerDecision {
    name: String,
    #[serde(default)]
    rules: Vec<i64>,
}

#[derive(Deserialize)]
struct AnswerIssue {
    text: String,
    #[serde(default)]
    rules: Vec<i64>,
}

/// A decision key's last part, from its name: lowercase letters, digits and dashes, French and
/// other Latin accents folded ("Éligibilité" gives `eligibilite`).
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        let folded = match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => "a",
            'ç' => "c",
            'è' | 'é' | 'ê' | 'ë' => "e",
            'ì' | 'í' | 'î' | 'ï' => "i",
            'ñ' => "n",
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' => "o",
            'ù' | 'ú' | 'û' | 'ü' => "u",
            'ý' | 'ÿ' => "y",
            'œ' => "oe",
            'æ' => "ae",
            _ => "",
        };
        if !folded.is_empty() {
            out.push_str(folded);
        } else if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let out = out.trim_end_matches('-');
    if out.is_empty() {
        "decision".to_owned()
    } else {
        out.chars()
            .take(40)
            .collect::<String>()
            .trim_end_matches('-')
            .to_owned()
    }
}

/// The rule numbers the model gave (from 1), as places in the reading (from 0), in range and once.
fn places(numbers: &[i64], count: usize) -> Vec<usize> {
    let mut out = Vec::new();
    for n in numbers {
        if let Ok(place) = usize::try_from(*n - 1) {
            if place < count && !out.contains(&place) {
                out.push(place);
            }
        }
    }
    out
}

/// Everything in one decision: what a plan falls back to when the model's grouping is unusable.
fn one_decision(base_key: &str, request: &str, count: usize, error: Option<String>) -> Grouping {
    Grouping {
        decisions: vec![PlannedDecision {
            key: base_key.to_owned(),
            name: request.chars().take(80).collect(),
            rules: (0..count).collect(),
        }],
        conflicts: Vec::new(),
        gaps: Vec::new(),
        unassigned: Vec::new(),
        error,
        tokens: Tokens::default(),
    }
}

/// Turns the model's answer into a grouping: rule numbers in range, each rule in one decision
/// (the first that named it), no empty decision, keys unique under `base_key`, at most
/// [`MAX_DECISIONS`]. One decision keeps `base_key` itself.
fn tidy(answer: GroupAnswer, base_key: &str, count: usize) -> Option<Grouping> {
    let mut taken = BTreeSet::new();
    let mut named: Vec<(String, Vec<usize>)> = Vec::new();
    for decision in answer.decisions {
        let rules: Vec<usize> = places(&decision.rules, count)
            .into_iter()
            .filter(|place| taken.insert(*place))
            .collect();
        let name = decision.name.trim().to_owned();
        if !rules.is_empty() && !name.is_empty() && named.len() < MAX_DECISIONS {
            named.push((name, rules));
        } else {
            for place in rules {
                taken.remove(&place);
            }
        }
    }
    if named.is_empty() {
        return None;
    }
    let single = named.len() == 1;
    let mut keys = BTreeSet::new();
    let decisions = named
        .into_iter()
        .map(|(name, rules)| {
            let mut key = if single {
                base_key.to_owned()
            } else {
                format!("{base_key}-{}", slug(&name))
            };
            let mut n = 2;
            while !keys.insert(key.clone()) {
                key = format!("{base_key}-{}-{n}", slug(&name));
                n += 1;
            }
            PlannedDecision { key, name, rules }
        })
        .collect();
    let issue = |i: AnswerIssue| {
        let text = i.text.trim().to_owned();
        (!text.is_empty()).then(|| Issue {
            text,
            rules: places(&i.rules, count),
        })
    };
    Some(Grouping {
        decisions,
        conflicts: answer.conflicts.into_iter().filter_map(issue).collect(),
        gaps: answer.gaps.into_iter().filter_map(issue).collect(),
        unassigned: (0..count).filter(|place| !taken.contains(place)).collect(),
        error: None,
        tokens: Tokens::default(),
    })
}

/// Groups the rules into decisions. It never fails: when the model cannot answer, or its answer
/// holds no usable decision, every rule goes to one decision under `base_key`, and the grouping
/// says why.
pub async fn group(
    model: &Client,
    request: &str,
    base_key: &str,
    rules: &[SectionRule],
) -> Grouping {
    if rules.is_empty() {
        return one_decision(base_key, request, 0, None);
    }
    let schema = group_schema();
    let text = group_prompt(request, rules);
    let answer = model
        .ask_json(&JsonRequest {
            system: GROUP_SYSTEM,
            prompt: &text,
            schema: &schema,
            name: "decisions",
            attempts: 2,
        })
        .await;
    match answer {
        Ok(answer) => {
            let tidied = serde_json::from_value::<GroupAnswer>(answer.value)
                .map_err(|err| err.to_string())
                .and_then(|found| {
                    tidy(found, base_key, rules.len())
                        .ok_or_else(|| "the answer named no decision with rules".to_owned())
                });
            let mut grouping = tidied
                .unwrap_or_else(|error| one_decision(base_key, request, rules.len(), Some(error)));
            grouping.tokens = answer.tokens;
            grouping
        }
        Err(err) => one_decision(base_key, request, rules.len(), Some(err.to_string())),
    }
}

/// A gap or an overlap the table checks (DNK-76) find in a kept graph, as an editor reads it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Finding {
    /// `gap`, `overlap`, `neverMatches` or `incomplete`.
    pub kind: String,
    pub text: String,
}

impl From<&TableFinding> for Finding {
    fn from(f: &TableFinding) -> Self {
        let rows = |rows: &[u32]| {
            rows.iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        };
        let text = match f.kind {
            FindingKind::Gap => {
                let example = f
                    .cases
                    .first()
                    .map(|case| {
                        case.conditions
                            .iter()
                            .map(|c| format!("{} {}", c.column.name, c.condition))
                            .collect::<Vec<_>>()
                            .join(", ")
                    })
                    .unwrap_or_default();
                format!("{}: no row answers {example}", f.table_name)
            }
            FindingKind::Overlap => format!(
                "{}: row {} never applies, row {} already matches what it matches",
                f.table_name,
                f.row.unwrap_or_default(),
                rows(&f.covered_by)
            ),
            FindingKind::NeverMatches => format!(
                "{}: row {} can never match{}",
                f.table_name,
                f.row.unwrap_or_default(),
                f.column
                    .as_ref()
                    .map(|c| format!(" on {}", c.name))
                    .unwrap_or_default()
            ),
            FindingKind::Incomplete => {
                format!("{}: too large to check completely", f.table_name)
            }
        };
        Self {
            kind: f.kind.as_str().to_owned(),
            text,
        }
    }
}

/// How one draft fared on the scenarios of all the drafts of its decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftScore {
    pub passed: usize,
    pub total: usize,
    /// The draft's graph loaded and passed its own checks.
    pub valid: bool,
}

/// One decision drafted: the kept draft, how every draft scored, and the table checks' findings
/// on the kept graph.
#[derive(Debug, Clone)]
pub struct DecisionDraft {
    pub planned: PlannedDecision,
    pub drafted: Drafted,
    pub scores: Vec<DraftScore>,
    /// The kept draft's place in `scores`.
    pub kept: usize,
    pub findings: Vec<Finding>,
}

/// What the scenarios of one decision are asked to cover, added to its request.
pub const BOUNDARIES: &str = "Write scenarios at each rule's boundaries: for a threshold, one \
     input on each side of it and one exactly on it; for a list of values, one value in the list \
     and one outside.";

/// The sections a decision's rules cite, or all of them when none matches.
fn sections_for(sources: &[Source], rules: &[SectionRule]) -> Vec<Source> {
    let cited: BTreeSet<&str> = rules.iter().map(|r| r.source.as_str()).collect();
    let picked: Vec<Source> = sources
        .iter()
        .filter(|s| cited.contains(s.reference().as_str()))
        .cloned()
        .collect();
    if picked.is_empty() {
        sources.to_vec()
    } else {
        picked
    }
}

/// Runs `scenarios` on a graph and counts those that pass; a graph that does not load passes none.
async fn score(
    runtime: &dyn DecisionRuntime,
    key: &str,
    graph: &Value,
    scenarios: &[ProposedScenario],
) -> usize {
    let Ok(bundle) = Bundle::from_json(BTreeMap::from([(key.to_owned(), graph.clone())])) else {
        return 0;
    };
    let mut passed = 0;
    for scenario in scenarios {
        if proposal::run(runtime, &bundle, key, scenario).await.passed {
            passed += 1;
        }
    }
    passed
}

/// Drafts one decision from its rules against the agreed contract, `drafts` times (1 to
/// [`MAX_DRAFTS`]), each draft corrected `attempts` times at most, and keeps the draft that passes
/// the most of all the drafts' scenarios (ties: the one that passed its own checks, then the
/// first). Fails only when every draft failed.
#[allow(clippy::too_many_arguments)]
pub async fn draft(
    model: &Client,
    runtime: &dyn DecisionRuntime,
    request: &str,
    contract: &Value,
    rules: &[SectionRule],
    planned: &PlannedDecision,
    sources: &[Source],
    attempts: u32,
    drafts: u32,
) -> Result<DecisionDraft, ProposalError> {
    let own: Vec<SectionRule> = planned
        .rules
        .iter()
        .filter_map(|place| rules.get(*place).cloned())
        .collect();
    let ask = Ask {
        request: format!(
            "{request}\nThis decision: {}. Implement only the rules listed below. {BOUNDARIES}",
            planned.name
        ),
        decision_key: planned.key.clone(),
        current: None,
        agreed: Some(Agreed {
            contract: contract.clone(),
            rules: own.clone(),
        }),
    };
    let sections = sections_for(sources, &own);
    let mut made = Vec::new();
    let mut first_error = None;
    for _ in 0..drafts.clamp(1, MAX_DRAFTS) {
        match proposal::draft(model, runtime, &ask, &sections, attempts).await {
            Ok(drafted) => made.push(drafted),
            Err(err) => {
                if first_error.is_none() {
                    first_error = Some(err);
                }
            }
        }
    }
    if made.is_empty() {
        return Err(first_error.unwrap_or(ProposalError::NoSources));
    }
    // Every draft is scored on the scenarios of all of them, each counted once: a scenario the
    // drafts agree on weighs on all, and a draft cannot win on scenarios it wrote to suit itself.
    let mut pooled: Vec<ProposedScenario> = Vec::new();
    let mut seen = BTreeSet::new();
    for scenario in made.iter().flat_map(|d| &d.proposal.scenarios) {
        if seen.insert((scenario.input.to_string(), scenario.expected.to_string())) {
            pooled.push(scenario.clone());
        }
    }
    let mut scores = Vec::new();
    for drafted in &made {
        let passed = if drafted.checks.graph.is_none() {
            score(runtime, &planned.key, &drafted.proposal.graph, &pooled).await
        } else {
            0
        };
        scores.push(DraftScore {
            passed,
            total: pooled.len(),
            valid: drafted.checks.passed(),
        });
    }
    let kept = (0..made.len())
        .max_by_key(|i| (scores[*i].passed, scores[*i].valid, std::cmp::Reverse(*i)))
        .unwrap_or(0);
    let mut drafted = made.swap_remove(kept);
    for other in &made {
        drafted.tokens += other.tokens;
    }
    let findings = if drafted.checks.graph.is_none() {
        tables::check(&drafted.proposal.graph)
            .iter()
            .map(Finding::from)
            .collect()
    } else {
        Vec::new()
    };
    Ok(DecisionDraft {
        planned: planned.clone(),
        drafted,
        scores,
        kept,
        findings,
    })
}

/// A rule in the coverage report, with the decision it went to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CoveredRule {
    pub condition: String,
    pub action: String,
    /// The decision's key; none when no decision took it.
    #[serde(default)]
    pub decision: Option<String>,
    /// The kept draft of its decision cites the rule's section.
    #[serde(default)]
    pub cited: bool,
}

/// One section in the coverage report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SectionCoverage {
    pub reference: String,
    #[serde(default)]
    pub heading: Option<String>,
    pub rules: Vec<CoveredRule>,
}

/// A question still open: one a draft asked, a conflict or gap between documents, or a table
/// check's finding.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OpenQuestion {
    /// `question`, `conflict`, `gap` or a table finding's kind.
    pub kind: String,
    pub text: String,
    /// The decision it is about, when it is about one.
    #[serde(default)]
    pub decision: Option<String>,
    /// The sections concerned, as `document#section`.
    #[serde(default)]
    pub sources: Vec<String>,
}

/// Which sections became which rules and decisions, which gave none, and what is still open.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Coverage {
    pub sections: Vec<SectionCoverage>,
    /// Sections read that stated no rule (skipped ones included), as `document#section`.
    pub without_rules: Vec<String>,
    pub questions: Vec<OpenQuestion>,
    /// Sections with a rule.
    pub with_rules: usize,
    /// Of those, the sections whose rules a kept draft cites.
    pub covered: usize,
}

/// The coverage report of a plan.
pub fn coverage(
    sections: &[SectionRead],
    grouping: &Grouping,
    drafts: &[DecisionDraft],
) -> Coverage {
    let mut decision_of = BTreeMap::new();
    for planned in &grouping.decisions {
        for place in &planned.rules {
            decision_of.insert(*place, planned.key.clone());
        }
    }
    let mut cited: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for draft in drafts {
        cited.entry(draft.planned.key.clone()).or_default().extend(
            draft
                .drafted
                .proposal
                .changes
                .iter()
                .flat_map(|c| c.sources.iter().cloned()),
        );
    }
    let sources_of = |places: &[usize], all: &[&SectionRule]| -> Vec<String> {
        let mut out: Vec<String> = places
            .iter()
            .filter_map(|p| all.get(*p).map(|r| r.source.clone()))
            .collect();
        out.dedup();
        out
    };
    let all: Vec<&SectionRule> = sections.iter().flat_map(|s| &s.rules).collect();
    let mut place = 0;
    let mut out = Coverage {
        sections: Vec::new(),
        without_rules: Vec::new(),
        questions: Vec::new(),
        with_rules: 0,
        covered: 0,
    };
    for section in sections {
        let mut rules = Vec::new();
        for rule in &section.rules {
            let decision = decision_of.get(&place).cloned();
            let is_cited = decision
                .as_ref()
                .and_then(|key| cited.get(key))
                .is_some_and(|refs| refs.contains(&rule.source));
            rules.push(CoveredRule {
                condition: rule.condition.clone(),
                action: rule.action.clone(),
                decision,
                cited: is_cited,
            });
            place += 1;
        }
        if rules.is_empty() {
            out.without_rules.push(section.reference.clone());
        } else {
            out.with_rules += 1;
            if rules.iter().any(|r| r.cited) {
                out.covered += 1;
            }
        }
        out.sections.push(SectionCoverage {
            reference: section.reference.clone(),
            heading: section.heading.clone(),
            rules,
        });
    }
    for (kind, issues) in [("conflict", &grouping.conflicts), ("gap", &grouping.gaps)] {
        for issue in issues {
            out.questions.push(OpenQuestion {
                kind: kind.to_owned(),
                text: issue.text.clone(),
                decision: None,
                sources: sources_of(&issue.rules, &all),
            });
        }
    }
    for draft in drafts {
        for question in &draft.drafted.proposal.questions {
            out.questions.push(OpenQuestion {
                kind: "question".to_owned(),
                text: question.text.clone(),
                decision: Some(draft.planned.key.clone()),
                sources: question.sources.clone(),
            });
        }
        for finding in &draft.findings {
            out.questions.push(OpenQuestion {
                kind: finding.kind.clone(),
                text: finding.text.clone(),
                decision: Some(draft.planned.key.clone()),
                sources: Vec::new(),
            });
        }
    }
    out
}

/// A decision of a plan that could not be drafted.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FailedDecision {
    pub planned: PlannedDecision,
    pub error: String,
}

/// A whole plan: the grouping, each decision drafted, and the coverage.
#[derive(Debug, Clone)]
pub struct Plan {
    pub grouping: Grouping,
    pub drafts: Vec<DecisionDraft>,
    pub failed: Vec<FailedDecision>,
    pub coverage: Coverage,
    pub tokens: Tokens,
    pub elapsed: Duration,
}

/// Hears of each decision of a plan once it is drafted (or failed): its place from 1, how many
/// there are, and the outcome.
pub type OnDecision<'a> =
    dyn FnMut(usize, usize, Result<&DecisionDraft, &FailedDecision>) + Send + 'a;

/// What a plan is asked with.
#[derive(Debug, Clone)]
pub struct PlanAsk<'a> {
    pub request: &'a str,
    /// The key the decisions' keys are made from.
    pub base_key: &'a str,
    /// The confirmed input contract.
    pub contract: &'a Value,
    /// Proposals asked of each draft, the first included.
    pub attempts: u32,
    /// Drafts of each decision.
    pub drafts: u32,
}

/// Groups a reading's rules into decisions, drafts each, and reports the coverage. `on` hears of
/// each decision once it is drafted (or failed), with how many there are.
pub async fn plan(
    model: &Client,
    runtime: &dyn DecisionRuntime,
    ask: &PlanAsk<'_>,
    sections: &[SectionRead],
    sources: &[Source],
    on: &mut OnDecision<'_>,
) -> Plan {
    let started = Instant::now();
    let rules: Vec<SectionRule> = sections.iter().flat_map(|s| s.rules.clone()).collect();
    let grouping = group(model, ask.request, ask.base_key, &rules).await;
    let mut tokens = grouping.tokens;
    let mut drafts = Vec::new();
    let mut failed = Vec::new();
    let total = grouping.decisions.len();
    for (n, planned) in grouping.decisions.iter().enumerate() {
        match draft(
            model,
            runtime,
            ask.request,
            ask.contract,
            &rules,
            planned,
            sources,
            ask.attempts,
            ask.drafts,
        )
        .await
        {
            Ok(done) => {
                tokens += done.drafted.tokens;
                on(n + 1, total, Ok(&done));
                drafts.push(done);
            }
            Err(err) => {
                let fail = FailedDecision {
                    planned: planned.clone(),
                    error: err.to_string(),
                };
                on(n + 1, total, Err(&fail));
                failed.push(fail);
            }
        }
    }
    let coverage = coverage(sections, &grouping, &drafts);
    Plan {
        grouping,
        drafts,
        failed,
        coverage,
        tokens,
        elapsed: started.elapsed(),
    }
}

#[cfg(test)]
mod tests;
