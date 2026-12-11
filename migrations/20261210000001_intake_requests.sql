-- Intake requests (DNK-93): what an applicant, or a branch agent with a client, answered in
-- Fieldkit, sent by fieldkit-server with the decision the Runtime made on it.
--
-- fieldkit-server sends with a decision-log token of the environment whose Runtime it calls,
-- as a Runtime sends its records. The answers, the result, the consent and the agent are
-- encrypted like a decision record (AES-256-GCM under DONKA_DECISION_LOG_KEY, the request id
-- as associated data); the retention purge removes requests with the records.
CREATE TABLE intake_requests (
    id           uuid PRIMARY KEY,
    project_id   uuid NOT NULL REFERENCES projects (id),
    release_id   uuid NOT NULL REFERENCES releases (id),
    environment  text NOT NULL CHECK (environment IN ('staging', 'production')),
    decision_key text NOT NULL CHECK (char_length(decision_key) BETWEEN 1 AND 200),
    -- The decision record the Runtime sent for the same evaluation, when it sent one.
    decision_id  uuid,
    -- The code Fieldkit gave the applicant; a request sent twice is stored once.
    reference    text NOT NULL UNIQUE CHECK (char_length(reference) BETWEEN 1 AND 200),
    mode         text NOT NULL CHECK (mode IN ('self_service', 'assisted')),
    received_at  timestamptz NOT NULL,
    token_id     uuid NOT NULL REFERENCES decision_log_tokens (id),
    key_id       text NOT NULL,
    nonce        bytea NOT NULL,
    payload      bytea NOT NULL
);
CREATE INDEX intake_requests_recent_idx ON intake_requests (project_id, received_at DESC, id);
CREATE INDEX intake_requests_key_idx ON intake_requests (key_id, id);
CREATE INDEX intake_requests_retention_idx ON intake_requests (received_at);
