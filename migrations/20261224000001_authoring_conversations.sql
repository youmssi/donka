-- A conversation per decision with the authoring assistant (DNK-112): questions and answers about
-- the rules, forms and mappings, and the changes asked, which become proposals (DNK-111). Members
-- read them; the text quotes the documents, so it is sealed (AES-256-GCM under
-- DONKA_DECISION_LOG_KEY, the message id as associated data). They go with the project.
CREATE TABLE authoring_messages (
    id           uuid PRIMARY KEY,
    -- The order they were kept in: a question and its answer can share a timestamp.
    position     bigint GENERATED ALWAYS AS IDENTITY,
    project_id   uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    decision_key text NOT NULL,
    role         text NOT NULL CHECK (role IN ('person', 'assistant')),
    -- Who asked; NULL for the assistant's answers.
    author_id    uuid REFERENCES users (id),
    -- The proposal a change request started, when it did.
    proposal_id  uuid REFERENCES authoring_proposals (id) ON DELETE SET NULL,
    created_at   timestamptz NOT NULL,
    key_id       text NOT NULL,
    nonce        bytea NOT NULL,
    payload      bytea NOT NULL
);

CREATE INDEX authoring_messages_conversation ON authoring_messages (project_id, decision_key, position);
