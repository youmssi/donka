-- Verification at the branch (DNK-82): an officer checks a request's documents and core banking
-- data, the environment's Runtime evaluates the verified values, and the gaps with what the
-- applicant declared online are kept. What was verified is sealed in the request's payload, like
-- its answers; only where the verification stands is stored here in clear.

-- How a product's requests are verified, set by an owner.
CREATE TABLE verification_settings (
    project_id         uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    decision_key       text NOT NULL CHECK (char_length(decision_key) BETWEEN 1 AND 200),
    -- The documents the product asks for: [{ key, label, required, expires }].
    checklist          jsonb NOT NULL DEFAULT '[]',
    -- A declared number further than this from the verified one sends the request to review.
    gap_percent        integer NOT NULL DEFAULT 10 CHECK (gap_percent BETWEEN 0 AND 1000),
    -- An override needs a second person.
    second_person      boolean NOT NULL DEFAULT false,
    -- The decision that finds a customer in the core banking system by customer number.
    lookup_decision    text CHECK (char_length(lookup_decision) BETWEEN 1 AND 200),
    -- The decision that screens the applicant (sanctions, politically exposed persons).
    screening_decision text CHECK (char_length(screening_decision) BETWEEN 1 AND 200),
    updated_by         uuid REFERENCES users (id) ON DELETE SET NULL,
    updated_at         timestamptz NOT NULL,
    PRIMARY KEY (project_id, decision_key)
);

-- The Runtime token Studio calls an environment's Runtime with for a project, issued when an
-- owner saves the settings. Its value is sealed with the decision-log key; the token itself is
-- listed with the project's tokens and can be revoked there.
CREATE TABLE verification_tokens (
    project_id  uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    environment text NOT NULL CHECK (environment IN ('staging', 'production')),
    token_id    uuid NOT NULL REFERENCES runtime_tokens (id),
    key_id      text NOT NULL,
    nonce       bytea NOT NULL,
    sealed      bytea NOT NULL,
    PRIMARY KEY (project_id, environment)
);

ALTER TABLE intake_requests
    ADD COLUMN verification_state text CHECK (verification_state IN (
        'review', 'passed', 'compliance', 'pending_confirmation', 'overridden')),
    ADD COLUMN verified_at timestamptz,
    ADD COLUMN verified_by uuid REFERENCES users (id) ON DELETE SET NULL,
    -- The result an officer chose instead of the verified one, and who confirmed it.
    ADD COLUMN override_outcome text CHECK (override_outcome IN ('favourable', 'review', 'unfavourable')),
    ADD COLUMN override_by uuid REFERENCES users (id) ON DELETE SET NULL,
    ADD COLUMN override_at timestamptz,
    ADD COLUMN override_confirmed_by uuid REFERENCES users (id) ON DELETE SET NULL,
    ADD COLUMN override_confirmed_at timestamptz;
CREATE INDEX intake_requests_verification_idx ON intake_requests (project_id, verification_state)
    WHERE verification_state IS NOT NULL;
