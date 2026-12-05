-- A single class can be called off. It stays on the calendar, marked as cancelled, and takes no attendance.
ALTER TABLE class_overrides ADD COLUMN cancelled INTEGER NOT NULL DEFAULT 0 CHECK (cancelled IN (0, 1));
