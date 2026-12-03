-- DNK-78: a production release can be approved to take effect at a set instant. The approval
-- carries the instant, because the date is part of what the second owner approves; the
-- deployment carries it onward, because that is what the artifact is written from.
--
-- The zone is kept beside the instant for the reader alone: the instant decides, and the
-- Runtime compares in UTC, but a document that says "1 January, 00:00 Africa/Douala" tells an
-- auditor what the bank published, which "2026-12-31T23:00:00Z" does not.
ALTER TABLE approvals
    ADD COLUMN effective_at timestamptz,
    ADD COLUMN effective_zone text
        CHECK (effective_zone IS NULL OR char_length(btrim(effective_zone)) BETWEEN 1 AND 64),
    -- A zone without an instant would name a moment that does not exist.
    ADD CONSTRAINT approvals_effective_zone_needs_an_instant
        CHECK (effective_zone IS NULL OR effective_at IS NOT NULL);

ALTER TABLE deployments
    ADD COLUMN effective_at timestamptz,
    ADD COLUMN effective_zone text,
    -- When Studio recorded that the instant had passed. Only to keep that record once: the
    -- switch itself is the Runtime's, from the artifact it already holds.
    ADD COLUMN applied_at timestamptz,
    ADD CONSTRAINT deployments_applied_needs_a_schedule
        CHECK (applied_at IS NULL OR effective_at IS NOT NULL);

-- The pass that records a schedule as applied reads only what is published, due and not yet
-- recorded, so it never walks the whole table.
CREATE INDEX deployments_due_schedule_idx ON deployments (effective_at)
    WHERE effective_at IS NOT NULL AND applied_at IS NULL AND published_at IS NOT NULL;
