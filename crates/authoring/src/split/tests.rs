#![allow(clippy::unwrap_used)] // tests fail loudly on purpose

use super::*;
use lopdf::content::{Content, Operation};
use lopdf::{dictionary, Document, Object, Stream};
use std::io::Write;

/// A PDF with one page per entry of `pages`, each page holding its lines.
fn pdf_with(pages: &[&[&str]]) -> Vec<u8> {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
    });
    let resources_id = doc.add_object(dictionary! { "Font" => dictionary! { "F1" => font_id } });
    let mut kids = Vec::new();
    for lines in pages {
        let mut operations = vec![
            Operation::new("BT", vec![]),
            Operation::new("Tf", vec!["F1".into(), 12.into()]),
            Operation::new("Td", vec![72.into(), 720.into()]),
        ];
        for line in *lines {
            operations.push(Operation::new("Tj", vec![Object::string_literal(*line)]));
            operations.push(Operation::new("Td", vec![0.into(), (-20).into()]));
        }
        operations.push(Operation::new("ET", vec![]));
        let content = Content { operations };
        let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page", "Parent" => pages_id, "Contents" => content_id,
        });
        kids.push(page_id.into());
    }
    let count = i64::try_from(kids.len()).unwrap();
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages", "Kids" => kids, "Count" => count,
            "Resources" => resources_id, "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        }),
    );
    let catalog_id = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog_id);
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    bytes
}

/// A DOCX whose body is `body` (WordprocessingML paragraphs).
fn docx_with(body: &str) -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut bytes);
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file("word/document.xml", options).unwrap();
        write!(
            zip,
            r#"<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}</w:body></w:document>"#
        )
        .unwrap();
        zip.finish().unwrap();
    }
    bytes.into_inner()
}

fn paragraph(style: Option<&str>, text: &str) -> String {
    let style = style.map_or_else(String::new, |style| {
        format!(r#"<w:pPr><w:pStyle w:val="{style}"/></w:pPr>"#)
    });
    format!("<w:p>{style}<w:r><w:t>{text}</w:t></w:r></w:p>")
}

#[test]
fn a_pdf_is_read_page_by_page_with_its_headings() {
    let bytes = pdf_with(&[
        &[
            "1 Purpose",
            "This policy sets who may borrow from the bank.",
        ],
        &[
            "3.2 Income",
            "The minimum net monthly income is 1,500,000 GNF.",
            "Salaries must be domiciled.",
        ],
    ]);
    assert_eq!(
        Format::detect("Politique credit.PDF", &bytes),
        Some(Format::Pdf)
    );
    let sections = split(Format::Pdf, &bytes).unwrap();
    let income = sections
        .iter()
        .find(|section| section.heading.as_deref() == Some("3.2 Income"))
        .unwrap();
    assert_eq!(income.page, Some(2));
    assert!(income.text.contains("1,500,000 GNF"), "{income:?}");
    let purpose = sections
        .iter()
        .find(|section| section.heading.as_deref() == Some("1 Purpose"))
        .unwrap();
    assert_eq!(purpose.page, Some(1));
    assert_eq!(sections.first().unwrap().index, 1);
}

#[test]
fn a_pdf_without_text_is_refused_as_a_scan() {
    let bytes = pdf_with(&[&[], &[]]);
    assert_eq!(split(Format::Pdf, &bytes), Err(SplitError::NoText));
    assert!(matches!(
        split(Format::Pdf, b"%PDF-1.5 not really"),
        Err(SplitError::Unreadable(_))
    ));
}

#[test]
fn a_docx_starts_a_section_at_each_heading_and_counts_pages() {
    let body = [
        paragraph(Some("Heading1"), "Eligibility"),
        paragraph(None, "Applicants are 21 to 60 years old."),
        "<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>".to_owned(),
        paragraph(Some("Titre2"), "Revenus &amp; charges"),
        paragraph(None, "Debt payments stay under 40% of income."),
    ]
    .concat();
    let bytes = docx_with(&body);
    assert_eq!(Format::detect("policy.docx", &bytes), Some(Format::Docx));
    let sections = split(Format::Docx, &bytes).unwrap();
    assert_eq!(sections.len(), 2, "{sections:?}");
    assert_eq!(sections[0].heading.as_deref(), Some("Eligibility"));
    assert_eq!(sections[0].page, Some(1));
    assert_eq!(sections[1].heading.as_deref(), Some("Revenus & charges"));
    assert_eq!(sections[1].page, Some(2));
    assert!(sections[1].text.contains("40%"));
    assert!(matches!(
        split(Format::Docx, b"PK\x03\x04broken"),
        Err(SplitError::Unreadable(_))
    ));
}

#[test]
fn markdown_and_text_are_split_at_their_headings() {
    let markdown = "# Credit policy\nIntro.\n\n## Income\nAt least 1,500,000 GNF.\n```\n# not a heading\n```\n";
    let sections = split(Format::Markdown, markdown.as_bytes()).unwrap();
    assert_eq!(
        sections
            .iter()
            .map(|s| s.heading.as_deref())
            .collect::<Vec<_>>(),
        [Some("Credit policy"), Some("Income")]
    );
    assert!(sections[1].text.contains("# not a heading"));
    assert_eq!(sections[1].page, None);

    let text = "ARTICLE 4 SCOPE\nThis applies to salaried people.\n\n4.1 Exclusions\nNone.\n";
    let sections = split(Format::Text, text.as_bytes()).unwrap();
    assert_eq!(sections.len(), 2);
    assert_eq!(sections[1].heading.as_deref(), Some("4.1 Exclusions"));
}

#[test]
fn only_known_formats_are_taken() {
    assert_eq!(
        Format::detect("notes.md", b"# Notes"),
        Some(Format::Markdown)
    );
    assert_eq!(Format::detect("notes.txt", b"plain"), Some(Format::Text));
    // A picture is taken, for a document reader to read (DNK-121); its bytes must say so.
    assert_eq!(Format::detect("scan.png", b"\x89PNG"), Some(Format::Image));
    assert_eq!(
        Format::detect("scan.JPG", b"\xff\xd8\xff\xe0"),
        Some(Format::Image)
    );
    assert_eq!(Format::detect("scan.png", b"not a picture"), None);
    assert_eq!(split(Format::Image, b"\x89PNG"), Err(SplitError::NoText));
    assert_eq!(Format::detect("fake.pdf", b"PK\x03\x04"), None);
    assert_eq!(Format::detect("noextension", b"text"), None);
    assert_eq!(Format::detect("latin1.txt", b"\xff\xfe"), None);
}

#[test]
fn a_sentence_is_not_a_heading() {
    assert!(looks_like_heading("3.2 Income"));
    assert!(looks_like_heading("Article 4 Scope"));
    assert!(looks_like_heading("ELIGIBILITY"));
    assert!(!looks_like_heading(
        "The income must be at least 1,500,000 GNF."
    ));
    assert!(!looks_like_heading("2026"));
}
