-- Meeting notes for lessons too. Notes move to `meeting_notes`, which belongs to either a calendar
-- event or a lesson; existing event notes and their files are copied over. Lessons get their own
-- note takers. For a lesson, occurrence_date is its class date from the schedule ('' while the
-- course has no start date or the lesson's day is not on the schedule).

CREATE TABLE meeting_notes (
    id              TEXT PRIMARY KEY NOT NULL,
    event_id        TEXT REFERENCES calendar_events (id) ON DELETE CASCADE,
    lesson_id       TEXT REFERENCES lessons (id) ON DELETE CASCADE,
    occurrence_date TEXT NOT NULL DEFAULT '',
    author_id       TEXT REFERENCES users (id) ON DELETE SET NULL,
    title           TEXT NOT NULL DEFAULT '',
    body            TEXT NOT NULL DEFAULT '',
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL,
    CHECK ((event_id IS NULL) <> (lesson_id IS NULL))
);
CREATE INDEX idx_meeting_notes_event ON meeting_notes (event_id, occurrence_date);
CREATE INDEX idx_meeting_notes_lesson ON meeting_notes (lesson_id);

CREATE TABLE meeting_note_files (
    note_id  TEXT NOT NULL REFERENCES meeting_notes (id) ON DELETE CASCADE,
    file_id  TEXT NOT NULL REFERENCES files (id) ON DELETE CASCADE,
    position INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (note_id, file_id)
);
CREATE INDEX idx_meeting_note_files_file ON meeting_note_files (file_id);

INSERT INTO meeting_notes (id, event_id, lesson_id, occurrence_date, author_id, title, body, created_at, updated_at)
    SELECT id, event_id, NULL, occurrence_date, author_id, title, body, created_at, updated_at FROM event_notes;
INSERT INTO meeting_note_files (note_id, file_id, position) SELECT note_id, file_id, position FROM event_note_files;
DROP TABLE event_note_files;
DROP TABLE event_notes;

CREATE TABLE lesson_note_takers (
    lesson_id TEXT NOT NULL REFERENCES lessons (id) ON DELETE CASCADE,
    user_id   TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    PRIMARY KEY (lesson_id, user_id)
);
CREATE INDEX idx_lesson_note_takers_user ON lesson_note_takers (user_id);
