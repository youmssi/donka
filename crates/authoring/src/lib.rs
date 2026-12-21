//! AI authoring (ADR-013). This first part is the project's document library (DNK-110): the
//! procedures and policies the assistant drafts from, versioned, split into sections with their
//! page and heading, sealed at rest and readable under project permissions.

pub mod documents;
pub mod eval;
pub mod proposal;
pub mod split;

pub use documents::{DocumentSummary, Library, LibraryError, VersionContent, VersionSummary};
