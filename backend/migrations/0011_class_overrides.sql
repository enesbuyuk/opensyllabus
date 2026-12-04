-- One-off changes to a single class: course day `day_number` of week `week_number` is moved,
-- retimed or held somewhere else. Keyed like attendance, so records stay with the class. A NULL
-- column keeps following the weekly schedule; start_time and end_time are overridden together.

CREATE TABLE class_overrides (
    course_id   TEXT NOT NULL REFERENCES courses (id) ON DELETE CASCADE,
    week_number INTEGER NOT NULL CHECK (week_number >= 1),
    day_number  INTEGER NOT NULL CHECK (day_number BETWEEN 1 AND 7),
    date        TEXT,  -- YYYY-MM-DD in the schedule timezone
    start_time  TEXT,  -- HH:MM
    end_time    TEXT,  -- HH:MM, only meaningful with start_time
    location    TEXT,
    meeting_url TEXT,
    note        TEXT NOT NULL DEFAULT '',
    updated_by  TEXT REFERENCES users (id) ON DELETE SET NULL,
    updated_at  TEXT NOT NULL,
    PRIMARY KEY (course_id, week_number, day_number)
);
