-- Who read each document version and how much text each page gave (DNK-121, ADR-015): Studio
-- itself, a Docling service or the vision model, and per page the letters read, so a page that
-- gave almost nothing is flagged for a person to check. A picture (PNG, JPEG) is a format now.
ALTER TABLE authoring_document_versions
    ADD COLUMN read_by text NOT NULL DEFAULT 'studio'
        CHECK (read_by IN ('studio', 'docling', 'vision')),
    ADD COLUMN pages jsonb NOT NULL DEFAULT '[]'::jsonb;

ALTER TABLE authoring_document_versions
    DROP CONSTRAINT authoring_document_versions_format_check,
    ADD CONSTRAINT authoring_document_versions_format_check
        CHECK (format IN ('pdf', 'docx', 'markdown', 'text', 'image'));
