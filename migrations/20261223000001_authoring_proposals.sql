-- Proposals the authoring assistant drafts from the library (DNK-111, ADR-013). A proposal is
-- drafted in the background, then an editor accepts all or part of it into the decision's draft,
-- or discards it. The request, the proposal and its checks quote the documents, so they are sealed
-- together (AES-256-GCM under DONKA_DECISION_LOG_KEY, the proposal id as associated data); the
-- decision key, the state, the documents' names and the model's counts are in clear.
CREATE TABLE authoring_proposals (
    id            uuid PRIMARY KEY,
    project_id    uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    decision_key  text NOT NULL,
    -- The decision the proposal changes; NULL for a new decision.
    decision_id   uuid REFERENCES decisions (id),
    status        text NOT NULL CHECK (status IN ('drafting', 'ready', 'failed', 'accepted', 'discarded')),
    -- [{ "id", "name", "version" }]: the document versions it was drafted from.
    documents     jsonb NOT NULL,
    requested_by  uuid NOT NULL REFERENCES users (id),
    requested_at  timestamptz NOT NULL,
    model         text,
    attempts      integer NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    passed        boolean,
    input_tokens  bigint NOT NULL DEFAULT 0,
    output_tokens bigint NOT NULL DEFAULT 0,
    seconds       double precision NOT NULL DEFAULT 0,
    -- Why no proposal came back, when status is failed.
    error         text,
    -- What an editor took: { "graph": bool, "scenarios": [index] }.
    accepted      jsonb,
    decided_by    uuid REFERENCES users (id),
    decided_at    timestamptz,
    key_id        text NOT NULL,
    nonce         bytea NOT NULL,
    payload       bytea NOT NULL
);

CREATE INDEX authoring_proposals_project ON authoring_proposals (project_id, requested_at DESC);
