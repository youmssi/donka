//! Who reads a document into sections (DNK-121, ADR-015).
//!
//! Studio reads text PDFs, DOCX, Markdown and text itself ([`crate::split`]). Two optional
//! readers take what it cannot read well:
//! - **Docling** (`DONKA_DOCUMENT_READER_URL`, a `docling-serve` endpoint): layout, tables kept as
//!   Markdown tables, and OCR for scans and pictures. When it is set, it reads PDF, DOCX and
//!   pictures; when it does not answer, Studio reads what it can and says so.
//! - **A vision model** (`DONKA_DOCUMENT_VISION_MODEL`, on the endpoint explanations use): each
//!   page of a scan, or a picture, is sent as an image and comes back as Markdown.
//!
//! Each reading records who read it and, per page, how much text came out, so a page that gave
//! almost nothing is flagged for a person to check.

use crate::split::{self, Format, Section, SplitError};
use donka_model::{Client, Image};
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// The line a reader writes between pages, read back by [`split::markdown_pages`].
pub const PAGE_BREAK: &str = "<!-- donka:page-break -->";
/// Below this many letters, a page is flagged: it is blank, or it was not read.
pub const MIN_PAGE_LETTERS: usize = 20;
/// The most pages a vision model is asked to read in one document; the rest are flagged.
pub const MAX_VISION_PAGES: usize = 60;
/// The longest a reader is waited for, unless the installation says.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(300);

const VISION_SYSTEM: &str = "You transcribe one page of a company's document so that its rules \
can be read. Write the page's text in Markdown, in its own language, exactly as written: headings \
as Markdown headings, lists as lists, and every table as a Markdown table with its header row. \
Keep numbers, units and dates exactly. Write nothing that is not on the page: no comment, no \
summary. Text you cannot read is written [illegible]. A page with no text is answered with an \
empty line.";

/// Who read a document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReadBy {
    Studio,
    Docling,
    Vision,
}

impl ReadBy {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Studio => "studio",
            Self::Docling => "docling",
            Self::Vision => "vision",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        [Self::Studio, Self::Docling, Self::Vision]
            .into_iter()
            .find(|by| by.as_str() == text)
    }
}

impl TryFrom<String> for ReadBy {
    type Error = String;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value).ok_or(value)
    }
}

/// How much text one page gave.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageRead {
    /// From 1.
    pub page: u32,
    /// Letters and digits read on it.
    pub letters: u32,
    /// Fewer than [`MIN_PAGE_LETTERS`]: blank, illegible or not read.
    pub flagged: bool,
}

/// A document as a reader read it.
#[derive(Debug, Clone, PartialEq)]
pub struct Reading {
    pub sections: Vec<Section>,
    pub read_by: ReadBy,
    /// Per page, where the format has pages; empty otherwise.
    pub pages: Vec<PageRead>,
}

/// A `docling-serve` endpoint.
#[derive(Clone)]
pub struct Docling {
    url: String,
    api_key: Option<String>,
    http: reqwest::Client,
}

impl std::fmt::Debug for Docling {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Docling")
            .field("url", &self.url)
            .field("api_key", &self.api_key.as_ref().map(|_| "…"))
            .finish_non_exhaustive()
    }
}

#[derive(Debug, thiserror::Error)]
enum DoclingError {
    #[error("Docling could not be reached")]
    Unreachable,
    #[error("Docling answered HTTP {0}")]
    Status(u16),
    #[error("Docling could not read the document: {0}")]
    Failed(String),
}

impl Docling {
    /// `url` is the endpoint's base (`http://docling:5001`); `api_key` its `X-Api-Key`.
    pub fn new(url: &str, api_key: Option<String>, timeout: Duration) -> Result<Self, String> {
        let parsed = reqwest::Url::parse(url).map_err(|err| err.to_string())?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return Err("must start with http:// or https://".into());
        }
        let http = reqwest::Client::builder()
            .timeout(timeout)
            .connect_timeout(Duration::from_secs(3))
            .build()
            .map_err(|err| err.to_string())?;
        Ok(Self {
            url: format!("{}/v1/convert/file", url.trim_end_matches('/')),
            api_key: api_key.filter(|key| !key.is_empty()),
            http,
        })
    }

    async fn convert(&self, name: &str, bytes: &[u8]) -> Result<String, DoclingError> {
        let file = reqwest::multipart::Part::bytes(bytes.to_vec()).file_name(name.to_owned());
        let mut form = reqwest::multipart::Form::new()
            .part("files", file)
            .text("to_formats", "md")
            .text("md_page_break_placeholder", PAGE_BREAK)
            .text("image_export_mode", "placeholder")
            .text("include_images", "false")
            .text("table_mode", "accurate")
            .text("do_ocr", "true")
            .text("abort_on_error", "false");
        // Lenders write in French and English; the OCR tries them in this order.
        for language in ["fr", "en"] {
            form = form.text("ocr_lang", language);
        }
        let mut request = self.http.post(&self.url).multipart(form);
        if let Some(key) = &self.api_key {
            request = request.header("X-Api-Key", key);
        }
        let response = request.send().await.map_err(|err| {
            tracing::info!(error = %err, "Docling did not answer");
            DoclingError::Unreachable
        })?;
        let status = response.status();
        if !status.is_success() {
            return Err(DoclingError::Status(status.as_u16()));
        }
        let body: serde_json::Value = response
            .json()
            .await
            .map_err(|err| DoclingError::Failed(err.to_string()))?;
        match body["status"].as_str() {
            Some("success" | "partial_success") => {}
            other => {
                let errors = body["errors"].to_string();
                return Err(DoclingError::Failed(format!(
                    "{}: {errors}",
                    other.unwrap_or("no status")
                )));
            }
        }
        body["document"]["md_content"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| DoclingError::Failed("no Markdown in the answer".into()))
    }
}

/// The readers an installation has; [`Readers::default`] has none but Studio.
#[derive(Clone, Debug, Default)]
pub struct Readers {
    docling: Option<Docling>,
    vision: Option<Client>,
}

impl Readers {
    pub fn new(docling: Option<Docling>, vision: Option<Client>) -> Self {
        Self { docling, vision }
    }

    /// Whether anything but Studio can read scans and pictures.
    pub fn reads_scans(&self) -> bool {
        self.docling.is_some() || self.vision.is_some()
    }

    /// Reads `bytes` named `name`: Docling first for PDF, DOCX and pictures when it is set, Studio
    /// for the rest and when Docling does not answer, and the vision model for a scan or a
    /// picture nobody else read.
    pub async fn read(
        &self,
        format: Format,
        name: &str,
        bytes: &[u8],
    ) -> Result<Reading, SplitError> {
        if matches!(format, Format::Pdf | Format::Docx | Format::Image) {
            if let Some(docling) = &self.docling {
                match docling.convert(name, bytes).await {
                    Ok(markdown) => {
                        let reading = from_markdown(&markdown, ReadBy::Docling);
                        split::check_length(&reading.sections)?;
                        if reading.sections.iter().any(|s| !s.text.is_empty()) {
                            return Ok(reading);
                        }
                        tracing::info!("Docling read no text; trying the other readers");
                    }
                    Err(error) => {
                        tracing::warn!(%error, "Docling did not read the document; Studio reads it");
                    }
                }
            }
        }
        let owned = bytes.to_vec();
        // Reading a PDF is CPU work: off the request threads.
        let studio = tokio::task::spawn_blocking(move || {
            split::split(format, &owned).map(|sections| (sections, studio_pages(format, &owned)))
        })
        .await
        .map_err(|_| SplitError::Unreadable("the document could not be read".into()))?;
        match studio {
            Ok((sections, pages)) => Ok(Reading {
                sections,
                read_by: ReadBy::Studio,
                pages,
            }),
            Err(SplitError::NoText) => match &self.vision {
                Some(model) => self.vision_read(model, format, name, bytes).await,
                None => Err(SplitError::NoText),
            },
            Err(other) => Err(other),
        }
    }

    async fn vision_read(
        &self,
        model: &Client,
        format: Format,
        name: &str,
        bytes: &[u8],
    ) -> Result<Reading, SplitError> {
        let images = match format {
            Format::Image => {
                let media_type = Format::media_type(name, bytes)
                    .ok_or_else(|| SplitError::Unreadable("not a PNG or JPEG picture".into()))?;
                vec![Some(Image {
                    media_type: media_type.to_owned(),
                    data: bytes.to_vec(),
                })]
            }
            Format::Pdf => {
                let owned = bytes.to_vec();
                tokio::task::spawn_blocking(move || page_images(&owned))
                    .await
                    .map_err(|_| SplitError::Unreadable("the PDF could not be read".into()))??
            }
            _ => return Err(SplitError::NoText),
        };
        let mut markdown = String::new();
        let mut read_any = false;
        for (index, image) in images.into_iter().enumerate() {
            if index > 0 {
                markdown.push('\n');
                markdown.push_str(PAGE_BREAK);
                markdown.push('\n');
            }
            let Some(image) = image.filter(|_| index < MAX_VISION_PAGES) else {
                continue;
            };
            let prompt = format!("Page {} of {name}.", index + 1);
            match model.ask_image(VISION_SYSTEM, &prompt, image, None).await {
                Ok(answer) => {
                    read_any = true;
                    markdown.push_str(&answer.text);
                    markdown.push('\n');
                }
                Err(error) => {
                    tracing::warn!(%error, page = index + 1, "the vision model did not read a page");
                }
            }
        }
        if !read_any {
            return Err(SplitError::NoText);
        }
        let reading = from_markdown(&markdown, ReadBy::Vision);
        split::check_length(&reading.sections)?;
        Ok(reading)
    }
}

/// Sections and pages from Markdown a reader wrote with [`PAGE_BREAK`] between pages.
fn from_markdown(markdown: &str, read_by: ReadBy) -> Reading {
    // Docling marks each picture with a comment; it holds no text.
    let cleaned: String = markdown
        .lines()
        .filter(|line| line.trim() != "<!-- image -->")
        .collect::<Vec<_>>()
        .join("\n");
    let pages = cleaned
        .split(PAGE_BREAK)
        .enumerate()
        .map(|(index, text)| page(index + 1, text))
        .collect();
    Reading {
        sections: split::markdown_pages(&cleaned, Some(PAGE_BREAK)),
        read_by,
        pages,
    }
}

fn page(number: usize, text: &str) -> PageRead {
    let letters = text.chars().filter(|c| c.is_alphanumeric()).count();
    PageRead {
        page: u32::try_from(number).unwrap_or(u32::MAX),
        letters: u32::try_from(letters).unwrap_or(u32::MAX),
        flagged: letters < MIN_PAGE_LETTERS,
    }
}

/// The pages Studio read in a PDF, with the letters on each; no pages for other formats.
fn studio_pages(format: Format, bytes: &[u8]) -> Vec<PageRead> {
    if format != Format::Pdf {
        return Vec::new();
    }
    std::panic::catch_unwind(|| pdf_extract::extract_text_from_mem_by_pages(bytes))
        .ok()
        .and_then(Result::ok)
        .map(|pages| {
            pages
                .iter()
                .enumerate()
                .map(|(index, text)| page(index + 1, text))
                .collect()
        })
        .unwrap_or_default()
}

/// The picture on each page of a scanned PDF, in order; `None` for a page with no picture
/// a model can read. A scanner writes each page as one JPEG (DCT) or one compressed bitmap.
fn page_images(bytes: &[u8]) -> Result<Vec<Option<Image>>, SplitError> {
    let document = std::panic::catch_unwind(|| lopdf::Document::load_mem(bytes))
        .map_err(|_| SplitError::Unreadable("the PDF is malformed".into()))?
        .map_err(|err| SplitError::Unreadable(err.to_string()))?;
    Ok(document
        .get_pages()
        .values()
        .map(|page| largest_image(&document, *page))
        .collect())
}

fn largest_image(document: &lopdf::Document, page: lopdf::ObjectId) -> Option<Image> {
    let images = document.get_page_images(page).ok()?;
    let image = images
        .into_iter()
        .max_by_key(|image| image.width.saturating_mul(image.height))?;
    let filters = image.filters.clone().unwrap_or_default();
    if filters.iter().any(|filter| filter == "DCTDecode") {
        return Some(Image {
            media_type: "image/jpeg".into(),
            data: image.content.to_vec(),
        });
    }
    // A compressed bitmap: decoded, then written as PNG.
    if !filters.iter().all(|filter| filter == "FlateDecode") || image.bits_per_component != Some(8)
    {
        return None;
    }
    let stream = document.get_object(image.id).ok()?.as_stream().ok()?;
    let raw = stream.decompressed_content().ok()?;
    let width = u32::try_from(image.width).ok()?;
    let height = u32::try_from(image.height).ok()?;
    let color = match image.color_space.as_deref() {
        Some("DeviceGray") => png::ColorType::Grayscale,
        Some("DeviceRGB") => png::ColorType::Rgb,
        _ => return None,
    };
    let channels = if color == png::ColorType::Rgb { 3 } else { 1 };
    if raw.len() != (width as usize) * (height as usize) * channels {
        return None;
    }
    let mut data = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut data, width, height);
        encoder.set_color(color);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(&raw).ok()?;
    }
    Some(Image {
        media_type: "image/png".into(),
        data,
    })
}

#[cfg(test)]
mod tests;
