//! The project's document library (DNK-110): the policies and procedures the authoring
//! assistant drafts rules from (ADR-013). Members read, editors upload, owners delete; every
//! reading is audited.

use crate::error::{ApiError, ErrorBody};
use crate::extract::{DocumentId, ProjectAccess};
use crate::AppState;
use axum::body::Bytes;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::Json;
use chrono::{DateTime, Utc};
use donka_authoring::reader::{PageRead, ReadBy};
use donka_authoring::split::{Format, Section};
use donka_authoring::{DocumentSummary, VersionContent, VersionSummary};
use donka_licence::Module;
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

/// A file's kind, as the library read it.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum DocumentFormat {
    Pdf,
    Docx,
    Markdown,
    Text,
    /// A PNG or JPEG picture of a page.
    Image,
}

impl From<Format> for DocumentFormat {
    fn from(format: Format) -> Self {
        match format {
            Format::Pdf => Self::Pdf,
            Format::Docx => Self::Docx,
            Format::Markdown => Self::Markdown,
            Format::Text => Self::Text,
            Format::Image => Self::Image,
        }
    }
}

/// Who read a document (DNK-121): Studio itself, a Docling service, or the vision model.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum DocumentReader {
    Studio,
    Docling,
    Vision,
}

impl From<ReadBy> for DocumentReader {
    fn from(by: ReadBy) -> Self {
        match by {
            ReadBy::Studio => Self::Studio,
            ReadBy::Docling => Self::Docling,
            ReadBy::Vision => Self::Vision,
        }
    }
}

/// How much text one page gave.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DocumentPageResponse {
    /// From 1.
    pub page: u32,
    /// Letters and digits read on it.
    pub letters: u32,
    /// Almost no text came out: blank, illegible or not read; a person should check it.
    pub flagged: bool,
}

impl From<PageRead> for DocumentPageResponse {
    fn from(p: PageRead) -> Self {
        Self {
            page: p.page,
            letters: p.letters,
            flagged: p.flagged,
        }
    }
}

/// A document, as its latest version stands.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DocumentResponse {
    pub id: Uuid,
    pub name: String,
    pub created_at: DateTime<Utc>,
    /// How many versions were uploaded.
    pub versions: i64,
    /// The latest version's number.
    pub latest: i32,
    pub format: DocumentFormat,
    pub size_bytes: i32,
    /// How many sections the latest version was split into.
    pub sections: i32,
    pub updated_at: DateTime<Utc>,
    pub updated_by: Uuid,
    /// Who read the latest version.
    pub read_by: DocumentReader,
    /// The latest version's pages a person should check.
    pub flagged_pages: i32,
}

impl From<DocumentSummary> for DocumentResponse {
    fn from(d: DocumentSummary) -> Self {
        Self {
            id: d.id,
            name: d.name,
            created_at: d.created_at,
            versions: d.versions,
            latest: d.latest,
            format: d.format.into(),
            size_bytes: d.size_bytes,
            sections: d.sections,
            updated_at: d.updated_at,
            updated_by: d.updated_by,
            read_by: d.read_by.into(),
            flagged_pages: d.flagged_pages,
        }
    }
}

/// One version of a document, without its text.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DocumentVersionResponse {
    pub id: Uuid,
    pub number: i32,
    pub format: DocumentFormat,
    pub size_bytes: i32,
    /// The file's SHA-256, in hexadecimal: the same file uploaded twice has the same.
    pub sha256: String,
    pub sections: i32,
    pub uploaded_by: Uuid,
    pub uploaded_at: DateTime<Utc>,
    /// Who read it.
    pub read_by: DocumentReader,
    /// Per page, where the format has pages.
    pub pages: Vec<DocumentPageResponse>,
}

impl From<VersionSummary> for DocumentVersionResponse {
    fn from(v: VersionSummary) -> Self {
        Self {
            id: v.id,
            number: v.number,
            format: v.format.into(),
            size_bytes: v.size_bytes,
            sha256: v.sha256,
            sections: v.sections,
            uploaded_by: v.uploaded_by,
            uploaded_at: v.uploaded_at,
            read_by: v.read_by.into(),
            pages: v.pages.into_iter().map(Into::into).collect(),
        }
    }
}

/// A passage of a document: a heading and the text under it.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DocumentSectionResponse {
    /// Its place in the document, from 1: a proposal cites it.
    pub index: u32,
    pub heading: Option<String>,
    /// The page it starts on, where the format has pages.
    pub page: Option<u32>,
    pub text: String,
}

impl From<Section> for DocumentSectionResponse {
    fn from(s: Section) -> Self {
        Self {
            index: s.index,
            heading: s.heading,
            page: s.page,
            text: s.text,
        }
    }
}

/// A version's sections, in order.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DocumentContentResponse {
    pub document_id: Uuid,
    pub name: String,
    pub version: DocumentVersionResponse,
    pub sections: Vec<DocumentSectionResponse>,
}

impl From<VersionContent> for DocumentContentResponse {
    fn from(c: VersionContent) -> Self {
        Self {
            document_id: c.document_id,
            name: c.name,
            version: c.version.into(),
            sections: c.sections.into_iter().map(Into::into).collect(),
        }
    }
}

/// A document's versions, newest first.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DocumentVersionsResponse {
    pub name: String,
    pub versions: Vec<DocumentVersionResponse>,
}

#[derive(Deserialize, IntoParams)]
pub struct UploadParams {
    /// The document's name, with its extension (e.g. `credit-policy.pdf`). A name already in
    /// the library makes a new version of that document.
    pub name: String,
}

#[derive(Deserialize, IntoParams)]
pub struct VersionParam {
    /// The version to read; the latest when left out.
    pub version: Option<i32>,
}

/// The project's documents, by name.
#[utoipa::path(
    get,
    path = "/projects/{project_id}/documents",
    tag = "documents",
    params(("project_id" = Uuid, Path)),
    responses(
        (status = 200, body = Vec<DocumentResponse>),
        (status = 403, description = "The licence leaves authoring out, or no language model is configured (MODULE_NOT_LICENSED, MODULE_OFF)", body = ErrorBody),
        (status = 404, description = "Not a member (PROJECT_NOT_FOUND)", body = ErrorBody),
    )
)]
pub async fn list(
    State(state): State<AppState>,
    ProjectAccess(access): ProjectAccess,
) -> Result<Json<Vec<DocumentResponse>>, ApiError> {
    state.licensing.require(Module::Authoring)?;
    let documents = state.library.list(&access).await?;
    Ok(Json(documents.into_iter().map(Into::into).collect()))
}

/// Adds a document to the library, or a new version of one (editors and owners). The body is
/// the file: PDF, Word (DOCX), Markdown, plain text, or a PNG or JPEG picture. It is read into
/// sections, by Docling or the vision model when the installation has them (scans, pictures and
/// tables) or by Studio, and kept sealed; the answer says who read it and which pages gave
/// almost no text.
#[utoipa::path(
    post,
    path = "/projects/{project_id}/documents",
    tag = "documents",
    params(("project_id" = Uuid, Path), UploadParams),
    request_body(content_type = "application/octet-stream", description = "The file, 10 MB at most unless the installation sets another bound"),
    responses(
        (status = 201, body = DocumentContentResponse),
        (status = 400, description = "Invalid name (INVALID_REQUEST)", body = ErrorBody),
        (status = 403, description = "A viewer (FORBIDDEN); authoring is off (MODULE_NOT_LICENSED, MODULE_OFF)", body = ErrorBody),
        (status = 413, description = "Too large (DOCUMENT_TOO_LARGE); details.maxBytes", body = ErrorBody),
        (status = 422, description = "Not read; details.reason is unknown_format, no_text (a scan or a picture, and no document reader is set), unreadable or too_long (DOCUMENT_UNREADABLE)", body = ErrorBody),
    )
)]
pub async fn upload(
    State(state): State<AppState>,
    ProjectAccess(access): ProjectAccess,
    Query(params): Query<UploadParams>,
    body: Bytes,
) -> Result<(StatusCode, Json<DocumentContentResponse>), ApiError> {
    state.licensing.require(Module::Authoring)?;
    let content = state.library.upload(&access, &params.name, &body).await?;
    Ok((StatusCode::CREATED, Json(content.into())))
}

/// A document's versions, newest first.
#[utoipa::path(
    get,
    path = "/projects/{project_id}/documents/{document_id}/versions",
    tag = "documents",
    params(("project_id" = Uuid, Path), ("document_id" = Uuid, Path)),
    responses(
        (status = 200, body = DocumentVersionsResponse),
        (status = 404, description = "No such document (DOCUMENT_NOT_FOUND)", body = ErrorBody),
    )
)]
pub async fn versions(
    State(state): State<AppState>,
    ProjectAccess(access): ProjectAccess,
    DocumentId(document): DocumentId,
) -> Result<Json<DocumentVersionsResponse>, ApiError> {
    state.licensing.require(Module::Authoring)?;
    let (name, versions) = state.library.versions(&access, document).await?;
    Ok(Json(DocumentVersionsResponse {
        name,
        versions: versions.into_iter().map(Into::into).collect(),
    }))
}

/// Reads a version's sections, the latest unless `version` is given. Audited: documents
/// can be confidential.
#[utoipa::path(
    get,
    path = "/projects/{project_id}/documents/{document_id}",
    tag = "documents",
    params(("project_id" = Uuid, Path), ("document_id" = Uuid, Path), VersionParam),
    responses(
        (status = 200, body = DocumentContentResponse),
        (status = 404, description = "No such document or version (DOCUMENT_NOT_FOUND, DOCUMENT_VERSION_NOT_FOUND)", body = ErrorBody),
    )
)]
pub async fn read(
    State(state): State<AppState>,
    ProjectAccess(access): ProjectAccess,
    DocumentId(document): DocumentId,
    Query(params): Query<VersionParam>,
) -> Result<Json<DocumentContentResponse>, ApiError> {
    state.licensing.require(Module::Authoring)?;
    let content = state
        .library
        .read(&access, document, params.version)
        .await?;
    Ok(Json(content.into()))
}

/// Removes a document and all its versions (owners). Audited.
#[utoipa::path(
    delete,
    path = "/projects/{project_id}/documents/{document_id}",
    tag = "documents",
    params(("project_id" = Uuid, Path), ("document_id" = Uuid, Path)),
    responses(
        (status = 204, description = "Removed"),
        (status = 403, description = "Not an owner (FORBIDDEN)", body = ErrorBody),
        (status = 404, description = "No such document (DOCUMENT_NOT_FOUND)", body = ErrorBody),
    )
)]
pub async fn delete(
    State(state): State<AppState>,
    ProjectAccess(access): ProjectAccess,
    DocumentId(document): DocumentId,
) -> Result<StatusCode, ApiError> {
    state.licensing.require(Module::Authoring)?;
    state.library.delete(&access, document).await?;
    Ok(StatusCode::NO_CONTENT)
}
