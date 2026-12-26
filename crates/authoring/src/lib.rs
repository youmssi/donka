//! AI authoring (ADR-013). This first part is the project's document library (DNK-110): the
//! procedures and policies the assistant drafts from, versioned, split into sections with their
//! page and heading, sealed at rest and readable under project permissions.

pub mod conversation;
pub mod decisions;
pub mod documents;
pub mod eval;
pub mod injection;
pub mod proposal;
pub mod proposals;
pub mod reader;
pub mod reader_eval;
pub mod reading;
pub mod readings;
pub mod split;

pub use conversation::{ConversationError, Conversations};
pub use documents::{DocumentSummary, Library, LibraryError, VersionContent, VersionSummary};
pub use proposals::{Proposals, ProposalsError};
pub use readings::{Readings, ReadingsError};
