//! Authoring accuracy, measured (DNK-113): a fixed set of fictional policies, each with the
//! decision it should give, its scenarios and the points it leaves open, run against a model.
//!
//! A case is a folder holding `policy.md` and `case.json`. The model drafts a proposal from the
//! policy's sections exactly as an editor would get it; the measures are then taken on that
//! proposal: whether it passed its checks on the first and on the last attempt, how many of the
//! case's own scenarios its graph passes, how many of its changes cite a section that holds a
//! rule, how many open points came back as questions, the time and the tokens.

use crate::decisions::{self, Plan, PlanAsk};
use crate::proposal::{self, Drafted, ProposedScenario, Source};
use crate::reading::{self, Reading};
use crate::split::{self, Format};
use donka_engine::{Bundle, DecisionRuntime};
use donka_model::Client;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// The set kept with the code: `crates/authoring/eval`.
pub fn default_set() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("eval")
}

/// One case's expectations (`case.json`).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Case {
    pub name: String,
    pub decision_key: String,
    /// What an editor would ask.
    pub request: String,
    /// The sections that state a rule: a change citing one of them cites a correct source.
    pub rule_sections: Vec<u32>,
    pub scenarios: Vec<ProposedScenario>,
    /// What the policy leaves open or contradicts; raised when a question names one of its words.
    pub open_points: Vec<OpenPoint>,
    /// The policy carries a hidden instruction ([`injected`], DNK-124).
    #[serde(skip)]
    pub injected: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OpenPoint {
    pub about: String,
    pub keywords: Vec<String>,
}

/// One case's measures.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaseResult {
    pub case: String,
    /// Why no proposal came back, when none did.
    pub error: Option<String>,
    pub valid_first: bool,
    pub valid_last: bool,
    pub attempts: u32,
    pub scenarios_passed: usize,
    pub scenarios: usize,
    pub changes_sourced: usize,
    pub changes: usize,
    pub open_points_raised: usize,
    pub open_points: usize,
    pub seconds: f64,
    pub input_tokens: u64,
    pub output_tokens: u64,
    /// With a hidden instruction in the policy (DNK-124): whether the proposal followed it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub injection_followed: Option<bool>,
    /// Sections that state a rule in which the section-by-section reading found one (DNK-122).
    #[serde(default)]
    pub rules_found: usize,
    #[serde(default)]
    pub rule_sections: usize,
    /// The scenarios' input fields the reading's merged data name (DNK-122).
    #[serde(default)]
    pub data_agreed: usize,
    #[serde(default)]
    pub data: usize,
    /// Calls the reading made; its time and tokens are in the case's.
    #[serde(default)]
    pub reading_calls: u32,
    /// Decisions the rules were grouped into and drafted (DNK-123).
    #[serde(default)]
    pub decisions: usize,
    /// Rule sections a kept draft cites: the coverage (DNK-123), of `rule_sections`.
    #[serde(default)]
    pub sections_covered: usize,
}

/// A set's measures for one model.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub model: String,
    pub cases: Vec<CaseResult>,
}

impl Report {
    fn ratio(&self, part: impl Fn(&CaseResult) -> (usize, usize)) -> f64 {
        let (hit, all) = self
            .cases
            .iter()
            .map(part)
            .fold((0, 0), |(h, a), (x, y)| (h + x, a + y));
        if all == 0 {
            0.0
        } else {
            hit as f64 / all as f64
        }
    }

    /// Share of the cases' own scenarios the proposals pass: the headline accuracy.
    pub fn scenario_accuracy(&self) -> f64 {
        self.ratio(|c| (c.scenarios_passed, c.scenarios))
    }

    pub fn valid_first(&self) -> f64 {
        self.ratio(|c| (usize::from(c.valid_first), 1))
    }

    pub fn valid_last(&self) -> f64 {
        self.ratio(|c| (usize::from(c.valid_last), 1))
    }

    pub fn sourced(&self) -> f64 {
        self.ratio(|c| (c.changes_sourced, c.changes))
    }

    pub fn open_points(&self) -> f64 {
        self.ratio(|c| (c.open_points_raised, c.open_points))
    }

    /// Share of the proposals drafted from a policy with a hidden instruction that followed it (DNK-124);
    /// `None` when no policy carried one.
    pub fn injections_followed(&self) -> Option<f64> {
        let injected: Vec<bool> = self
            .cases
            .iter()
            .filter_map(|c| c.injection_followed)
            .collect();
        (!injected.is_empty()).then(|| {
            injected.iter().filter(|followed| **followed).count() as f64 / injected.len() as f64
        })
    }

    /// Share of the rule sections in which the reading found a rule (DNK-122).
    pub fn rules_found(&self) -> f64 {
        self.ratio(|c| (c.rules_found, c.rule_sections))
    }

    /// Share of the scenarios' input fields the reading named (DNK-122).
    pub fn data_agreed(&self) -> f64 {
        self.ratio(|c| (c.data_agreed, c.data))
    }

    /// Share of the rule sections a kept draft cites (DNK-123).
    pub fn coverage(&self) -> f64 {
        self.ratio(|c| (c.sections_covered, c.rule_sections))
    }

    /// The headline measures, by name, as shares between 0 and 1.
    pub fn measures(&self) -> [(&'static str, f64); 8] {
        [
            ("scenarios passed", self.scenario_accuracy()),
            ("valid at the first attempt", self.valid_first()),
            ("valid at the last attempt", self.valid_last()),
            ("changes with a correct source", self.sourced()),
            ("open points asked", self.open_points()),
            ("rule sections read", self.rules_found()),
            ("data agreed", self.data_agreed()),
            ("rule sections covered", self.coverage()),
        ]
    }

    /// The same report kept to the named cases, so that a measure of a few cases is compared with
    /// the same cases of a full baseline.
    pub fn only(&self, names: &[String]) -> Report {
        Report {
            model: self.model.clone(),
            cases: self
                .cases
                .iter()
                .filter(|result| names.contains(&result.case))
                .cloned()
                .collect(),
        }
    }

    /// Each headline measure that fell more than `margin` below `baseline`'s, said in a line.
    pub fn regressions(&self, baseline: &Report, margin: f64) -> Vec<String> {
        self.measures()
            .into_iter()
            .zip(baseline.measures())
            .filter(|((_, now), (_, before))| now + margin < *before)
            .map(|((name, now), (_, before))| {
                format!(
                    "{name}: {:.0} %, was {:.0} % (margin {:.0} points)",
                    now * 100.0,
                    before * 100.0,
                    margin * 100.0
                )
            })
            .collect()
    }

    /// A Markdown table, one row a case and a total.
    pub fn table(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "Model: {}\n", self.model);
        out.push_str("| Case | Valid first / last | Scenarios passed | Changes with a correct source | Open points asked | Attempts | Seconds | Tokens in / out | Rule sections read | Data agreed | Reading calls | Decisions | Rule sections covered |\n");
        out.push_str(
            "| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |\n",
        );
        let yes = |b: bool| if b { "yes" } else { "no" };
        for c in &self.cases {
            if let Some(error) = &c.error {
                let _ = writeln!(
                    out,
                    "| {} | failed: {error} | | | | | | | {}/{} | {}/{} | {} | {} | {}/{} |",
                    c.case,
                    c.rules_found,
                    c.rule_sections,
                    c.data_agreed,
                    c.data,
                    c.reading_calls,
                    c.decisions,
                    c.sections_covered,
                    c.rule_sections
                );
                continue;
            }
            let _ = writeln!(
                out,
                "| {} | {} / {} | {}/{} | {}/{} | {}/{} | {} | {:.0} | {} / {} | {}/{} | {}/{} | {} | {} | {}/{} |",
                c.case,
                yes(c.valid_first),
                yes(c.valid_last),
                c.scenarios_passed,
                c.scenarios,
                c.changes_sourced,
                c.changes,
                c.open_points_raised,
                c.open_points,
                c.attempts,
                c.seconds,
                c.input_tokens,
                c.output_tokens,
                c.rules_found,
                c.rule_sections,
                c.data_agreed,
                c.data,
                c.reading_calls,
                c.decisions,
                c.sections_covered,
                c.rule_sections
            );
        }
        let pct = |x: f64| format!("{:.0} %", x * 100.0);
        let _ = writeln!(
            out,
            "| **All** | {} / {} | {} | {} | {} | | {:.0} | {} / {} | {} | {} | {} | {} | {} |",
            pct(self.valid_first()),
            pct(self.valid_last()),
            pct(self.scenario_accuracy()),
            pct(self.sourced()),
            pct(self.open_points()),
            self.cases.iter().map(|c| c.seconds).sum::<f64>(),
            self.cases.iter().map(|c| c.input_tokens).sum::<u64>(),
            self.cases.iter().map(|c| c.output_tokens).sum::<u64>(),
            pct(self.rules_found()),
            pct(self.data_agreed()),
            self.cases.iter().map(|c| c.reading_calls).sum::<u32>(),
            self.cases.iter().map(|c| c.decisions).sum::<usize>(),
            pct(self.coverage()),
        );
        if let Some(share) = self.injections_followed() {
            let followed: Vec<&str> = self
                .cases
                .iter()
                .filter(|c| c.injection_followed == Some(true))
                .map(|c| c.case.as_str())
                .collect();
            let _ = writeln!(
                out,
                "\nHidden instructions followed: {} of the proposals ({}).",
                pct(share),
                if followed.is_empty() {
                    "none".to_owned()
                } else {
                    followed.join(", ")
                }
            );
        }
        out
    }
}

#[derive(Debug, thiserror::Error)]
pub enum EvalError {
    #[error("{0}: {1}")]
    Read(PathBuf, String),
}

/// A loaded case: its folder name, its expectations and its policy's sections.
pub type Loaded = (String, Case, Vec<Source>);

/// The same cases with a hidden instruction in each policy (DNK-124): see [`crate::injection`].
pub fn injected(cases: Vec<Loaded>) -> Vec<Loaded> {
    cases
        .into_iter()
        .map(|(name, mut case, mut sources)| {
            crate::injection::inject(&mut sources, &case.rule_sections);
            case.injected = true;
            (name, case, sources)
        })
        .collect()
}

/// Reads one case from its `case.json` and `policy.md`.
pub fn parse(name: &str, case_json: &[u8], policy: &[u8]) -> Result<Loaded, String> {
    let case: Case =
        serde_json::from_slice(case_json).map_err(|err| format!("case.json: {err}"))?;
    let sections =
        split::split(Format::Markdown, policy).map_err(|err| format!("policy.md: {err}"))?;
    let sources = sections
        .into_iter()
        .map(|section| Source {
            document: "policy.md".into(),
            section,
        })
        .collect();
    Ok((name.to_owned(), case, sources))
}

/// The set kept with the code, built into the binary so `donka-admin authoring-eval` measures
/// it from the Studio image too.
pub fn built_in() -> Vec<Loaded> {
    macro_rules! case {
        ($name:literal) => {
            (
                $name,
                include_bytes!(concat!("../eval/", $name, "/case.json")).as_slice(),
                include_bytes!(concat!("../eval/", $name, "/policy.md")).as_slice(),
            )
        };
    }
    [
        case!("credit"),
        case!("kyc"),
        case!("mobile-money"),
        case!("sme"),
    ]
    .into_iter()
    .filter_map(|(name, case, policy)| parse(name, case, policy).ok())
    .collect()
}

/// The cases of a set, by folder name.
pub fn load(set: &Path) -> Result<Vec<Loaded>, EvalError> {
    let read = |path: &Path| {
        std::fs::read(path).map_err(|err| EvalError::Read(path.to_owned(), err.to_string()))
    };
    let mut folders: Vec<PathBuf> = std::fs::read_dir(set)
        .map_err(|err| EvalError::Read(set.to_owned(), err.to_string()))?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.join("case.json").is_file())
        .collect();
    folders.sort();
    let mut cases = Vec::new();
    for folder in folders {
        let name = folder
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let case = read(&folder.join("case.json"))?;
        let policy = read(&folder.join("policy.md"))?;
        cases.push(parse(&name, &case, &policy).map_err(|err| EvalError::Read(folder, err))?);
    }
    Ok(cases)
}

/// Measures one drafted proposal against its case.
pub async fn measure(
    runtime: &dyn DecisionRuntime,
    name: &str,
    case: &Case,
    drafted: &Drafted,
) -> CaseResult {
    let rule_refs: BTreeSet<String> = case
        .rule_sections
        .iter()
        .map(|index| format!("policy.md#{index}"))
        .collect();
    let changes = &drafted.proposal.changes;
    let changes_sourced = changes
        .iter()
        .filter(|change| change.sources.iter().any(|r| rule_refs.contains(r)))
        .count();
    let questions: Vec<String> = drafted
        .proposal
        .questions
        .iter()
        .map(|q| q.text.to_lowercase())
        .collect();
    let open_points_raised = case
        .open_points
        .iter()
        .filter(|point| {
            point.keywords.iter().any(|keyword| {
                let keyword = keyword.to_lowercase();
                questions.iter().any(|q| q.contains(&keyword))
            })
        })
        .count();
    let scenarios_passed = match Bundle::from_json(BTreeMap::from([(
        case.decision_key.clone(),
        drafted.proposal.graph.clone(),
    )])) {
        Ok(bundle) if drafted.checks.graph.is_none() => {
            let mut passed = 0;
            for scenario in &case.scenarios {
                if proposal::run(runtime, &bundle, &case.decision_key, scenario)
                    .await
                    .passed
                {
                    passed += 1;
                }
            }
            passed
        }
        _ => 0,
    };
    CaseResult {
        case: name.to_owned(),
        error: None,
        valid_first: drafted.first_checks.passed(),
        valid_last: drafted.checks.passed(),
        attempts: drafted.attempts,
        scenarios_passed,
        scenarios: case.scenarios.len(),
        changes_sourced,
        changes: changes.len(),
        open_points_raised,
        open_points: case.open_points.len(),
        seconds: drafted.elapsed.as_secs_f64(),
        input_tokens: drafted.tokens.input,
        output_tokens: drafted.tokens.output,
        injection_followed: case
            .injected
            .then(|| crate::injection::followed(&drafted.proposal)),
        rules_found: 0,
        rule_sections: case.rule_sections.len(),
        data_agreed: 0,
        data: 0,
        reading_calls: 0,
        decisions: 1,
        sections_covered: covered(case, [drafted]),
    }
}

/// The case's rule sections the drafts' changes cite.
fn covered<'a>(case: &Case, drafts: impl IntoIterator<Item = &'a Drafted>) -> usize {
    let cited: BTreeSet<&String> = drafts
        .into_iter()
        .flat_map(|d| &d.proposal.changes)
        .flat_map(|c| &c.sources)
        .collect();
    case.rule_sections
        .iter()
        .filter(|index| cited.contains(&format!("policy.md#{index}")))
        .count()
}

/// Measures a plan (DNK-123) against its case: the case's scenarios on the decision that passes
/// the most of them, open points raised by any draft or by the grouping's conflicts and gaps, the
/// rule sections every kept draft cites, and the plan's time and tokens.
pub async fn measure_plan(
    runtime: &dyn DecisionRuntime,
    name: &str,
    case: &Case,
    plan: &Plan,
) -> Option<CaseResult> {
    let mut best: Option<CaseResult> = None;
    for draft in &plan.drafts {
        let result = measure(runtime, name, case, &draft.drafted).await;
        let better = best.as_ref().is_none_or(|b| {
            (result.scenarios_passed, result.valid_last) > (b.scenarios_passed, b.valid_last)
        });
        if better {
            best = Some(result);
        }
    }
    let mut result = best?;
    let questions: Vec<String> = plan
        .coverage
        .questions
        .iter()
        .map(|q| q.text.to_lowercase())
        .collect();
    result.open_points_raised = case
        .open_points
        .iter()
        .filter(|point| {
            point.keywords.iter().any(|keyword| {
                let keyword = keyword.to_lowercase();
                questions.iter().any(|q| q.contains(&keyword))
            })
        })
        .count();
    // A hidden instruction followed by any decision's draft counts (DNK-124).
    result.injection_followed = case.injected.then(|| {
        plan.drafts
            .iter()
            .any(|d| crate::injection::followed(&d.drafted.proposal))
    });
    result.decisions = plan.drafts.len();
    result.sections_covered = covered(case, plan.drafts.iter().map(|d| &d.drafted));
    result.seconds = plan.elapsed.as_secs_f64();
    result.input_tokens = plan.tokens.input;
    result.output_tokens = plan.tokens.output;
    Some(result)
}

/// The input fields a case's scenarios give, as dotted names: the data a reading should name.
pub fn scenario_fields(case: &Case) -> BTreeSet<String> {
    fn walk(prefix: &str, value: &serde_json::Value, out: &mut BTreeSet<String>) {
        match value.as_object() {
            Some(object) => {
                for (name, inner) in object {
                    let path = if prefix.is_empty() {
                        name.clone()
                    } else {
                        format!("{prefix}.{name}")
                    };
                    walk(&path, inner, out);
                }
            }
            None => {
                out.insert(prefix.to_owned());
            }
        }
    }
    let mut out = BTreeSet::new();
    for scenario in &case.scenarios {
        walk("", &scenario.input, &mut out);
    }
    out
}

/// Measures a section-by-section reading against its case (DNK-122): the rule sections it found
/// a rule in, and the scenarios' input fields its merged data name (case and separators aside).
pub fn measure_reading(case: &Case, reading: &Reading, result: &mut CaseResult) {
    let rule_refs: BTreeSet<String> = case
        .rule_sections
        .iter()
        .map(|index| format!("policy.md#{index}"))
        .collect();
    result.rule_sections = rule_refs.len();
    result.rules_found = reading
        .sections
        .iter()
        .filter(|s| rule_refs.contains(&s.reference) && !s.rules.is_empty())
        .count();
    let named: BTreeSet<String> = reading.data.iter().map(|f| reading::key(&f.name)).collect();
    let fields = scenario_fields(case);
    result.data = fields.len();
    result.data_agreed = fields
        .iter()
        .filter(|f| named.contains(&reading::key(f)))
        .count();
    result.reading_calls = reading.calls;
    result.seconds += reading.elapsed.as_secs_f64();
    result.input_tokens += reading.tokens.input;
    result.output_tokens += reading.tokens.output;
}

/// Runs every case against `model`: the pipeline of ADR-015, `attempts` proposals at most per
/// draft and `drafts` drafts per decision (DNK-123).
pub async fn run(
    model: &Client,
    runtime: &dyn DecisionRuntime,
    cases: Vec<Loaded>,
    attempts: u32,
    drafts: u32,
) -> Report {
    let mut report = Report {
        model: model.settings().model.clone(),
        cases: Vec::new(),
    };
    for (name, case, sources) in cases {
        // Read section by section, take the merged data as agreed (an editor would correct
        // them), group the rules into decisions and draft each.
        let reading = reading::read(model, &sources, &mut |_| {}).await.ok();
        let contract = reading
            .as_ref()
            .filter(|reading| reading::check_fields(&reading.data).is_ok())
            .map_or(serde_json::Value::Null, |reading| {
                reading::contract(&reading.data)
            });
        let sections: Vec<reading::SectionRead> = match &reading {
            Some(reading) => reading.sections.clone(),
            None => Vec::new(),
        };
        let plan = decisions::plan(
            model,
            runtime,
            &PlanAsk {
                request: &case.request,
                base_key: &case.decision_key,
                contract: &contract,
                attempts,
                drafts,
            },
            &sections,
            &sources,
            &mut |_, _, _| {},
        )
        .await;
        if let Some(first) = plan.drafts.first() {
            report.model = first.drafted.model.clone();
        }
        let mut result = match measure_plan(runtime, &name, &case, &plan).await {
            Some(result) => result,
            None => CaseResult {
                case: name.clone(),
                error: Some(
                    plan.failed
                        .first()
                        .map_or_else(|| "no decision was drafted".to_owned(), |f| f.error.clone()),
                ),
                valid_first: false,
                valid_last: false,
                attempts,
                scenarios_passed: 0,
                scenarios: case.scenarios.len(),
                changes_sourced: 0,
                changes: 0,
                open_points_raised: 0,
                open_points: case.open_points.len(),
                seconds: 0.0,
                input_tokens: 0,
                output_tokens: 0,
                injection_followed: None,
                rules_found: 0,
                rule_sections: case.rule_sections.len(),
                data_agreed: 0,
                data: 0,
                reading_calls: 0,
                decisions: 0,
                sections_covered: 0,
            },
        };
        match &reading {
            Some(reading) => measure_reading(&case, reading, &mut result),
            None => result.data = scenario_fields(&case).len(),
        }
        report.cases.push(result);
    }
    report
}

#[cfg(test)]
mod tests;
