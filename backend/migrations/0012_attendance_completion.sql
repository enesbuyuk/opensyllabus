-- Lessons can be completed from attendance, and the instructor can complete them for a student.

-- A student marked present or late at the lesson's class (same course week and day) completes it.
ALTER TABLE lessons ADD COLUMN complete_on_attendance INTEGER NOT NULL DEFAULT 0 CHECK (complete_on_attendance IN (0, 1));

-- Who recorded the completion.
ALTER TABLE lesson_progress ADD COLUMN source TEXT NOT NULL DEFAULT 'student' CHECK (source IN ('student', 'instructor', 'attendance'));
