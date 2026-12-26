#![allow(clippy::unwrap_used)] // tests fail loudly on purpose

use super::*;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::post;
use axum::{Json, Router};
use donka_model::{Protocol, Settings};
use lopdf::content::{Content, Operation};
use lopdf::{dictionary, Document, Object, Stream};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

/// A scanned PDF: one page per picture, each drawn over the whole page, with no text.
fn scan_with(pictures: &[(&str, Vec<u8>, i64, i64)]) -> Vec<u8> {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let mut kids = Vec::new();
    for (filter, data, width, height) in pictures {
        let mut info = dictionary! {
            "Type" => "XObject", "Subtype" => "Image", "Width" => *width, "Height" => *height,
            "ColorSpace" => "DeviceGray", "BitsPerComponent" => 8,
        };
        if !filter.is_empty() {
            info.set("Filter", Object::Name(filter.as_bytes().to_vec()));
        }
        let mut stream = Stream::new(info, data.clone());
        stream.allows_compression = false;
        let image_id = doc.add_object(stream);
        let content = Content {
            operations: vec![
                Operation::new("q", vec![]),
                Operation::new(
                    "cm",
                    vec![
                        595.into(),
                        0.into(),
                        0.into(),
                        842.into(),
                        0.into(),
                        0.into(),
                    ],
                ),
                Operation::new("Do", vec!["Im1".into()]),
                Operation::new("Q", vec![]),
            ],
        };
        let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
        let resources = dictionary! { "XObject" => dictionary! { "Im1" => image_id } };
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page", "Parent" => pages_id, "Contents" => content_id,
            "Resources" => resources,
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        });
        kids.push(page_id.into());
    }
    let count = i64::try_from(kids.len()).unwrap();
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => count }),
    );
    let catalog_id = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog_id);
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    bytes
}

fn flate(data: &[u8]) -> Vec<u8> {
    use std::io::Write as _;
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(data).unwrap();
    encoder.finish().unwrap()
}

#[test]
fn markdown_from_a_reader_keeps_its_pages_and_tables_and_flags_empty_pages() {
    let markdown = format!(
        "# Eligibility\n\nAn applicant is 21 to 65.\n\n<!-- image -->\n{PAGE_BREAK}\n\
         ## Rates\n\n| Tenor | Rate |\n|---|---|\n| 12 months | 14 % |\n{PAGE_BREAK}\n\n"
    );
    let reading = from_markdown(&markdown, ReadBy::Docling);
    assert_eq!(reading.read_by, ReadBy::Docling);
    assert_eq!(reading.sections.len(), 2);
    assert_eq!(reading.sections[0].heading.as_deref(), Some("Eligibility"));
    assert_eq!(reading.sections[0].page, Some(1));
    assert_eq!(reading.sections[1].page, Some(2));
    assert!(reading.sections[1].text.contains("| 12 months | 14 % |"));
    assert!(!reading.sections[0].text.contains("<!-- image -->"));
    assert_eq!(reading.pages.len(), 3);
    assert!(!reading.pages[0].flagged && !reading.pages[1].flagged);
    assert_eq!(
        reading.pages[2],
        PageRead {
            page: 3,
            letters: 0,
            flagged: true
        }
    );
}

#[derive(Clone)]
struct Fake {
    seen: Arc<Mutex<Vec<(HeaderMap, Bytes)>>>,
    answer: Arc<(StatusCode, Value)>,
}

async fn fake(
    State(fake): State<Fake>,
    headers: HeaderMap,
    body: Bytes,
) -> (StatusCode, Json<Value>) {
    fake.seen.lock().unwrap().push((headers, body));
    let (status, answer) = (*fake.answer).clone();
    (status, Json(answer))
}

async fn serve(path: &str, status: StatusCode, answer: Value) -> (String, Fake) {
    let state = Fake {
        seen: Arc::new(Mutex::new(Vec::new())),
        answer: Arc::new((status, answer)),
    };
    let app = Router::new()
        .route(path, post(fake))
        .with_state(state.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://{address}"), state)
}

fn docling(url: &str, key: Option<&str>) -> Docling {
    Docling::new(url, key.map(str::to_owned), Duration::from_secs(5)).unwrap()
}

fn vision(url: &str) -> Client {
    Client::new(Settings {
        url: format!("{url}/v1/chat/completions"),
        api_key: "the-key".into(),
        protocol: Protocol::OpenAi,
        model: "qwen3-vl:8b".into(),
        timeout: Duration::from_secs(5),
        fallbacks: false,
    })
    .unwrap()
}

fn transcribed(text: &str) -> Value {
    json!({ "model": "qwen3-vl:8b",
            "choices": [{ "message": { "content": text }, "finish_reason": "stop" }] })
}

#[tokio::test]
async fn docling_reads_a_scan_with_its_tables_and_pages() {
    let markdown = format!(
        "## Rates\n\n| Tenor | Rate |\n|---|---|\n| 12 months | 14 % |\n{PAGE_BREAK}\n\
         ## Annex\n\nSignatures and stamps of the credit committee."
    );
    let (url, fake) = serve(
        "/v1/convert/file",
        StatusCode::OK,
        json!({ "document": { "md_content": markdown }, "status": "success", "errors": [] }),
    )
    .await;
    let readers = Readers::new(Some(docling(&url, Some("docling-key"))), None);
    assert!(readers.reads_scans());
    let scan = scan_with(&[("DCTDecode", vec![0xFF, 0xD8, 0xFF, 0xE0], 10, 10)]);
    let reading = readers
        .read(Format::Pdf, "policy.pdf", &scan)
        .await
        .unwrap();
    assert_eq!(reading.read_by, ReadBy::Docling);
    assert!(reading.sections[0].text.contains("| 12 months | 14 % |"));
    assert_eq!(reading.sections.last().unwrap().page, Some(2));
    let (headers, body) = fake.seen.lock().unwrap().pop().unwrap();
    assert_eq!(headers["x-api-key"], "docling-key");
    let body = String::from_utf8_lossy(&body);
    for field in [
        "name=\"files\"; filename=\"policy.pdf\"",
        "name=\"to_formats\"",
        PAGE_BREAK,
        "name=\"ocr_lang\"",
    ] {
        assert!(body.contains(field), "{field} missing from the request");
    }
}

#[tokio::test]
async fn studio_reads_when_docling_fails_and_a_scan_needs_another_reader() {
    let (url, _) = serve(
        "/v1/convert/file",
        StatusCode::OK,
        json!({ "document": { "md_content": "" }, "status": "failure", "errors": ["timeout"] }),
    )
    .await;
    for docling in [docling(&url, None), docling("http://127.0.0.1:9", None)] {
        let readers = Readers::new(Some(docling), None);
        let scan = scan_with(&[("DCTDecode", vec![0xFF, 0xD8, 0xFF, 0xE0], 10, 10)]);
        assert_eq!(
            readers
                .read(Format::Pdf, "scan.pdf", &scan)
                .await
                .unwrap_err(),
            SplitError::NoText
        );
    }
    let text = b"# Eligibility\n\nAn applicant is 21 to 65.";
    let reading = Readers::default()
        .read(Format::Markdown, "policy.md", text)
        .await
        .unwrap();
    assert_eq!(reading.read_by, ReadBy::Studio);
    assert!(!Readers::default().reads_scans());
    assert_eq!(
        Readers::default()
            .read(Format::Image, "page.png", b"\x89PNG")
            .await
            .unwrap_err(),
        SplitError::NoText
    );
}

#[tokio::test]
async fn the_vision_model_reads_each_page_of_a_scan_as_a_picture() {
    let (url, fake) = serve(
        "/v1/chat/completions",
        StatusCode::OK,
        transcribed(
            "## Limits\n\n| Product | Ceiling |\n|---|---|\n| Salary loan | 5,000,000 GNF |",
        ),
    )
    .await;
    let readers = Readers::new(None, Some(vision(&url)));
    let gray = vec![128u8; 4 * 4];
    let scan = scan_with(&[
        ("DCTDecode", vec![0xFF, 0xD8, 0xFF, 0xE0, 1, 2], 10, 10),
        ("FlateDecode", flate(&gray), 4, 4),
        ("LZWDecode", gray.clone(), 4, 4),
    ]);
    let reading = readers.read(Format::Pdf, "scan.pdf", &scan).await.unwrap();
    assert_eq!(reading.read_by, ReadBy::Vision);
    assert_eq!(reading.pages.len(), 3);
    // The third picture is compressed in a way no model takes: flagged, not sent.
    assert!(!reading.pages[0].flagged && !reading.pages[1].flagged && reading.pages[2].flagged);
    assert!(reading
        .sections
        .iter()
        .any(|s| s.text.contains("| Salary loan | 5,000,000 GNF |")));
    let seen = fake.seen.lock().unwrap();
    assert_eq!(seen.len(), 2);
    let first: Value = serde_json::from_slice(&seen[0].1).unwrap();
    let picture = first["messages"][1]["content"][0]["image_url"]["url"]
        .as_str()
        .unwrap();
    assert!(picture.starts_with("data:image/jpeg;base64,"));
    let second: Value = serde_json::from_slice(&seen[1].1).unwrap();
    let picture = second["messages"][1]["content"][0]["image_url"]["url"]
        .as_str()
        .unwrap();
    assert!(picture.starts_with("data:image/png;base64,iVBOR"));
    assert_eq!(
        second["messages"][1]["content"][1]["text"],
        "Page 2 of scan.pdf."
    );
}

#[tokio::test]
async fn a_picture_is_read_by_the_vision_model() {
    let (url, _) = serve(
        "/v1/chat/completions",
        StatusCode::OK,
        transcribed("# Procedure\n\nStep 1: check the identity document."),
    )
    .await;
    let readers = Readers::new(None, Some(vision(&url)));
    let png = [0x89, b'P', b'N', b'G', 0x0D, 0x0A];
    let reading = readers.read(Format::Image, "page.png", &png).await.unwrap();
    assert_eq!(reading.read_by, ReadBy::Vision);
    assert_eq!(reading.sections[0].heading.as_deref(), Some("Procedure"));
    assert_eq!(reading.pages.len(), 1);
}
