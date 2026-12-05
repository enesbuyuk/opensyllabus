//! Student activity: the signal sent by the browser and the instructor's summary of it.

use std::collections::{BTreeMap, HashMap};

use axum::{
    extract::{Path, Query, State},
    response::Response,
};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use super::{json, no_content, ApiJson};
use crate::{
    auth::{access, AdminUser, AuthUser},
    errors::AppResult,
    services::activity::{self, Signal},
    util::fmt_ts,
    AppState,
};

#[derive(Deserialize, ToSchema)]
pub struct ActivitySignal {
    /// Application path, such as `/lessons/{id}`.
    pub path: String,
    /// `view` (default), `ping` or `resume`.
    #[serde(default)]
    pub kind: String,
}

#[utoipa::path(post, path = "/api/v1/me/activity", tag = "analytics", request_body = ActivitySignal, responses((status = 204)))]
pub async fn track(State(state): State<AppState>, user: AuthUser, ApiJson(req): ApiJson<ActivitySignal>) -> AppResult<Response> {
    let signal = match req.kind.as_str() {
        "ping" => Signal::Ping,
        "resume" => Signal::Resume,
        _ => Signal::View,
    };
    if req.path.len() <= 200 {
        activity::record(&state.pool, &user, &req.path, signal, &state.today(), Utc::now()).await?;
    }
    Ok(no_content())
}

#[derive(Deserialize, IntoParams)]
pub struct ActivityQuery {
    /// Length of the period ending now; 0 means everything. Defaults to 30.
    pub days: Option<i64>,
}

#[derive(Serialize, ToSchema)]
pub struct CategoryActivity {
    pub category: String,
    pub visits: i64,
    pub seconds: i64,
}

#[derive(Serialize, ToSchema)]
pub struct PageActivity {
    pub category: String,
    pub path: String,
    /// Title of the lesson, assignment, resource, week or course; empty for list pages.
    pub title: String,
    pub visits: i64,
    pub seconds: i64,
    pub last_at: String,
}

#[derive(Serialize, ToSchema)]
pub struct DayActivity {
    /// Date in the platform timezone.
    pub date: String,
    pub visits: i64,
    pub seconds: i64,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct HistoryItem {
    /// `sign_in`, `lesson` or `submission`.
    pub kind: String,
    pub title: String,
    pub at: String,
}

#[derive(Serialize, ToSchema)]
pub struct StudentActivity {
    pub student_id: String,
    pub last_seen_at: Option<String>,
    pub active_days: i64,
    pub visits: i64,
    pub seconds: i64,
    pub sign_ins: i64,
    /// Most time first.
    pub categories: Vec<CategoryActivity>,
    /// The ten most used pages.
    pub pages: Vec<PageActivity>,
    pub daily: Vec<DayActivity>,
    /// Latest sign-ins, lesson completions and submissions.
    pub history: Vec<HistoryItem>,
}

#[derive(Serialize, ToSchema)]
pub struct CourseActivity {
    /// When page tracking recorded its first visit.
    pub tracking_since: Option<String>,
    pub students: Vec<StudentActivity>,
}

#[derive(sqlx::FromRow)]
struct ViewRow {
    user_id: String,
    path: String,
    category: String,
    viewed_at: String,
    last_seen_at: String,
    seconds: i64,
    title: String,
}

fn summarise(student_id: String, views: &[&ViewRow], tz: chrono_tz::Tz) -> StudentActivity {
    let mut categories: HashMap<&str, (i64, i64)> = HashMap::new();
    let mut pages: HashMap<&str, PageActivity> = HashMap::new();
    let mut daily: BTreeMap<String, (i64, i64)> = BTreeMap::new();
    for v in views {
        let c = categories.entry(&v.category).or_default();
        *c = (c.0 + 1, c.1 + v.seconds);
        let p = pages.entry(&v.path).or_insert_with(|| PageActivity {
            category: v.category.clone(),
            path: v.path.clone(),
            title: v.title.clone(),
            visits: 0,
            seconds: 0,
            last_at: String::new(),
        });
        p.visits += 1;
        p.seconds += v.seconds;
        p.last_at = p.last_at.clone().max(v.last_seen_at.clone());
        if let Ok(t) = DateTime::parse_from_rfc3339(&v.viewed_at) {
            let d = daily.entry(t.with_timezone(&tz).format("%Y-%m-%d").to_string()).or_default();
            *d = (d.0 + 1, d.1 + v.seconds);
        }
    }
    let mut categories: Vec<CategoryActivity> = categories
        .into_iter()
        .map(|(category, (visits, seconds))| CategoryActivity { category: category.into(), visits, seconds })
        .collect();
    categories.sort_by(|a, b| (b.seconds, b.visits, &a.category).cmp(&(a.seconds, a.visits, &b.category)));
    let mut pages: Vec<PageActivity> = pages.into_values().collect();
    pages.sort_by(|a, b| (b.seconds, b.visits, &a.path).cmp(&(a.seconds, a.visits, &b.path)));
    pages.truncate(10);
    StudentActivity {
        student_id,
        last_seen_at: views.iter().map(|v| v.last_seen_at.clone()).max(),
        active_days: daily.len() as i64,
        visits: views.len() as i64,
        seconds: views.iter().map(|v| v.seconds).sum(),
        sign_ins: 0,
        categories,
        pages,
        daily: daily.into_iter().map(|(date, (visits, seconds))| DayActivity { date, visits, seconds }).collect(),
        history: vec![],
    }
}

/// How often and where the course's students have been: pages of this course plus the pages that
/// span courses.
#[utoipa::path(get, path = "/api/v1/courses/{id}/report/activity", tag = "analytics", params(("id" = String, Path), ActivityQuery), responses((status = 200, body = CourseActivity)))]
pub async fn course_activity(
    State(state): State<AppState>,
    admin: AdminUser,
    Path(id): Path<String>,
    Query(q): Query<ActivityQuery>,
) -> AppResult<Response> {
    let course = access::course_for(&state.pool, &admin, &id).await?;
    let days = q.days.unwrap_or(30).clamp(0, 3650);
    // Empty sorts before every timestamp.
    let since = if days == 0 { String::new() } else { fmt_ts(Utc::now() - Duration::days(days)) };
    let students: Vec<String> = sqlx::query_scalar(
        "SELECT u.id FROM users u JOIN course_enrollments e ON e.user_id = u.id WHERE e.course_id = ? AND u.role = 'student'",
    )
    .bind(&course.id)
    .fetch_all(&state.pool)
    .await?;
    let views: Vec<ViewRow> = sqlx::query_as(
        "SELECT v.user_id, v.path, v.category, v.viewed_at, v.last_seen_at, v.seconds,
                COALESCE(l.title, a.title, r.title, 'Week ' || w.week_number || ' · ' || w.title, c.title, '') AS title
         FROM page_views v
         JOIN course_enrollments e ON e.user_id = v.user_id AND e.course_id = ?1
         LEFT JOIN lessons l ON v.category = 'lessons' AND l.id = v.entity_id
         LEFT JOIN assignments a ON v.category = 'assignments' AND a.id = v.entity_id
         LEFT JOIN resources r ON v.category = 'resources' AND r.id = v.entity_id
         LEFT JOIN weeks w ON v.category = 'curriculum' AND w.id = v.entity_id
         LEFT JOIN courses c ON v.category = 'courses' AND c.id = v.entity_id
         WHERE (v.course_id = ?1 OR v.course_id IS NULL) AND v.viewed_at >= ?2",
    )
    .bind(&course.id)
    .bind(&since)
    .fetch_all(&state.pool)
    .await?;
    let tz = state.timezone();
    let mut out = Vec::with_capacity(students.len());
    for student in students {
        let own: Vec<&ViewRow> = views.iter().filter(|v| v.user_id == student).collect();
        let mut summary = summarise(student.clone(), &own, tz);
        summary.sign_ins =
            sqlx::query_scalar("SELECT COUNT(*) FROM audit_logs WHERE actor_id = ? AND action = 'auth.login' AND created_at >= ?")
                .bind(&student)
                .bind(&since)
                .fetch_one(&state.pool)
                .await?;
        summary.history = sqlx::query_as(
            "SELECT * FROM (
                SELECT 'sign_in' AS kind, '' AS title, created_at AS at FROM audit_logs WHERE actor_id = ?1 AND action = 'auth.login'
                UNION ALL
                SELECT 'lesson', l.title, p.completed_at FROM lesson_progress p
                  JOIN lessons l ON l.id = p.lesson_id JOIN weeks w ON w.id = l.week_id
                  WHERE p.user_id = ?1 AND w.course_id = ?2 AND p.source = 'student'
                UNION ALL
                SELECT 'submission', a.title, s.submitted_at FROM submissions s JOIN assignments a ON a.id = s.assignment_id
                  WHERE s.student_id = ?1 AND a.course_id = ?2 AND s.submitted_at IS NOT NULL AND s.mirror_of IS NULL
             ) WHERE at >= ?3 ORDER BY at DESC LIMIT 20",
        )
        .bind(&student)
        .bind(&course.id)
        .bind(&since)
        .fetch_all(&state.pool)
        .await?;
        out.push(summary);
    }
    let tracking_since: Option<String> = sqlx::query_scalar("SELECT MIN(viewed_at) FROM page_views").fetch_one(&state.pool).await?;
    Ok(json(CourseActivity { tracking_since, students: out }))
}
