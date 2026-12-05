-- Which pages students open and how long they stay active on them, for the instructor's reports.
-- No address or browser details are kept.
CREATE TABLE page_views (
    id           TEXT PRIMARY KEY NOT NULL,
    user_id      TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    -- NULL for pages that span courses (dashboard, calendar and so on).
    course_id    TEXT REFERENCES courses (id) ON DELETE CASCADE,
    path         TEXT NOT NULL,
    category     TEXT NOT NULL,
    entity_id    TEXT,
    viewed_at    TEXT NOT NULL,
    last_seen_at TEXT NOT NULL,
    -- Time the page was visible while the student was active, measured by the server between signals.
    seconds      INTEGER NOT NULL DEFAULT 0 CHECK (seconds >= 0)
);
CREATE INDEX idx_page_views_user ON page_views (user_id, viewed_at);
CREATE INDEX idx_page_views_path ON page_views (user_id, path, last_seen_at);
