//! Lesson completions that follow attendance. They are stored as `lesson_progress` rows with
//! source `attendance`, so every progress figure counts them like any other completion.

use sqlx::SqliteConnection;

use crate::errors::AppResult;

/// Brings the attendance completions of one lesson in line with its setting and the attendance
/// records, for one student or for everyone. Completions recorded by a student or the instructor
/// are never touched. Safe to run any number of times.
pub async fn sync_lesson(conn: &mut SqliteConnection, lesson_id: &str, student_id: Option<&str>) -> AppResult<()> {
    sqlx::query(
        "DELETE FROM lesson_progress
         WHERE lesson_id = ?1 AND source = 'attendance' AND (?2 IS NULL OR user_id = ?2)
           AND NOT EXISTS (
             SELECT 1 FROM lessons l JOIN weeks w ON w.id = l.week_id
             JOIN attendance a ON a.course_id = w.course_id AND a.week_number = w.week_number AND a.day_number = l.day_number
             WHERE l.id = ?1 AND l.complete_on_attendance = 1 AND a.student_id = lesson_progress.user_id AND a.status IN ('present', 'late'))",
    )
    .bind(lesson_id)
    .bind(student_id)
    .execute(&mut *conn)
    .await?;
    // Dated by when attendance was taken, so switching the setting on later does not look like new activity.
    sqlx::query(
        "INSERT OR IGNORE INTO lesson_progress (id, lesson_id, user_id, completed_at, source)
         SELECT lower(hex(randomblob(16))), l.id, a.student_id, a.marked_at, 'attendance'
         FROM lessons l JOIN weeks w ON w.id = l.week_id
         JOIN attendance a ON a.course_id = w.course_id AND a.week_number = w.week_number AND a.day_number = l.day_number
         WHERE l.id = ?1 AND l.complete_on_attendance = 1 AND a.status IN ('present', 'late') AND (?2 IS NULL OR a.student_id = ?2)",
    )
    .bind(lesson_id)
    .bind(student_id)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Syncs the lessons taught in one class (a course day of a course week) after its attendance changed.
pub async fn sync_class(conn: &mut SqliteConnection, course_id: &str, week_number: i64, day_number: i64) -> AppResult<()> {
    let lessons: Vec<String> = sqlx::query_scalar(
        "SELECT l.id FROM lessons l JOIN weeks w ON w.id = l.week_id
         WHERE w.course_id = ? AND w.week_number = ? AND l.day_number = ? AND l.complete_on_attendance = 1",
    )
    .bind(course_id)
    .bind(week_number)
    .bind(day_number)
    .fetch_all(&mut *conn)
    .await?;
    for id in lessons {
        sync_lesson(conn, &id, None).await?;
    }
    Ok(())
}
