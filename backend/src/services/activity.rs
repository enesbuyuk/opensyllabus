//! Records which pages students open and how long they stay on them.

use chrono::{DateTime, Duration, Utc};
use sqlx::SqlitePool;

use crate::{
    auth::access,
    errors::AppResult,
    models::user::User,
    util::{fmt_ts, new_id},
};

/// A repeat of the same page within this time is the same visit (reloads, going back and forth).
const SAME_VISIT_MINUTES: i64 = 2;
/// A signal that arrives later than this after the previous one adds no time.
const MAX_GAP_SECONDS: i64 = 90;
/// After this long without signals, a signal starts a new visit.
const VISIT_EXPIRES_MINUTES: i64 = 30;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    /// The page was opened.
    View,
    /// The page is still visible and in use.
    Ping,
    /// The page became visible again; the time away does not count.
    Resume,
}

/// Category and entity of an application path; `None` for paths that are not tracked.
fn classify(path: &str) -> Option<(&'static str, Option<&str>)> {
    let mut parts = path.trim_matches('/').split('/');
    let (first, id, rest) = (parts.next().unwrap_or(""), parts.next(), parts.next());
    if rest.is_some() {
        return None;
    }
    Some(match (first, id) {
        ("", None) => ("dashboard", None),
        ("courses", id) => ("courses", id),
        ("curriculum", None) => ("curriculum", None),
        ("weeks", Some(id)) => ("curriculum", Some(id)),
        ("lessons", Some(id)) => ("lessons", Some(id)),
        ("assignments", id) => ("assignments", id),
        ("calendar", None) => ("calendar", None),
        ("meeting-notes", None) => ("meeting_notes", None),
        ("resources", id) => ("resources", id),
        ("announcements", None) => ("announcements", None),
        ("progress", None) => ("progress", None),
        ("settings", None) => ("settings", None),
        _ => return None,
    })
}

/// The course the page belongs to, if the student may open it. `Err` side of the option means the
/// page is not recorded at all.
async fn course_of(pool: &SqlitePool, user: &User, category: &str, path: &str, entity: &str, today: &str) -> Option<Option<String>> {
    match category {
        "courses" => access::course_for(pool, user, entity).await.ok().map(|c| Some(c.id)),
        "curriculum" if path.starts_with("/weeks/") => access::week_for(pool, user, entity, today).await.ok().map(|(_, c)| Some(c.id)),
        "lessons" => access::lesson_for(pool, user, entity, today).await.ok().map(|(.., c)| Some(c.id)),
        "assignments" => sqlx::query_scalar(
            "SELECT a.course_id FROM assignments a JOIN course_enrollments e ON e.course_id = a.course_id AND e.user_id = ?
                 WHERE a.id = ? AND a.status <> 'draft'",
        )
        .bind(&user.id)
        .bind(entity)
        .fetch_optional(pool)
        .await
        .ok()?
        .map(Some),
        "resources" => sqlx::query_scalar(
            "SELECT r.course_id FROM resources r JOIN course_enrollments e ON e.course_id = r.course_id AND e.user_id = ?
                 WHERE r.id = ?",
        )
        .bind(&user.id)
        .bind(entity)
        .fetch_optional(pool)
        .await
        .ok()?
        .map(Some),
        _ => None,
    }
}

/// Stores one signal from a student's browser. Instructors and unknown pages are ignored.
pub async fn record(pool: &SqlitePool, user: &User, path: &str, signal: Signal, today: &str, at: DateTime<Utc>) -> AppResult<()> {
    if user.is_admin() {
        return Ok(());
    }
    let Some((category, entity)) = classify(path) else { return Ok(()) };
    let window = if signal == Signal::View { SAME_VISIT_MINUTES } else { VISIT_EXPIRES_MINUTES };
    let open: Option<(String, String)> = sqlx::query_as(
        "SELECT id, last_seen_at FROM page_views WHERE user_id = ? AND path = ? AND last_seen_at > ? ORDER BY last_seen_at DESC LIMIT 1",
    )
    .bind(&user.id)
    .bind(path)
    .bind(fmt_ts(at - Duration::minutes(window)))
    .fetch_optional(pool)
    .await?;
    if let Some((id, last_seen)) = open {
        let gap = DateTime::parse_from_rfc3339(&last_seen).map(|t| (at - t.with_timezone(&Utc)).num_seconds()).unwrap_or(0);
        let add = if signal == Signal::Ping && (0..=MAX_GAP_SECONDS).contains(&gap) { gap } else { 0 };
        sqlx::query("UPDATE page_views SET last_seen_at = ?, seconds = seconds + ? WHERE id = ?")
            .bind(fmt_ts(at))
            .bind(add)
            .bind(id)
            .execute(pool)
            .await?;
        return Ok(());
    }
    let course = match entity {
        Some(entity) => match course_of(pool, user, category, path, entity, today).await {
            Some(course) => course,
            None => return Ok(()),
        },
        None => None,
    };
    sqlx::query(
        "INSERT INTO page_views (id, user_id, course_id, path, category, entity_id, viewed_at, last_seen_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(new_id())
    .bind(&user.id)
    .bind(course)
    .bind(path)
    .bind(category)
    .bind(entity)
    .bind(fmt_ts(at))
    .bind(fmt_ts(at))
    .execute(pool)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths() {
        assert_eq!(classify("/"), Some(("dashboard", None)));
        assert_eq!(classify("/lessons/abc"), Some(("lessons", Some("abc"))));
        assert_eq!(classify("/weeks/w"), Some(("curriculum", Some("w"))));
        assert_eq!(classify("/admin/reports"), None);
        assert_eq!(classify("/lessons"), None);
        assert_eq!(classify("/nope"), None);
    }
}
