-- The intake queue for branch staff (DNK-81): each request sent from Fieldkit has a status, an
-- owner and its calls, so an account officer calls the applicant back quickly and the bank sees
-- how long each request has waited. Only what follows a request up is stored here, in clear:
-- no answer, no phone number (those stay sealed in the request's payload).
ALTER TABLE intake_requests
    ADD COLUMN status text NOT NULL DEFAULT 'pre_qualified' CHECK (status IN (
        'pre_qualified', 'contacted', 'in_verification', 'sent_on', 'abandoned', 'not_eligible')),
    -- The result Fieldkit showed: favourable, to review or unfavourable.
    ADD COLUMN outcome text CHECK (outcome IN ('favourable', 'review', 'unfavourable')),
    -- The branch the applicant chose, when the form asks.
    ADD COLUMN branch text CHECK (char_length(branch) BETWEEN 1 AND 200),
    ADD COLUMN assignee_id uuid REFERENCES users (id) ON DELETE SET NULL,
    ADD COLUMN assigned_at timestamptz,
    -- The first call, reached or not: the request was followed up.
    ADD COLUMN contacted_at timestamptz,
    -- When its owner was told it waited past the target delay; once per request.
    ADD COLUMN overdue_notified_at timestamptz;
CREATE INDEX intake_requests_queue_idx ON intake_requests (project_id, status, received_at);
CREATE INDEX intake_requests_overdue_idx ON intake_requests (received_at)
    WHERE status = 'pre_qualified' AND contacted_at IS NULL AND overdue_notified_at IS NULL;

-- Each call an officer makes: when, how it went and the next appointment. No free text, so no
-- personal data lands here in clear.
CREATE TABLE intake_calls (
    id               uuid PRIMARY KEY,
    request_id       uuid NOT NULL REFERENCES intake_requests (id) ON DELETE CASCADE,
    called_at        timestamptz NOT NULL,
    called_by        uuid NOT NULL REFERENCES users (id),
    outcome          text NOT NULL CHECK (outcome IN ('reached', 'no_answer', 'wrong_number', 'call_back_later')),
    next_appointment timestamptz
);
CREATE INDEX intake_calls_request_idx ON intake_calls (request_id, called_at);

-- Who a new request goes to, by product (decision) and branch; the most specific rule wins.
CREATE TABLE intake_assignment_rules (
    id           uuid PRIMARY KEY,
    project_id   uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    decision_key text CHECK (char_length(decision_key) BETWEEN 1 AND 200),
    branch       text CHECK (char_length(branch) BETWEEN 1 AND 200),
    assignee_id  uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    created_by   uuid NOT NULL REFERENCES users (id),
    created_at   timestamptz NOT NULL,
    UNIQUE NULLS NOT DISTINCT (project_id, decision_key, branch)
);

-- The outbox of overdue notices, delivered by the shared email worker.
CREATE TABLE intake_overdue_emails (
    id              uuid PRIMARY KEY,
    request_id      uuid NOT NULL REFERENCES intake_requests (id) ON DELETE CASCADE,
    recipient       text NOT NULL,
    subject         text NOT NULL,
    body            text NOT NULL,
    created_at      timestamptz NOT NULL,
    attempts        integer NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    next_attempt_at timestamptz NOT NULL,
    sent_at         timestamptz,
    abandoned_at    timestamptz,
    last_error      text
);
CREATE INDEX intake_overdue_emails_due ON intake_overdue_emails (next_attempt_at)
    WHERE sent_at IS NULL AND abandoned_at IS NULL;
