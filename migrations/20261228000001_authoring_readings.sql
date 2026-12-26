-- Documents read section by section before drafting (DNK-122, ADR-015). A reading runs in the
-- background: each section alone gives the rules it states and the data they use; the data are
-- merged into one list that an editor corrects and confirms, and the confirmed list becomes the
-- input contract a proposal is drafted with. What each section gave and the data quote the
-- documents, so they are sealed (AES-256-GCM under DONKA_DECISION_LOG_KEY, the reading id as
-- associated data); the state, the documents' names and the counts are in clear.
CREATE TABLE authoring_readings (
    id             uuid PRIMARY KEY,
    project_id     uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    status         text NOT NULL CHECK (status IN ('reading', 'ready', 'failed', 'confirmed')),
    -- [{ "id", "name", "version" }]: the document versions read.
    documents      jsonb NOT NULL,
    requested_by   uuid NOT NULL REFERENCES users (id),
    requested_at   timestamptz NOT NULL,
    model          text,
    sections_total integer NOT NULL DEFAULT 0 CHECK (sections_total >= 0),
    sections_read  integer NOT NULL DEFAULT 0 CHECK (sections_read >= 0),
    rules          integer NOT NULL DEFAULT 0 CHECK (rules >= 0),
    fields         integer NOT NULL DEFAULT 0 CHECK (fields >= 0),
    calls          integer NOT NULL DEFAULT 0 CHECK (calls >= 0),
    input_tokens   bigint NOT NULL DEFAULT 0,
    output_tokens  bigint NOT NULL DEFAULT 0,
    seconds        double precision NOT NULL DEFAULT 0,
    -- Why the reading stopped, when status is failed.
    error          text,
    confirmed_by   uuid REFERENCES users (id),
    confirmed_at   timestamptz,
    key_id         text NOT NULL,
    nonce          bytea NOT NULL,
    payload        bytea NOT NULL
);

CREATE INDEX authoring_readings_project ON authoring_readings (project_id, requested_at DESC);

-- The reading a proposal was drafted with, when it was.
ALTER TABLE authoring_proposals ADD COLUMN reading_id uuid REFERENCES authoring_readings (id);
