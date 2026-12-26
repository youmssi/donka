//! Rules found section by section, and the data agreed before drafting (DNK-122, ADR-015).
//!
//! A request holds many pages, and asking a model for a whole decision at once is where accuracy
//! is lost. So each section is read alone: the model returns the rules it states (condition,
//! action, the section it comes from) and the data they use, or says it states none. The data
//! from every section is then merged into one list (name, type, unit, values, sections) that an
//! editor corrects and confirms; it becomes the input contract the proposal is drafted with.
//! A manual of any length is read whole: a long section is read in parts, and every call and
//! token is counted.

use donka_model::{Client, JsonRequest, ModelError, Tokens};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::time::{Duration, Instant};

use crate::proposal::Source;

/// The most characters of a section sent in one call; a longer section is read in parts.
pub const MAX_PART_CHARS: usize = 12_000;
/// A section with fewer letters than this (a title, a page number) is not sent: it holds no rule.
pub const MIN_SECTION_LETTERS: usize = 30;
/// The most data an editor confirms for one reading.
pub const MAX_FIELDS: usize = 200;

/// A rule a section states.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SectionRule {
    /// When it applies, in the section's words: "the applicant is under 21".
    pub condition: String,
    /// What follows: "decline", "refer to the committee", "the maximum is 10 000 000 GNF".
    pub action: String,
    /// The section it comes from, as `document#section`.
    pub source: String,
}

/// One piece of data a section's rules use, as the model named it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DataUse {
    /// A dotted field name for the request: `applicant.age`.
    pub name: String,
    /// `number`, `integer`, `string`, `boolean` or `date`.
    #[serde(rename = "type")]
    pub kind: String,
    /// The unit, when there is one: `GNF`, `months`, `years`.
    #[serde(default)]
    pub unit: Option<String>,
    /// The values it takes, when the section lists them.
    #[serde(default)]
    pub values: Vec<String>,
    /// What it is, in a few words.
    #[serde(default)]
    pub description: String,
}

/// What one section gave.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SectionRead {
    /// `document#section`.
    pub reference: String,
    pub heading: Option<String>,
    pub rules: Vec<SectionRule>,
    pub data: Vec<DataUse>,
    /// Too short to hold a rule, so it was not sent.
    #[serde(default)]
    pub skipped: bool,
    /// Why the model's answer for it could not be used; the rest of the reading goes on.
    #[serde(default)]
    pub error: Option<String>,
}

/// One field of the merged list: what an editor confirms.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DataField {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(default)]
    pub values: Vec<String>,
    #[serde(default)]
    pub description: String,
    /// The sections that use it, as `document#section`.
    #[serde(default)]
    pub sections: Vec<String>,
}

/// A whole reading: what each section gave, the merged data and what it cost.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reading {
    pub sections: Vec<SectionRead>,
    pub data: Vec<DataField>,
    pub calls: u32,
    pub model: String,
    #[serde(skip)]
    pub tokens: Tokens,
    #[serde(skip)]
    pub elapsed: Duration,
}

impl Reading {
    /// The rules found, in the order of the sections.
    pub fn rules(&self) -> impl Iterator<Item = &SectionRule> {
        self.sections.iter().flat_map(|s| &s.rules)
    }
}

/// How far a reading has gone: sections read of all, calls made, tokens used.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Progress {
    pub read: u32,
    pub total: u32,
    pub calls: u32,
    pub tokens: Tokens,
}

const TYPES: [&str; 5] = ["number", "integer", "string", "boolean", "date"];

/// The JSON Schema of one section's answer.
pub fn schema() -> Value {
    let text = json!({ "type": "string" });
    json!({
        "type": "object",
        "required": ["rules", "data"],
        "properties": {
            "rules": {
                "type": "array",
                "items": {
                    "type": "object",
                    "required": ["condition", "action"],
                    "properties": { "condition": text, "action": text }
                }
            },
            "data": {
                "type": "array",
                "items": {
                    "type": "object",
                    "required": ["name", "type", "description"],
                    "properties": {
                        "name": text,
                        "type": { "type": "string", "enum": TYPES },
                        "unit": text,
                        "values": { "type": "array", "items": text },
                        "description": text
                    }
                }
            }
        }
    })
}

/// What the model is told for every section.
pub const SYSTEM: &str = r#"You read one section of a lender's policy or procedure, alone, to find the business rules it states and the data those rules use.

A rule says what happens when a condition holds: its "condition" and its "action", each in a short sentence that keeps the section's numbers, units and words exactly ("the applicant is under 21" / "decline"; "the monthly income is from 1 500 000 to 3 000 000 GNF" / "the maximum amount is 10 000 000 GNF"). A table is a list of rules, one per row. Write only rules the section states; a definition, a purpose or a contact is not a rule. A section that states no rule answers an empty "rules" list.

"data" lists every input the rules read from a request, once each: a dotted camelCase field name grouped by what it describes (applicant.age, applicant.monthlyIncome, loan.amount, business.yearsTrading), its type (number, integer, string, boolean or date), its unit when there is one, the values it takes when the section lists them, and a short description. Reuse a name from the known data when it is the same thing. Do not list what the rules decide (the decision, a maximum amount), only what they read."#;

/// The prompt for one part of one section, with the data names found so far.
pub fn prompt(
    source: &Source,
    part: &str,
    of: Option<(usize, usize)>,
    known: &[DataField],
) -> String {
    let mut text = String::new();
    if !known.is_empty() {
        text.push_str("Known data, from the sections read before:\n");
        for field in known {
            let _ = writeln!(
                text,
                "- {} ({}): {}",
                field.name, field.kind, field.description
            );
        }
        text.push('\n');
    }
    let _ = writeln!(
        text,
        "Section [{}] {}{}{}",
        source.reference(),
        source.section.heading.as_deref().unwrap_or("(no heading)"),
        source
            .section
            .page
            .map(|page| format!(" (page {page})"))
            .unwrap_or_default(),
        of.map(|(n, total)| format!(", part {n} of {total}"))
            .unwrap_or_default()
    );
    text.push_str(part);
    text.push('\n');
    text
}

/// Splits a section's text into parts of at most [`MAX_PART_CHARS`], at paragraph or line ends
/// where it can.
pub fn parts(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    for line in text.split_inclusive('\n') {
        if current.len() + line.len() > MAX_PART_CHARS && !current.is_empty() {
            parts.push(std::mem::take(&mut current));
        }
        if line.len() > MAX_PART_CHARS {
            let mut rest = line;
            while rest.len() > MAX_PART_CHARS {
                let mut cut = MAX_PART_CHARS;
                while !rest.is_char_boundary(cut) {
                    cut -= 1;
                }
                parts.push(rest[..cut].to_owned());
                rest = &rest[cut..];
            }
            current.push_str(rest);
        } else {
            current.push_str(line);
        }
    }
    if !current.trim().is_empty() || parts.is_empty() {
        parts.push(current);
    }
    parts
}

#[derive(Deserialize)]
struct Answer {
    rules: Vec<RuleAnswer>,
    #[serde(default)]
    data: Vec<DataUse>,
}

#[derive(Deserialize)]
struct RuleAnswer {
    condition: String,
    action: String,
}

/// A field name compared across sections: case, separators and accents aside.
pub fn key(name: &str) -> String {
    name.chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_lowercase()
}

/// A name as a request field: dotted parts of letters and digits, camelCase kept.
fn clean_name(name: &str) -> Option<String> {
    let parts: Vec<String> = name
        .split('.')
        .map(|part| {
            part.chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect::<String>()
        })
        .filter(|part| !part.is_empty())
        .collect();
    let first = parts.first()?;
    if first.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        return None;
    }
    Some(parts.join("."))
}

/// Merges what every section said about the data into one list, in the order first met: the
/// same name (case and separators aside) is one field, with every section that uses it, its
/// values together, and the first type, unit and description given.
pub fn merge(sections: &[SectionRead]) -> Vec<DataField> {
    let mut fields: Vec<DataField> = Vec::new();
    let mut by_key: BTreeMap<String, usize> = BTreeMap::new();
    for section in sections {
        for data in &section.data {
            let Some(name) = clean_name(&data.name) else {
                continue;
            };
            let kind = if TYPES.contains(&data.kind.as_str()) {
                data.kind.clone()
            } else {
                "string".to_owned()
            };
            let index = *by_key.entry(key(&name)).or_insert_with(|| {
                fields.push(DataField {
                    name: name.clone(),
                    kind,
                    unit: None,
                    values: Vec::new(),
                    description: String::new(),
                    sections: Vec::new(),
                });
                fields.len() - 1
            });
            let field = &mut fields[index];
            if field.unit.is_none() {
                field.unit = data.unit.clone().filter(|u| !u.trim().is_empty());
            }
            if field.description.is_empty() {
                field.description = data.description.trim().to_owned();
            }
            for value in &data.values {
                let value = value.trim();
                if !value.is_empty() && !field.values.iter().any(|v| v == value) {
                    field.values.push(value.to_owned());
                }
            }
            if !field.sections.contains(&section.reference) {
                field.sections.push(section.reference.clone());
            }
        }
    }
    fields
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum FieldsError {
    #[error("confirm 1 to {MAX_FIELDS} fields")]
    Count,
    #[error("`{0}` is not a field name: dotted parts of letters and digits")]
    Name(String),
    #[error("`{0}` is listed twice")]
    Duplicate(String),
    #[error("`{0}` has no type of number, integer, string, boolean or date")]
    Type(String),
    #[error("`{0}` is both a field and a group of fields")]
    Clash(String),
}

/// Checks the list an editor confirms: names that make a request, each once, with a known type.
pub fn check_fields(fields: &[DataField]) -> Result<(), FieldsError> {
    if fields.is_empty() || fields.len() > MAX_FIELDS {
        return Err(FieldsError::Count);
    }
    let mut seen: BTreeMap<String, &str> = BTreeMap::new();
    for field in fields {
        if clean_name(&field.name).as_deref() != Some(field.name.as_str()) {
            return Err(FieldsError::Name(field.name.clone()));
        }
        if !TYPES.contains(&field.kind.as_str()) {
            return Err(FieldsError::Type(field.name.clone()));
        }
        if seen.insert(key(&field.name), &field.name).is_some() {
            return Err(FieldsError::Duplicate(field.name.clone()));
        }
    }
    for field in fields {
        let group = format!("{}.", field.name);
        if let Some(other) = fields.iter().find(|f| f.name.starts_with(&group)) {
            return Err(FieldsError::Clash(other.name.clone()));
        }
    }
    Ok(())
}

/// The input contract of the confirmed fields: a JSON Schema with a property per field, nested
/// by the dotted name, each required, its unit and values said in its description, and the
/// description as the form's label.
pub fn contract(fields: &[DataField]) -> Value {
    let mut root = Map::new();
    for field in fields {
        let parts: Vec<&str> = field.name.split('.').collect();
        let mut node = &mut root;
        for part in &parts[..parts.len() - 1] {
            let entry = node
                .entry((*part).to_owned())
                .or_insert_with(|| json!({ "type": "object", "required": [], "properties": {} }));
            node = entry["properties"]
                .as_object_mut()
                .expect("a group has properties");
        }
        let leaf = parts[parts.len() - 1];
        let (kind, format) = match field.kind.as_str() {
            "date" => ("string", Some("date")),
            other => (other, None),
        };
        let mut property = json!({ "type": kind });
        if let Some(format) = format {
            property["format"] = json!(format);
        }
        if !field.values.is_empty() && kind == "string" {
            property["enum"] = json!(field.values);
        }
        let mut description = field.description.clone();
        if let Some(unit) = &field.unit {
            let _ = write!(description, " ({unit})");
        }
        if !description.trim().is_empty() {
            property["description"] = json!(description.trim());
            property["x-donka"] = json!({ "label": { "en": field.description.trim() } });
        }
        node.insert(leaf.to_owned(), property);
    }
    fn required(properties: &mut Map<String, Value>) -> Value {
        let names: Vec<String> = properties.keys().cloned().collect();
        for value in properties.values_mut() {
            if let Some(inner) = value.get_mut("properties").and_then(Value::as_object_mut) {
                let inner_required = required(inner);
                value["required"] = inner_required;
            }
        }
        json!(names)
    }
    let names = required(&mut root);
    json!({ "type": "object", "required": names, "properties": root })
}

/// Reads every section of `sources` with `model`, one call per section part, the data found so
/// far given with each so names are reused. A section the model fails on is recorded with its
/// error and the reading goes on. `on` hears the progress after each section.
pub async fn read(
    model: &Client,
    sources: &[Source],
    on: &mut (dyn FnMut(Progress) + Send),
) -> Result<Reading, ModelError> {
    let started = Instant::now();
    let schema = schema();
    let mut progress = Progress {
        total: u32::try_from(sources.len()).unwrap_or(u32::MAX),
        ..Progress::default()
    };
    let mut sections: Vec<SectionRead> = Vec::new();
    let mut known: Vec<DataField> = Vec::new();
    let mut model_name = model.settings().model.clone();
    let mut failing = 0u32;
    for source in sources {
        let reference = source.reference();
        let mut read = SectionRead {
            reference: reference.clone(),
            heading: source.section.heading.clone(),
            rules: Vec::new(),
            data: Vec::new(),
            skipped: false,
            error: None,
        };
        let letters = source
            .section
            .text
            .chars()
            .filter(|c| c.is_alphanumeric())
            .count();
        if letters < MIN_SECTION_LETTERS {
            read.skipped = true;
        } else {
            let parts = parts(&source.section.text);
            let count = parts.len();
            for (n, part) in parts.iter().enumerate() {
                let of = (count > 1).then_some((n + 1, count));
                let text = prompt(source, part, of, &known);
                progress.calls += 1;
                let answer = model
                    .ask_json(&JsonRequest {
                        system: SYSTEM,
                        prompt: &text,
                        schema: &schema,
                        name: "section",
                        attempts: 2,
                    })
                    .await;
                match answer {
                    Ok(answer) => {
                        failing = 0;
                        progress.tokens += answer.tokens;
                        model_name = answer.model;
                        match serde_json::from_value::<Answer>(answer.value) {
                            Ok(found) => {
                                read.rules.extend(found.rules.into_iter().filter_map(|r| {
                                    let condition = r.condition.trim().to_owned();
                                    let action = r.action.trim().to_owned();
                                    (!action.is_empty()).then(|| SectionRule {
                                        condition,
                                        action,
                                        source: reference.clone(),
                                    })
                                }));
                                read.data.extend(found.data);
                            }
                            Err(err) => read.error = Some(err.to_string()),
                        }
                    }
                    Err(err) => {
                        // An endpoint that fails three calls in a row is down, not struggling
                        // with one section.
                        failing += 1;
                        if failing >= 3 {
                            return Err(err);
                        }
                        read.error = Some(err.to_string());
                    }
                }
            }
        }
        sections.push(read);
        known = merge(&sections);
        progress.read += 1;
        on(progress);
    }
    let data = merge(&sections);
    Ok(Reading {
        sections,
        data,
        calls: progress.calls,
        model: model_name,
        tokens: progress.tokens,
        elapsed: started.elapsed(),
    })
}

/// What a proposal is drafted with once an editor confirmed a reading: the contract and the
/// rules found, each with its section.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Agreed {
    pub contract: Value,
    pub rules: Vec<SectionRule>,
}

impl Agreed {
    /// The fields the contract asks for, as dotted names.
    pub fn fields(&self) -> Vec<String> {
        fn walk(prefix: &str, schema: &Value, out: &mut Vec<String>) {
            if let Some(properties) = schema["properties"].as_object() {
                for (name, inner) in properties {
                    let path = if prefix.is_empty() {
                        name.clone()
                    } else {
                        format!("{prefix}.{name}")
                    };
                    if inner["type"] == "object" {
                        walk(&path, inner, out);
                    } else {
                        out.push(path);
                    }
                }
            }
        }
        let mut out = Vec::new();
        walk("", &self.contract, &mut out);
        out
    }
}

#[cfg(test)]
mod tests;
