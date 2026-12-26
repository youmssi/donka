-- Call-back numbers on intake requests (DNK-80): after the result, an applicant may leave a
-- phone number for a call back. It is stored only with the consent they gave (when, and the
-- text they read), sealed in the request's payload with the answers, and erased after
-- DONKA_INTAKE_CALLBACK_DAYS unless staff have opened a file on the request.
ALTER TABLE intake_requests
    -- When the applicant left a number; one per request.
    ADD COLUMN callback_at timestamptz,
    -- When the number is erased, unless a file is opened first.
    ADD COLUMN callback_erase_at timestamptz,
    -- When it was erased: the request keeps that it had one.
    ADD COLUMN callback_erased_at timestamptz,
    -- When branch staff opened a file on the request (DNK-81); the number is then kept with it.
    ADD COLUMN file_opened_at timestamptz;
CREATE INDEX intake_requests_callback_erase_idx ON intake_requests (callback_erase_at)
    WHERE callback_erase_at IS NOT NULL;
