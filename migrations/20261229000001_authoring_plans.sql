-- Decisions found across documents, drafted one by one, with coverage (DNK-123, ADR-015). Once a
-- reading is confirmed, an editor can ask for a plan: its rules grouped into decisions, each
-- drafted alone (each kept draft becomes a proposal), and a coverage report. A reading keeps its
-- latest plan. What the plan found (the grouping, the rules, the coverage) quotes the documents,
-- so it is sealed with the rest of the reading; its state and counts are in clear.
ALTER TABLE authoring_readings
    ADD COLUMN plan_status text CHECK (plan_status IN ('drafting', 'ready', 'failed')),
    ADD COLUMN plan_requested_by uuid REFERENCES users (id),
    ADD COLUMN plan_requested_at timestamptz,
    -- Drafts made of each decision, the one passing the most scenarios kept.
    ADD COLUMN plan_drafts integer NOT NULL DEFAULT 1 CHECK (plan_drafts BETWEEN 1 AND 3),
    ADD COLUMN plan_decisions integer NOT NULL DEFAULT 0 CHECK (plan_decisions >= 0),
    ADD COLUMN plan_drafted integer NOT NULL DEFAULT 0 CHECK (plan_drafted >= 0),
    ADD COLUMN plan_input_tokens bigint NOT NULL DEFAULT 0,
    ADD COLUMN plan_output_tokens bigint NOT NULL DEFAULT 0,
    ADD COLUMN plan_seconds double precision NOT NULL DEFAULT 0,
    -- Why the plan stopped, when plan_status is failed.
    ADD COLUMN plan_error text;
