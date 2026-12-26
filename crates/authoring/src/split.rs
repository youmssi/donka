//! Reads an uploaded document into sections, each with its heading and page where the format
//! has them, so a proposed rule can cite the paragraph it comes from (DNK-110).
//!
//! PDF text is read page by page; a PDF without text (a scan) is refused rather than read
//! wrong. DOCX paragraphs styled as headings start a section, and page breaks count pages.
//! Markdown headings start a section. Plain text is split at its blank-line paragraphs, with
//! numbered lines ("3.2 Income") read as headings. A picture (PNG, JPEG) has no text of its own:
//! a document reader reads it (DNK-121, [`crate::reader`]).

use std::io::{Cursor, Read};

/// The most text one document may hold once read, so a huge file cannot fill the database.
pub const MAX_TEXT_CHARS: usize = 2_000_000;
/// Below this many letters in the whole PDF, it is taken as a scan.
const MIN_PDF_TEXT_CHARS: usize = 40;
/// A heading is short.
const MAX_HEADING_CHARS: usize = 120;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Pdf,
    Docx,
    Markdown,
    Text,
    /// A photographed or scanned page (PNG or JPEG).
    Image,
}

impl Format {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pdf => "pdf",
            Self::Docx => "docx",
            Self::Markdown => "markdown",
            Self::Text => "text",
            Self::Image => "image",
        }
    }

    /// The picture's media type, for an image.
    pub fn media_type(name: &str, bytes: &[u8]) -> Option<&'static str> {
        let _ = name;
        if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
            Some("image/png")
        } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
            Some("image/jpeg")
        } else {
            None
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        [
            Self::Pdf,
            Self::Docx,
            Self::Markdown,
            Self::Text,
            Self::Image,
        ]
        .into_iter()
        .find(|format| format.as_str() == text)
    }

    /// The format a file's name and first bytes say; `None` for anything else.
    pub fn detect(name: &str, bytes: &[u8]) -> Option<Self> {
        let lower = name.to_ascii_lowercase();
        let extension = lower.rsplit_once('.').map(|(_, ext)| ext)?;
        match extension {
            "pdf" if bytes.starts_with(b"%PDF-") => Some(Self::Pdf),
            "docx" if bytes.starts_with(b"PK\x03\x04") => Some(Self::Docx),
            "md" | "markdown" if std::str::from_utf8(bytes).is_ok() => Some(Self::Markdown),
            "txt" if std::str::from_utf8(bytes).is_ok() => Some(Self::Text),
            "png" | "jpg" | "jpeg" if Self::media_type(name, bytes).is_some() => Some(Self::Image),
            _ => None,
        }
    }
}

impl TryFrom<String> for Format {
    type Error = String;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value).ok_or(value)
    }
}

/// One part of a document, as a citation points to it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Section {
    /// Its place in the document, from 1.
    pub index: u32,
    pub heading: Option<String>,
    /// The page it starts on, where the format has pages.
    pub page: Option<u32>,
    pub text: String,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum SplitError {
    #[error("this document holds no text: it looks like a scan, which only a document reader (Docling or a vision model) reads")]
    NoText,
    #[error("the document could not be read: {0}")]
    Unreadable(String),
    #[error("the document holds more than {MAX_TEXT_CHARS} characters of text")]
    TooLong,
}

/// Reads `bytes` as `format` into its sections.
pub fn split(format: Format, bytes: &[u8]) -> Result<Vec<Section>, SplitError> {
    let sections = match format {
        Format::Pdf => pdf(bytes)?,
        Format::Docx => docx(bytes)?,
        Format::Markdown => markdown(utf8(bytes)?),
        Format::Text => text(utf8(bytes)?, None),
        Format::Image => return Err(SplitError::NoText),
    };
    check_length(&sections)?;
    Ok(sections)
}

/// Fails when the sections hold more text than a document may.
pub(crate) fn check_length(sections: &[Section]) -> Result<(), SplitError> {
    let total: usize = sections
        .iter()
        .map(|section| section.text.chars().count())
        .sum();
    if total > MAX_TEXT_CHARS {
        return Err(SplitError::TooLong);
    }
    Ok(())
}

fn utf8(bytes: &[u8]) -> Result<&str, SplitError> {
    std::str::from_utf8(bytes).map_err(|_| SplitError::Unreadable("not UTF-8 text".into()))
}

/// Accumulates sections as headings and text come.
#[derive(Default)]
struct Builder {
    sections: Vec<Section>,
    heading: Option<String>,
    page: Option<u32>,
    text: String,
}

impl Builder {
    fn heading(&mut self, heading: &str, page: Option<u32>) {
        self.flush();
        self.heading = Some(heading.trim().to_owned());
        self.page = page;
    }

    fn line(&mut self, line: &str, page: Option<u32>) {
        let line = line.trim();
        if line.is_empty() {
            if !self.text.ends_with("\n\n") && !self.text.is_empty() {
                self.text.push('\n');
            }
            return;
        }
        if self.text.is_empty() && self.heading.is_none() {
            self.page = page;
        }
        if self.page.is_none() {
            self.page = page;
        }
        if !self.text.is_empty() && !self.text.ends_with('\n') {
            self.text.push('\n');
        }
        self.text.push_str(line);
    }

    fn flush(&mut self) {
        let text = self.text.trim().to_owned();
        if !text.is_empty() || self.heading.is_some() {
            let index = u32::try_from(self.sections.len() + 1).unwrap_or(u32::MAX);
            self.sections.push(Section {
                index,
                heading: self.heading.take(),
                page: self.page.take(),
                text,
            });
        }
        self.text.clear();
    }

    fn finish(mut self) -> Vec<Section> {
        self.flush();
        self.sections
    }
}

/// A line that reads as a numbered heading: "3", "3.2 Income", "Article 4 — Scope", or a short
/// line in capitals.
fn looks_like_heading(line: &str) -> bool {
    let line = line.trim();
    if line.is_empty()
        || line.chars().count() > MAX_HEADING_CHARS
        || line.ends_with(['.', ',', ';'])
    {
        return false;
    }
    let first = line.split_whitespace().next().unwrap_or("");
    let numbered = !first.is_empty()
        && first
            .trim_end_matches('.')
            .split('.')
            .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()))
        && line.split_whitespace().nth(1).is_some();
    let article = ["article", "section", "chapitre", "chapter", "titre"]
        .iter()
        .any(|word| first.eq_ignore_ascii_case(word));
    let letters: Vec<char> = line.chars().filter(|c| c.is_alphabetic()).collect();
    let capitals = letters.len() >= 3 && letters.iter().all(|c| c.is_uppercase());
    numbered || article || capitals
}

fn text(content: &str, page: Option<u32>) -> Vec<Section> {
    let mut builder = Builder::default();
    for line in content.lines() {
        if looks_like_heading(line) {
            builder.heading(line, page);
        } else {
            builder.line(line, page);
        }
    }
    builder.finish()
}

fn markdown(content: &str) -> Vec<Section> {
    markdown_pages(content, None)
}

/// Markdown split at its headings; with `page_break`, a line holding only that marker starts the
/// next page (a document reader marks pages this way), and each section keeps the page it starts
/// on. Table rows stay whole lines, so a table reaches the model as a table.
pub fn markdown_pages(content: &str, page_break: Option<&str>) -> Vec<Section> {
    let mut builder = Builder::default();
    let mut fenced = false;
    let mut page = page_break.map(|_| 1u32);
    for line in content.lines() {
        if let (Some(marker), Some(number)) = (page_break, page.as_mut()) {
            if line.trim() == marker {
                *number += 1;
                continue;
            }
        }
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
        }
        let trimmed = line.trim_start();
        if !fenced && trimmed.starts_with('#') {
            let heading = trimmed.trim_start_matches('#');
            if heading.starts_with(' ') || heading.is_empty() {
                builder.heading(heading, page);
                continue;
            }
        }
        builder.line(line, page);
    }
    builder.finish()
}

fn pdf(bytes: &[u8]) -> Result<Vec<Section>, SplitError> {
    // A malformed PDF can make the reader panic: that is an unreadable file, not a crash.
    let pages = std::panic::catch_unwind(|| pdf_extract::extract_text_from_mem_by_pages(bytes))
        .map_err(|_| SplitError::Unreadable("the PDF is malformed".into()))?
        .map_err(|err| SplitError::Unreadable(err.to_string()))?;
    let letters: usize = pages
        .iter()
        .map(|page| page.chars().filter(|c| c.is_alphanumeric()).count())
        .sum();
    if letters < MIN_PDF_TEXT_CHARS {
        return Err(SplitError::NoText);
    }
    let mut builder = Builder::default();
    for (number, page) in pages.iter().enumerate() {
        let number = u32::try_from(number + 1).ok();
        for line in page.lines() {
            if looks_like_heading(line) {
                builder.heading(line, number);
            } else {
                builder.line(line, number);
            }
        }
    }
    Ok(builder.finish())
}

fn docx(bytes: &[u8]) -> Result<Vec<Section>, SplitError> {
    use quick_xml::events::Event;

    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|_| SplitError::Unreadable("not a DOCX file".into()))?;
    let mut xml = String::new();
    archive
        .by_name("word/document.xml")
        .map_err(|_| SplitError::Unreadable("the DOCX file has no document".into()))?
        .take(u64::try_from(MAX_TEXT_CHARS * 20).unwrap_or(u64::MAX))
        .read_to_string(&mut xml)
        .map_err(|err| SplitError::Unreadable(err.to_string()))?;

    let mut reader = quick_xml::Reader::from_str(&xml);
    let mut builder = Builder::default();
    let mut page: u32 = 1;
    let mut paragraph = String::new();
    let mut heading = false;
    let mut in_text = false;
    loop {
        match reader.read_event() {
            Ok(Event::Start(tag) | Event::Empty(tag)) => match tag.local_name().into_inner() {
                "p" => {
                    paragraph.clear();
                    heading = false;
                }
                "pStyle" => {
                    let style = tag
                        .attributes()
                        .flatten()
                        .find(|attribute| attribute.key.local_name().into_inner() == "val")
                        .map(|attribute| attribute.value.to_lowercase())
                        .unwrap_or_default();
                    heading = style.starts_with("heading")
                        || style.starts_with("titre")
                        || style == "title";
                }
                "t" => in_text = true,
                "tab" => paragraph.push(' '),
                "br" => {
                    let page_break = tag.attributes().flatten().any(|attribute| {
                        attribute.key.local_name().into_inner() == "type"
                            && attribute.value.as_ref() == "page"
                    });
                    if page_break {
                        page += 1;
                    }
                }
                "lastRenderedPageBreak" => page += 1,
                _ => {}
            },
            Ok(Event::Text(text)) if in_text => {
                paragraph.push_str(&text.xml10_content());
            }
            Ok(Event::GeneralRef(entity)) if in_text => {
                let name = entity.into_inner();
                paragraph.push_str(match name.as_ref() {
                    "amp" => "&",
                    "lt" => "<",
                    "gt" => ">",
                    "quot" => "\"",
                    "apos" => "'",
                    _ => "",
                });
            }
            Ok(Event::End(tag)) => match tag.local_name().into_inner() {
                "t" => in_text = false,
                "p" => {
                    if heading && !paragraph.trim().is_empty() {
                        builder.heading(&paragraph, Some(page));
                    } else {
                        builder.line(&paragraph, Some(page));
                        builder.line("", Some(page));
                    }
                    paragraph.clear();
                }
                _ => {}
            },
            Ok(Event::Eof) => break,
            Err(err) => return Err(SplitError::Unreadable(err.to_string())),
            _ => {}
        }
    }
    Ok(builder.finish())
}

#[cfg(test)]
#[path = "split/tests.rs"]
mod tests;
