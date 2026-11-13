-- Meeting notes on calendar events. The instructor picks who may write notes for an event (note
-- takers); admins always may. A note belongs to one occurrence of the event (occurrence_date is
-- YYYY-MM-DD in the event's timezone; a one-off event uses the date it starts on).

CREATE TABLE event_note_takers (
    event_id TEXT NOT NULL REFERENCES calendar_events (id) ON DELETE CASCADE,
    user_id  TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    PRIMARY KEY (event_id, user_id)
);
CREATE INDEX idx_event_note_takers_user ON event_note_takers (user_id);

CREATE TABLE event_notes (
    id              TEXT PRIMARY KEY NOT NULL,
    event_id        TEXT NOT NULL REFERENCES calendar_events (id) ON DELETE CASCADE,
    occurrence_date TEXT NOT NULL,
    author_id       TEXT REFERENCES users (id) ON DELETE SET NULL,
    title           TEXT NOT NULL DEFAULT '',
    body            TEXT NOT NULL DEFAULT '',
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL
);
CREATE INDEX idx_event_notes_event ON event_notes (event_id, occurrence_date);

CREATE TABLE event_note_files (
    note_id  TEXT NOT NULL REFERENCES event_notes (id) ON DELETE CASCADE,
    file_id  TEXT NOT NULL REFERENCES files (id) ON DELETE CASCADE,
    position INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (note_id, file_id)
);
CREATE INDEX idx_event_note_files_file ON event_note_files (file_id);
