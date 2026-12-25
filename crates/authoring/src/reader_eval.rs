//! How well each document reader reads what banks hold (DNK-121, ADR-015): a table-heavy policy
//! with text, a scanned procedure with no text and a photographed page, each with the facts and
//! table rows a reader must give back (`eval/documents/documents.json`).
//!
//! No language model drafts anything here: the measure is the reading alone, the step every rule
//! rests on. `donka-admin reader-eval` runs it for Studio and for each reader the installation
//! configures; CI runs it with a Docling service.

use crate::reader::Readers;
use crate::split::Format;
use serde::{Deserialize, Serialize};
use std::time::Instant;

/// One document and what reading it must give back.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Expected {
    pub file: String,
    pub about: String,
    pub pages: u32,
    /// Tables a reader that keeps tables gives back as Markdown tables.
    pub tables: usize,
    /// Text that must be found, whitespace and case aside.
    pub facts: Vec<String>,
    /// Table rows that must be found as rows: the cells in order on one line.
    pub rows: Vec<Vec<String>>,
}

#[derive(Debug, Deserialize)]
struct Set {
    documents: Vec<Expected>,
}

/// A document of the set with its bytes.
pub type Loaded = (Expected, Vec<u8>);

/// The set kept with the code, built into the binary.
pub fn built_in() -> Vec<Loaded> {
    let set: Set = serde_json::from_slice(include_bytes!("../eval/documents/documents.json"))
        .unwrap_or(Set {
            documents: Vec::new(),
        });
    set.documents
        .into_iter()
        .filter_map(|expected| {
            let bytes: &[u8] = match expected.file.as_str() {
                "tables/policy.pdf" => include_bytes!("../eval/documents/tables/policy.pdf"),
                "scanned/policy.pdf" => include_bytes!("../eval/documents/scanned/policy.pdf"),
                "photo/page.jpg" => include_bytes!("../eval/documents/photo/page.jpg"),
                _ => return None,
            };
            Some((expected, bytes.to_vec()))
        })
        .collect()
}

/// One document as one reader configuration read it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentResult {
    pub file: String,
    /// Who read it, when it was read.
    pub read_by: Option<String>,
    /// Why it was not read.
    pub error: Option<String>,
    pub facts_found: usize,
    pub facts: usize,
    pub rows_found: usize,
    pub rows: usize,
    pub tables_found: usize,
    pub tables: usize,
    pub pages: usize,
    pub flagged_pages: usize,
    pub seconds: f64,
}

/// One reader configuration over the set.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReaderResult {
    /// `studio`, `docling` or `vision`: the reader added to Studio's own.
    pub reader: String,
    pub documents: Vec<DocumentResult>,
}

impl ReaderResult {
    pub fn facts(&self) -> (usize, usize) {
        self.documents
            .iter()
            .fold((0, 0), |(f, t), d| (f + d.facts_found, t + d.facts))
    }

    pub fn rows(&self) -> (usize, usize) {
        self.documents
            .iter()
            .fold((0, 0), |(f, t), d| (f + d.rows_found, t + d.rows))
    }
}

/// Every configuration measured.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub readers: Vec<ReaderResult>,
}

/// Text compared whitespace and case aside: a reader may break a line or use a non-breaking
/// space in a number.
fn normal(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .collect::<String>()
        .split(' ')
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
        .replace(['’', '‘'], "'")
}

/// The Markdown tables in `text`: one per header separator line (`|---|---|`).
fn tables(text: &str) -> usize {
    text.lines()
        .filter(|line| {
            let line = line.trim();
            line.starts_with('|')
                && line.contains("---")
                && line.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '))
        })
        .count()
}

/// Whether a Markdown table line holds `cells`, in order, each in a cell of its own.
fn has_row(text: &str, cells: &[String]) -> bool {
    text.lines().any(|line| {
        if !line.trim_start().starts_with('|') {
            return false;
        }
        let found: Vec<String> = line.split('|').map(normal).collect();
        let mut at = 0;
        cells.iter().all(|cell| {
            let cell = normal(cell);
            match found[at..].iter().position(|f| *f == cell) {
                Some(i) => {
                    at += i + 1;
                    true
                }
                None => false,
            }
        })
    })
}

/// Reads each document with `readers` and measures what came back.
pub async fn measure(readers: &Readers, reader: &str, set: &[Loaded]) -> ReaderResult {
    let mut documents = Vec::new();
    for (expected, bytes) in set {
        let started = Instant::now();
        let name = expected.file.rsplit('/').next().unwrap_or(&expected.file);
        let read = match Format::detect(name, bytes) {
            Some(format) => readers
                .read(format, name, bytes)
                .await
                .map_err(|err| err.to_string()),
            None => Err("not a known format".to_owned()),
        };
        let seconds = started.elapsed().as_secs_f64();
        let mut result = DocumentResult {
            file: expected.file.clone(),
            read_by: None,
            error: None,
            facts_found: 0,
            facts: expected.facts.len(),
            rows_found: 0,
            rows: expected.rows.len(),
            tables_found: 0,
            tables: expected.tables,
            pages: 0,
            flagged_pages: 0,
            seconds,
        };
        match read {
            Ok(reading) => {
                let text: String = reading
                    .sections
                    .iter()
                    .map(|s| format!("{}\n{}\n", s.heading.as_deref().unwrap_or(""), s.text))
                    .collect();
                let flat = normal(&text);
                result.read_by = Some(reading.read_by.as_str().to_owned());
                result.facts_found = expected
                    .facts
                    .iter()
                    .filter(|fact| flat.contains(&normal(fact)))
                    .count();
                result.rows_found = expected
                    .rows
                    .iter()
                    .filter(|row| has_row(&text, row))
                    .count();
                result.tables_found = tables(&text);
                result.pages = reading.pages.len();
                result.flagged_pages = reading.pages.iter().filter(|p| p.flagged).count();
            }
            Err(error) => result.error = Some(error),
        }
        documents.push(result);
    }
    ReaderResult {
        reader: reader.to_owned(),
        documents,
    }
}

fn share(found: usize, total: usize) -> String {
    if total == 0 {
        "-".to_owned()
    } else {
        format!("{found}/{total}")
    }
}

impl Report {
    /// The measures as a plain table, one line per reader and document.
    pub fn table(&self) -> String {
        let mut out = String::from(
            "reader   document             read by  facts  rows  tables  pages  flagged  seconds\n",
        );
        for reader in &self.readers {
            for d in &reader.documents {
                out.push_str(&format!(
                    "{:<8} {:<20} {:<8} {:>5}  {:>4}  {:>6}  {:>5}  {:>7}  {:>7.1}{}\n",
                    reader.reader,
                    d.file,
                    d.read_by.as_deref().unwrap_or("-"),
                    share(d.facts_found, d.facts),
                    share(d.rows_found, d.rows),
                    share(d.tables_found, d.tables),
                    d.pages,
                    d.flagged_pages,
                    d.seconds,
                    d.error
                        .as_deref()
                        .map(|e| format!("  ({e})"))
                        .unwrap_or_default(),
                ));
            }
            let (f, ft) = reader.facts();
            let (r, rt) = reader.rows();
            out.push_str(&format!(
                "{:<8} {:<20} {:<8} {:>5}  {:>4}\n",
                reader.reader,
                "all",
                "",
                share(f, ft),
                share(r, rt)
            ));
        }
        out
    }
}

#[cfg(test)]
mod tests;
