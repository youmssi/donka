-- The project's document library (DNK-110, ADR-013): the procedures and policies the authoring
-- assistant drafts from. Each upload under a name already used is a new version; older ones are
-- kept and readable. The file and the sections read from it are sealed together (AES-256-GCM
-- under DONKA_DECISION_LOG_KEY, the version id as associated data); only names, sizes and
-- counts are in clear.
CREATE TABLE authoring_documents (
    id         uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    name       text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 200),
    created_by uuid NOT NULL REFERENCES users (id),
    created_at timestamptz NOT NULL,
    UNIQUE (project_id, name)
);

CREATE TABLE authoring_document_versions (
    id          uuid PRIMARY KEY,
    document_id uuid NOT NULL REFERENCES authoring_documents (id) ON DELETE CASCADE,
    number      integer NOT NULL CHECK (number >= 1),
    format      text NOT NULL CHECK (format IN ('pdf', 'docx', 'markdown', 'text')),
    size_bytes  integer NOT NULL CHECK (size_bytes >= 0),
    -- The file's SHA-256, to say when the same file is uploaded again.
    sha256      text NOT NULL,
    sections    integer NOT NULL CHECK (sections >= 0),
    uploaded_by uuid NOT NULL REFERENCES users (id),
    uploaded_at timestamptz NOT NULL,
    key_id      text NOT NULL,
    nonce       bytea NOT NULL,
    payload     bytea NOT NULL,
    UNIQUE (document_id, number)
);
