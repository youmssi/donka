-- A draft from the playground (DNK-58) is compared with production like a pending release, but
-- it has no approval, and no release when production has none yet.
ALTER TABLE analysis_jobs ALTER COLUMN approval_id DROP NOT NULL;
ALTER TABLE analysis_jobs ALTER COLUMN release_id DROP NOT NULL;
ALTER TABLE analysis_jobs
    ADD COLUMN source text NOT NULL DEFAULT 'approval' CHECK (source IN ('approval', 'draft')),
    ADD CONSTRAINT analysis_jobs_approval_or_draft CHECK (
        (source = 'approval' AND approval_id IS NOT NULL AND release_id IS NOT NULL)
        OR (source = 'draft' AND approval_id IS NULL)
    );
