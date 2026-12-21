//! The project's document library (DNK-110): upload, versions, sections, delete.
//!
//! Any member lists documents and reads one, each reading audited; editors and owners upload;
//! owners delete. A version holds the file and its sections, sealed together; the library keeps
//! no copy elsewhere.

use crate::split::{self, Format, Section, SplitError};
use base64::Engine;
use chrono::{DateTime, Utc};
use donka_audit::{Action, Event};
use donka_db::PgPool;
use donka_project::{Access, ProjectError, Role};
use donka_shared::cipher::{Cipher, CipherError, Sealed};
use donka_shared::clock::Clock;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::sync::Arc;
use uuid::Uuid;

/// The longest document name.
pub const MAX_NAME_CHARS: usize = 200;
/// The largest file, unless the installation sets `DONKA_DOCUMENT_MAX_BYTES`.
pub const DEFAULT_MAX_BYTES: usize = 10 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum LibraryError {
    #[error(transparent)]
    Project(#[from] ProjectError),
    #[error("a document name is 1 to {MAX_NAME_CHARS} characters")]
    InvalidName,
    #[error("only PDF, Word (DOCX), Markdown and text files are read")]
    UnknownFormat,
    #[error("the file is larger than {0} bytes")]
    TooLarge(usize),
    #[error(transparent)]
    Split(#[from] SplitError),
    #[error("document not found")]
    NotFound,
    #[error("document version not found")]
    VersionNotFound,
    #[error("the document could not be sealed or opened")]
    Cipher(#[from] CipherError),
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// A document in the list: its latest version's details.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct DocumentSummary {
    pub id: Uuid,
    pub name: String,
    pub created_at: DateTime<Utc>,
    pub versions: i64,
    pub latest: i32,
    #[sqlx(try_from = "String")]
    pub format: Format,
    pub size_bytes: i32,
    pub sections: i32,
    pub updated_at: DateTime<Utc>,
    pub updated_by: Uuid,
}

/// One version, without its content.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct VersionSummary {
    pub id: Uuid,
    pub number: i32,
    #[sqlx(try_from = "String")]
    pub format: Format,
    pub size_bytes: i32,
    pub sha256: String,
    pub sections: i32,
    pub uploaded_by: Uuid,
    pub uploaded_at: DateTime<Utc>,
}

/// A version as a member reads it: its sections, in order.
#[derive(Debug, Clone)]
pub struct VersionContent {
    pub document_id: Uuid,
    pub name: String,
    pub version: VersionSummary,
    pub sections: Vec<Section>,
}

/// What is sealed with a version.
#[derive(Serialize, Deserialize)]
struct Payload {
    file: String,
    sections: Vec<Section>,
}

#[derive(sqlx::FromRow)]
struct StoredVersion {
    #[sqlx(flatten)]
    summary: VersionSummary,
    key_id: String,
    nonce: Vec<u8>,
    payload: Vec<u8>,
}

const VERSION_COLUMNS: &str =
    "v.id, v.number, v.format, v.size_bytes, v.sha256, v.sections, v.uploaded_by, v.uploaded_at";

#[derive(Clone)]
pub struct Library {
    pool: PgPool,
    clock: Arc<dyn Clock>,
    cipher: Arc<Cipher>,
    max_bytes: usize,
}

impl Library {
    pub fn new(pool: PgPool, clock: Arc<dyn Clock>, cipher: Arc<Cipher>, max_bytes: usize) -> Self {
        Self {
            pool,
            clock,
            cipher,
            max_bytes,
        }
    }

    /// The largest file this installation takes.
    pub fn max_bytes(&self) -> usize {
        self.max_bytes
    }

    /// The project's documents, by name (any member).
    pub async fn list(&self, access: &Access) -> Result<Vec<DocumentSummary>, LibraryError> {
        Ok(sqlx::query_as(
            "SELECT d.id, d.name, d.created_at, \
             (SELECT count(*) FROM authoring_document_versions c WHERE c.document_id = d.id) AS versions, \
             v.number AS latest, v.format, v.size_bytes, v.sections, \
             v.uploaded_at AS updated_at, v.uploaded_by AS updated_by \
             FROM authoring_documents d \
             JOIN LATERAL (SELECT * FROM authoring_document_versions x WHERE x.document_id = d.id \
                           ORDER BY x.number DESC LIMIT 1) v ON true \
             WHERE d.project_id = $1 ORDER BY lower(d.name), d.id",
        )
        .bind(access.project_id())
        .fetch_all(&self.pool)
        .await?)
    }

    /// Reads `bytes` named `name` and keeps it (editors and owners): a name already used makes a
    /// new version. A file whose format is not taken, too large, or without text is refused
    /// before anything is stored. Audited.
    pub async fn upload(
        &self,
        access: &Access,
        name: &str,
        bytes: &[u8],
    ) -> Result<VersionContent, LibraryError> {
        access.require(Role::Editor)?;
        let name = name.trim();
        if name.is_empty()
            || name.chars().count() > MAX_NAME_CHARS
            || name.chars().any(char::is_control)
        {
            return Err(LibraryError::InvalidName);
        }
        if bytes.len() > self.max_bytes {
            return Err(LibraryError::TooLarge(self.max_bytes));
        }
        let format = Format::detect(name, bytes).ok_or(LibraryError::UnknownFormat)?;
        let owned = bytes.to_vec();
        // Reading a PDF is CPU work: off the request threads.
        let sections = tokio::task::spawn_blocking(move || split::split(format, &owned))
            .await
            .map_err(|_| SplitError::Unreadable("the document could not be read".into()))??;
        let sha256 = format!("{:x}", Sha256::digest(bytes));
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        let document_id: Uuid = sqlx::query_scalar(
            "INSERT INTO authoring_documents (id, project_id, name, created_by, created_at) \
             VALUES ($1, $2, $3, $4, $5) \
             ON CONFLICT (project_id, name) DO UPDATE SET name = EXCLUDED.name RETURNING id",
        )
        .bind(Uuid::new_v4())
        .bind(access.project_id())
        .bind(name)
        .bind(access.user_id())
        .bind(now)
        .fetch_one(&mut *tx)
        .await?;
        // One upload at a time per document, so two cannot take the same number.
        sqlx::query("SELECT id FROM authoring_documents WHERE id = $1 FOR UPDATE")
            .bind(document_id)
            .execute(&mut *tx)
            .await?;
        let number: i32 = sqlx::query_scalar(
            "SELECT coalesce(max(number), 0) + 1 FROM authoring_document_versions WHERE document_id = $1",
        )
        .bind(document_id)
        .fetch_one(&mut *tx)
        .await?;
        let id = Uuid::new_v4();
        let payload = serde_json::to_vec(&Payload {
            file: base64::engine::general_purpose::STANDARD.encode(bytes),
            sections: sections.clone(),
        })
        .map_err(|_| CipherError::Corrupt)?;
        let sealed = self.cipher.seal(id, &payload)?;
        let summary = VersionSummary {
            id,
            number,
            format,
            size_bytes: i32::try_from(bytes.len()).unwrap_or(i32::MAX),
            sha256,
            sections: i32::try_from(sections.len()).unwrap_or(i32::MAX),
            uploaded_by: access.user_id(),
            uploaded_at: now,
        };
        sqlx::query(
            "INSERT INTO authoring_document_versions (id, document_id, number, format, size_bytes, \
             sha256, sections, uploaded_by, uploaded_at, key_id, nonce, payload) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
        )
        .bind(id)
        .bind(document_id)
        .bind(number)
        .bind(format.as_str())
        .bind(summary.size_bytes)
        .bind(&summary.sha256)
        .bind(summary.sections)
        .bind(summary.uploaded_by)
        .bind(now)
        .bind(&sealed.key_id)
        .bind(&sealed.nonce)
        .bind(&sealed.ciphertext)
        .execute(&mut *tx)
        .await?;
        donka_audit::record(
            &mut tx,
            Event::new(now, Some(access.user_id()), Action::DocumentUploaded)
                .in_project(access.project_id())
                .with_details(json!({
                    "documentId": document_id,
                    "name": name,
                    "version": number,
                    "format": format.as_str(),
                    "sizeBytes": summary.size_bytes,
                    "sections": summary.sections,
                })),
        )
        .await?;
        tx.commit().await?;
        Ok(VersionContent {
            document_id,
            name: name.to_owned(),
            version: summary,
            sections,
        })
    }

    /// A document's versions, newest first (any member).
    pub async fn versions(
        &self,
        access: &Access,
        document: Uuid,
    ) -> Result<(String, Vec<VersionSummary>), LibraryError> {
        let name: String = sqlx::query_scalar(
            "SELECT name FROM authoring_documents WHERE project_id = $1 AND id = $2",
        )
        .bind(access.project_id())
        .bind(document)
        .fetch_optional(&self.pool)
        .await?
        .ok_or(LibraryError::NotFound)?;
        let versions = sqlx::query_as(sql(format!(
            "SELECT {VERSION_COLUMNS} FROM authoring_document_versions v \
             WHERE v.document_id = $1 ORDER BY v.number DESC"
        )))
        .bind(document)
        .fetch_all(&self.pool)
        .await?;
        Ok((name, versions))
    }

    /// Reads a version's sections, the latest when `number` is `None` (any member). The
    /// documents can be confidential, so each reading is audited.
    pub async fn read(
        &self,
        access: &Access,
        document: Uuid,
        number: Option<i32>,
    ) -> Result<VersionContent, LibraryError> {
        let (sections, version, name) = self.open(access, document, number).await?;
        let mut tx = self.pool.begin().await?;
        donka_audit::record(
            &mut tx,
            Event::new(
                self.clock.now(),
                Some(access.user_id()),
                Action::DocumentRead,
            )
            .in_project(access.project_id())
            .with_details(json!({
                "documentId": document,
                "name": name,
                "version": version.number,
            })),
        )
        .await?;
        tx.commit().await?;
        Ok(VersionContent {
            document_id: document,
            name,
            version,
            sections,
        })
    }

    /// A document's latest sections for the assistant (any member), without an audit event of
    /// their own: the proposal they are sent with records which versions it read.
    pub async fn latest_sections(
        &self,
        access: &Access,
        document: Uuid,
    ) -> Result<(String, i32, Vec<Section>), LibraryError> {
        let (sections, version, name) = self.open(access, document, None).await?;
        Ok((name, version.number, sections))
    }

    async fn open(
        &self,
        access: &Access,
        document: Uuid,
        number: Option<i32>,
    ) -> Result<(Vec<Section>, VersionSummary, String), LibraryError> {
        let name: String = sqlx::query_scalar(
            "SELECT name FROM authoring_documents WHERE project_id = $1 AND id = $2",
        )
        .bind(access.project_id())
        .bind(document)
        .fetch_optional(&self.pool)
        .await?
        .ok_or(LibraryError::NotFound)?;
        let stored: StoredVersion = sqlx::query_as(sql(format!(
            "SELECT {VERSION_COLUMNS}, v.key_id, v.nonce, v.payload FROM authoring_document_versions v \
             WHERE v.document_id = $1 AND ($2::int IS NULL OR v.number = $2) \
             ORDER BY v.number DESC LIMIT 1"
        )))
        .bind(document)
        .bind(number)
        .fetch_optional(&self.pool)
        .await?
        .ok_or(LibraryError::VersionNotFound)?;
        let plaintext = self.cipher.open(
            stored.summary.id,
            &Sealed {
                key_id: stored.key_id,
                nonce: stored.nonce,
                ciphertext: stored.payload,
            },
        )?;
        let payload: Payload =
            serde_json::from_slice(&plaintext).map_err(|_| CipherError::Corrupt)?;
        Ok((payload.sections, stored.summary, name))
    }

    /// Removes a document and all its versions (owners). Audited.
    pub async fn delete(&self, access: &Access, document: Uuid) -> Result<(), LibraryError> {
        access.require(Role::Owner)?;
        let mut tx = self.pool.begin().await?;
        let name: String = sqlx::query_scalar(
            "DELETE FROM authoring_documents WHERE project_id = $1 AND id = $2 RETURNING name",
        )
        .bind(access.project_id())
        .bind(document)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(LibraryError::NotFound)?;
        donka_audit::record(
            &mut tx,
            Event::new(
                self.clock.now(),
                Some(access.user_id()),
                Action::DocumentDeleted,
            )
            .in_project(access.project_id())
            .with_details(json!({ "documentId": document, "name": name })),
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }
}

fn sql(text: String) -> sqlx::AssertSqlSafe<String> {
    sqlx::AssertSqlSafe(text)
}
