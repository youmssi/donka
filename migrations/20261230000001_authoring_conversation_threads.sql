-- Several conversations per decision with the authoring assistant (DNK-126): until now a
-- conversation was every message sharing a project and a decision key, so questions piled up in
-- one thread that could be neither named, nor put aside, nor removed. A thread is now its own
-- row: members read the threads of a decision, start another one, and owners archive or remove
-- one. The messages keep their sealed payload and their order untouched.
CREATE TABLE authoring_conversations (
    id           uuid PRIMARY KEY,
    project_id   uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    decision_key text NOT NULL,
    -- What the thread is about, taken from its first question and renamable. NULL where no one
    -- named it: the threads this migration takes over, which the interface shows by their date.
    -- The messages are sealed, so only Studio can read a question: SQL cannot fill this in.
    title        text,
    created_at   timestamptz NOT NULL,
    -- Put aside: hidden from the list, kept whole for the audit. Removing is a separate act,
    -- reserved to owners and refused while an accepted proposal rests on the thread.
    archived_at  timestamptz
);

-- The threads of a decision, newest first, the archived ones apart.
CREATE INDEX authoring_conversations_decision
    ON authoring_conversations (project_id, decision_key, created_at DESC);

ALTER TABLE authoring_messages
    ADD COLUMN conversation_id uuid REFERENCES authoring_conversations (id) ON DELETE CASCADE;

-- Every conversation already kept becomes one thread, created at its first question so the list
-- reads in the order the work happened. `decision_key` stays on the messages: it is what the
-- index below answers from, and it keeps the queries that do not know about threads working.
INSERT INTO authoring_conversations (id, project_id, decision_key, title, created_at, archived_at)
SELECT gen_random_uuid(), project_id, decision_key, NULL, min(created_at), NULL
FROM authoring_messages
GROUP BY project_id, decision_key;

UPDATE authoring_messages AS m
SET conversation_id = c.id
FROM authoring_conversations AS c
WHERE c.project_id = m.project_id AND c.decision_key = m.decision_key;

ALTER TABLE authoring_messages ALTER COLUMN conversation_id SET NOT NULL;

-- The messages of one thread, in the order they were kept.
CREATE INDEX authoring_messages_thread ON authoring_messages (conversation_id, position);
