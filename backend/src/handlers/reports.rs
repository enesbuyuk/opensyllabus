//! The instructor's reports: how every student in a course is doing, down to each lesson,
//! assignment and class.

use std::collections::{HashMap, HashSet};

use axum::{
    extract::{Path, State},
    http::{header, HeaderValue},
    response::{IntoResponse, Response},
};
use chrono::NaiveDate;
use serde::Serialize;
use utoipa::ToSchema;

use super::{attendance, json, progress};
use crate::{
    auth::{access, AdminUser},
    errors::{AppError, AppResult},
    models::{
        attendance::{AttendanceSession, AttendanceSummary},
        course::Course,
        user::UserSummary,
    },
    services::{progress::student_state, schedule},
    util::{fmt_ts, now},
    AppState,
};

#[derive(Serialize, ToSchema)]
pub struct StudentReport {
    pub student: UserSummary,
    pub is_active: bool,
    pub last_login_at: Option<String>,
    pub completion_percent: f64,
    pub lesson_percent: f64,
    pub lessons_completed: i64,
    pub lessons_total: i64,
    pub assignments_completed: i64,
    pub assignments_total: i64,
    pub assignments_awaiting_review: i64,
    /// Past due with nothing handed in.
    pub assignments_missing: i64,
    pub assignments_late: i64,
    pub average_grade_percent: Option<f64>,
    pub attendance: AttendanceSummary,
}

/// A lesson that counts toward progress.
#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct ReportLesson {
    pub id: String,
    pub week_number: i64,
    pub day_number: i64,
    pub title: String,
    /// Date of the lesson's class (YYYY-MM-DD), moves included; none without a start date or class day.
    #[sqlx(default)]
    pub date: Option<String>,
    #[sqlx(default)]
    pub starts_at: Option<String>,
    /// That class was called off.
    #[sqlx(default)]
    pub cancelled: bool,
}

/// An assignment that counts toward progress.
#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct ReportAssignment {
    pub id: String,
    pub title: String,
    pub week_number: Option<i64>,
    /// Publication date; else when it was published or created.
    pub given_at: String,
    pub due_at: Option<String>,
    pub max_grade: f64,
}

#[derive(Serialize, ToSchema)]
pub struct ReportCompletion {
    pub at: String,
    /// `student`, `instructor` or `attendance`.
    pub source: String,
}

/// Where one student stands on one assignment.
#[derive(Serialize, ToSchema)]
pub struct ReportWork {
    /// `not_started`, `draft`, `submitted`, `late`, `under_review`, `graded`, `revision_requested` or `missing`.
    pub state: String,
    pub is_late: bool,
    pub attempt: i64,
    pub submitted_at: Option<String>,
    pub score: Option<f64>,
    /// The score has been returned to the student.
    pub released: bool,
    /// Feedback already returned to the student, oldest first.
    pub feedback: Vec<String>,
}

#[derive(Serialize, ToSchema)]
pub struct StudentDetail {
    #[serde(flatten)]
    pub summary: StudentReport,
    /// Lesson id to completion.
    pub completed_lessons: HashMap<String, ReportCompletion>,
    /// Assignment id to the student's work; every listed assignment has an entry.
    pub work: HashMap<String, ReportWork>,
    /// Attendance session key to status; unmarked sessions are absent from the map.
    pub marks: HashMap<String, String>,
}

#[derive(Serialize, ToSchema)]
pub struct CourseReport {
    pub course_id: String,
    pub course_title: String,
    pub lessons: Vec<ReportLesson>,
    pub assignments: Vec<ReportAssignment>,
    /// Classes and events that have started or already have attendance.
    pub sessions: Vec<AttendanceSession>,
    pub students: Vec<StudentDetail>,
}

#[derive(sqlx::FromRow)]
struct WorkRow {
    id: String,
    assignment_id: String,
    student_id: String,
    status: String,
    is_late: bool,
    attempt: i64,
    submitted_at: Option<String>,
    score: Option<f64>,
    released_at: Option<String>,
}

async fn build(state: &AppState, course: &Course) -> AppResult<CourseReport> {
    let (data, rows) = progress::course_rows(state, &course.id).await?;
    let attendance = attendance::course_attendance(state, course).await?;
    let (today, ts) = (state.today(), now());
    let (lesson_ids, assignment_ids) = data.countable_ids(&today, &ts);

    let mut lessons: Vec<ReportLesson> = sqlx::query_as(
        "SELECT l.id, w.week_number, l.day_number, l.title FROM lessons l JOIN weeks w ON w.id = l.week_id
         WHERE w.course_id = ? ORDER BY w.week_number, l.day_number, l.position",
    )
    .bind(&course.id)
    .fetch_all(&state.pool)
    .await?;
    lessons.retain(|l| lesson_ids.contains(l.id.as_str()));
    let schedule = super::courses::load_schedule(state, &course.id).await?;
    let changes = schedule::overrides(&state.pool, &course.id).await?;
    let start = course.start_date.as_deref().and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok());
    let tz: chrono_tz::Tz = schedule.timezone.parse().unwrap_or(chrono_tz::UTC);
    for l in &mut lessons {
        if let Some(slot) = schedule.slots.iter().find(|s| s.day_number == l.day_number) {
            let class = schedule::class(start, l.week_number, slot, changes.get(&(l.week_number, l.day_number)), tz);
            l.date = class.date.map(|d| d.format("%Y-%m-%d").to_string());
            l.starts_at = class.starts.map(fmt_ts);
            l.cancelled = class.cancelled;
        }
    }
    let mut assignments: Vec<ReportAssignment> = sqlx::query_as(
        "SELECT a.id, a.title, w.week_number, a.due_at, a.max_grade,
                COALESCE(a.publish_at,
                  (SELECT MIN(g.created_at) FROM audit_logs g WHERE g.entity_id = a.id AND g.action = 'assignment.published'),
                  a.created_at) AS given_at
         FROM assignments a LEFT JOIN weeks w ON w.id = a.week_id
         WHERE a.course_id = ? ORDER BY w.week_number IS NULL, w.week_number, a.due_at, a.created_at",
    )
    .bind(&course.id)
    .fetch_all(&state.pool)
    .await?;
    assignments.retain(|a| assignment_ids.contains(a.id.as_str()));
    let sessions: Vec<AttendanceSession> =
        attendance.sessions.into_iter().filter(|s| s.marked > 0 || s.starts_at.as_deref().is_some_and(|t| t <= ts.as_str())).collect();

    let active: HashSet<String> = sqlx::query_scalar(
        "SELECT u.id FROM users u JOIN course_enrollments e ON e.user_id = u.id WHERE e.course_id = ? AND u.is_active = 1",
    )
    .bind(&course.id)
    .fetch_all(&state.pool)
    .await?
    .into_iter()
    .collect();
    let completed: Vec<(String, String, String, String)> = sqlx::query_as(
        "SELECT lp.user_id, lp.lesson_id, lp.completed_at, lp.source FROM lesson_progress lp
         JOIN lessons l ON l.id = lp.lesson_id JOIN weeks w ON w.id = l.week_id WHERE w.course_id = ?",
    )
    .bind(&course.id)
    .fetch_all(&state.pool)
    .await?;
    let submissions: Vec<WorkRow> = sqlx::query_as(
        "SELECT s.id, s.assignment_id, s.student_id, s.status, s.is_late, s.attempt, s.submitted_at, g.score, g.released_at
         FROM submissions s JOIN assignments a ON a.id = s.assignment_id LEFT JOIN grades g ON g.submission_id = s.id
         WHERE a.course_id = ?",
    )
    .bind(&course.id)
    .fetch_all(&state.pool)
    .await?;
    let feedback: Vec<(String, String)> = sqlx::query_as(
        "SELECT f.submission_id, f.body_md FROM feedback f JOIN submissions s ON s.id = f.submission_id
         JOIN assignments a ON a.id = s.assignment_id
         WHERE a.course_id = ? AND f.released_at IS NOT NULL ORDER BY f.created_at",
    )
    .bind(&course.id)
    .fetch_all(&state.pool)
    .await?;

    let students = rows
        .into_iter()
        .map(|r| {
            let id = r.student.id.clone();
            let work = assignments
                .iter()
                .map(|a| {
                    let found = submissions.iter().find(|s| s.assignment_id == a.id && s.student_id == id);
                    let handed_in = found.is_some_and(|s| !matches!(s.status.as_str(), "draft" | "not_started"));
                    let state = if !handed_in && a.due_at.as_deref().is_some_and(|d| d < ts.as_str()) {
                        "missing".to_string()
                    } else {
                        student_state(found.map(|s| s.status.as_str()), found.is_some_and(|s| s.is_late)).to_snake()
                    };
                    let work = ReportWork {
                        state,
                        is_late: found.is_some_and(|s| s.is_late),
                        attempt: found.map_or(0, |s| s.attempt),
                        submitted_at: found.and_then(|s| s.submitted_at.clone()),
                        score: found.and_then(|s| s.score),
                        released: found.is_some_and(|s| s.released_at.is_some()),
                        feedback: found
                            .map(|s| feedback.iter().filter(|(sid, _)| *sid == s.id).map(|(_, body)| body.clone()).collect())
                            .unwrap_or_default(),
                    };
                    (a.id.clone(), work)
                })
                .collect();
            let completed_lessons = completed
                .iter()
                .filter(|(user, lesson, ..)| *user == id && lesson_ids.contains(lesson.as_str()))
                .map(|(_, lesson, at, source)| (lesson.clone(), ReportCompletion { at: at.clone(), source: source.clone() }))
                .collect();
            let marks = attendance.records.iter().filter(|m| m.student_id == id).map(|m| (m.key.clone(), m.status.clone())).collect();
            let p = r.progress;
            let summary = StudentReport {
                is_active: active.contains(&id),
                attendance: AttendanceSummary::from_records(&id, attendance.records.iter()),
                last_login_at: r.last_login_at,
                completion_percent: p.completion_percent,
                lesson_percent: p.lesson_percent,
                lessons_completed: p.lessons_completed,
                lessons_total: p.lessons_total,
                assignments_completed: p.assignments_completed,
                assignments_total: p.assignments_total,
                assignments_awaiting_review: p.assignments_awaiting_review,
                assignments_missing: p.assignments_missing,
                assignments_late: p.assignments_late,
                average_grade_percent: p.average_grade_percent,
                student: r.student,
            };
            StudentDetail { summary, completed_lessons, work, marks }
        })
        .collect();
    Ok(CourseReport { course_id: course.id.clone(), course_title: course.title.clone(), lessons, assignments, sessions, students })
}

#[utoipa::path(get, path = "/api/v1/courses/{id}/report", tag = "progress", params(("id" = String, Path)), responses((status = 200, body = CourseReport)))]
pub async fn report(State(state): State<AppState>, admin: AdminUser, Path(id): Path<String>) -> AppResult<Response> {
    let course = access::course_for(&state.pool, &admin, &id).await?;
    Ok(json(build(&state, &course).await?))
}

#[utoipa::path(get, path = "/api/v1/courses/{id}/report.csv", tag = "progress", params(("id" = String, Path)), responses((status = 200, content_type = "text/csv")))]
pub async fn report_csv(State(state): State<AppState>, admin: AdminUser, Path(id): Path<String>) -> AppResult<Response> {
    let course = access::course_for(&state.pool, &admin, &id).await?;
    let data = build(&state, &course).await?;
    let header_row = [
        "Student",
        "Email",
        "Active",
        "Completion %",
        "Lessons done",
        "Lessons",
        "Assignments graded",
        "Assignments",
        "Awaiting review",
        "Missing",
        "Late",
        "Average grade %",
        "Attendance %",
        "Absent",
        "Late to class",
        "Excused",
        "Last sign-in",
    ];
    let line = |fields: &[String]| fields.iter().map(|v| progress::csv_field(v)).collect::<Vec<_>>().join(",") + "\r\n";
    let mut out = line(&header_row.map(String::from));
    let percent = |v: Option<f64>| v.map(|v| format!("{v:.1}")).unwrap_or_default();
    for s in data.students.into_iter().map(|d| d.summary) {
        out.push_str(&line(&[
            s.student.name,
            s.student.email,
            if s.is_active { "yes" } else { "no" }.into(),
            format!("{:.1}", s.completion_percent),
            s.lessons_completed.to_string(),
            s.lessons_total.to_string(),
            s.assignments_completed.to_string(),
            s.assignments_total.to_string(),
            s.assignments_awaiting_review.to_string(),
            s.assignments_missing.to_string(),
            s.assignments_late.to_string(),
            percent(s.average_grade_percent),
            percent(s.attendance.rate_percent),
            s.attendance.absent.to_string(),
            s.attendance.late.to_string(),
            s.attendance.excused.to_string(),
            s.last_login_at.unwrap_or_default(),
        ]));
    }
    let filename = format!("report-{}-{}.csv", course.slug, &now()[..10]);
    let mut res = out.into_response();
    res.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("text/csv; charset=utf-8"));
    res.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&format!("attachment; filename=\"{filename}\"")).map_err(|e| AppError::Internal(e.into()))?,
    );
    Ok(res)
}
