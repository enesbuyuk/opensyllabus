//! One-off changes to a single class: another date, time, place or link, or no class, for that week only.

use axum::{
    extract::{Path, State},
    response::Response,
    Extension,
};
use chrono::NaiveDate;

use super::{json, ApiJson};
use crate::{
    auth::{access, AdminUser},
    errors::{AppError, AppResult},
    middleware::ClientIp,
    models::{
        class::{ClassChange, ClassDetail, ClassValues},
        course::{Course, ScheduleSlot},
    },
    services::{audit, schedule},
    util::{is_http_url, now, Validator},
    AppState,
};

struct Target {
    course: Course,
    slot: ScheduleSlot,
    timezone: String,
    week: i64,
}

async fn target(state: &AppState, admin: &AdminUser, id: &str, week: i64, day: i64) -> AppResult<Target> {
    let course = access::course_for(&state.pool, admin, id).await?;
    let sched = super::courses::load_schedule(state, &course.id).await?;
    let slot = sched.slots.into_iter().find(|s| s.day_number == day).filter(|_| (1..=course.duration_weeks).contains(&week));
    let slot = slot.ok_or(AppError::NotFound("Class"))?;
    Ok(Target { course, slot, timezone: sched.timezone, week })
}

impl Target {
    fn start_date(&self) -> Option<NaiveDate> {
        self.course.start_date.as_deref().and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
    }

    fn scheduled_date(&self) -> Option<String> {
        self.start_date().map(|s| schedule::class_date(s, self.week, self.slot.weekday as u32).format("%Y-%m-%d").to_string())
    }

    async fn detail(&self, state: &AppState) -> AppResult<ClassDetail> {
        let changes = schedule::overrides(&state.pool, &self.course.id).await?;
        let change = changes.get(&(self.week, self.slot.day_number));
        let scheduled = ClassValues {
            date: self.scheduled_date(),
            start_time: self.slot.start_time.clone(),
            end_time: self.slot.end_time.clone(),
            location: self.slot.location.clone(),
            meeting_url: self.slot.meeting_url.clone(),
        };
        let times = change.and_then(|c| c.start_time.clone().map(|s| (s, c.end_time.clone())));
        let (start_time, end_time) = times.unwrap_or_else(|| (scheduled.start_time.clone(), scheduled.end_time.clone()));
        let current = ClassValues {
            date: change.and_then(|c| c.date.clone()).or_else(|| scheduled.date.clone()),
            start_time,
            end_time,
            location: change.and_then(|c| c.location.clone()).unwrap_or_else(|| scheduled.location.clone()),
            meeting_url: change.and_then(|c| c.meeting_url.clone()).or_else(|| scheduled.meeting_url.clone()),
        };
        Ok(ClassDetail {
            week_number: self.week,
            day_number: self.slot.day_number,
            timezone: self.timezone.clone(),
            scheduled,
            current,
            rescheduled: change.is_some_and(|c| !c.cancelled),
            cancelled: change.is_some_and(|c| c.cancelled),
            note: change.map(|c| c.note.clone()).unwrap_or_default(),
        })
    }

    /// Lesson meeting notes are filed under the class date, so they move with the class.
    async fn move_notes(&self, state: &AppState, from: Option<String>, to: Option<String>) -> AppResult<()> {
        if from == to {
            return Ok(());
        }
        sqlx::query(
            "UPDATE meeting_notes SET occurrence_date = ? WHERE occurrence_date = ? AND lesson_id IN
             (SELECT l.id FROM lessons l JOIN weeks w ON w.id = l.week_id WHERE w.course_id = ? AND w.week_number = ? AND l.day_number = ?)",
        )
        .bind(to.unwrap_or_default())
        .bind(from.unwrap_or_default())
        .bind(&self.course.id)
        .bind(self.week)
        .bind(self.slot.day_number)
        .execute(&state.pool)
        .await?;
        Ok(())
    }

    async fn remove(&self, state: &AppState) -> AppResult<()> {
        sqlx::query("DELETE FROM class_overrides WHERE course_id = ? AND week_number = ? AND day_number = ?")
            .bind(&self.course.id)
            .bind(self.week)
            .bind(self.slot.day_number)
            .execute(&state.pool)
            .await?;
        Ok(())
    }
}

#[utoipa::path(get, path = "/api/v1/courses/{id}/classes/{week}/{day}", tag = "courses",
    params(("id" = String, Path), ("week" = i64, Path), ("day" = i64, Path)), responses((status = 200, body = ClassDetail)))]
pub async fn get(State(state): State<AppState>, admin: AdminUser, Path((id, week, day)): Path<(String, i64, i64)>) -> AppResult<Response> {
    let t = target(&state, &admin, &id, week, day).await?;
    Ok(json(t.detail(&state).await?))
}

/// Sets this one class's date, time, place and link, or cancels it; the weekly schedule is left alone.
#[utoipa::path(put, path = "/api/v1/courses/{id}/classes/{week}/{day}", tag = "courses",
    params(("id" = String, Path), ("week" = i64, Path), ("day" = i64, Path)), request_body = ClassChange,
    responses((status = 200, body = ClassDetail)))]
pub async fn reschedule(
    State(state): State<AppState>,
    Extension(ip): Extension<ClientIp>,
    admin: AdminUser,
    Path((id, week, day)): Path<(String, i64, i64)>,
    ApiJson(req): ApiJson<ClassChange>,
) -> AppResult<Response> {
    let t = target(&state, &admin, &id, week, day).await?;
    let clean = |v: Option<String>| v.map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let date = clean(req.date);
    let end_time = clean(req.end_time);
    let meeting_url = clean(req.meeting_url);
    let location = req.location.trim().to_string();
    let note = req.note.trim().to_string();
    let start = schedule::parse_time(&req.start_time);
    let parsed_date = date.as_deref().map(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d"));
    let mut v = Validator::new();
    v.check(parsed_date.is_none_or(|d| d.is_ok()), "date", "Date must be YYYY-MM-DD")
        .check(start.is_some(), "start_time", "Start time must be HH:MM")
        .check(
            end_time.as_deref().is_none_or(|e| schedule::parse_time(e).is_some_and(|e| start.is_none_or(|s| e > s))),
            "end_time",
            "End time must be HH:MM and after the start",
        )
        .check(
            meeting_url.as_deref().is_none_or(|u| is_http_url(u) && u.starts_with("https://")),
            "meeting_url",
            "Class link must be an https link",
        )
        .len(&location, "location", 0, 200)
        .len(&note, "note", 0, 500);
    v.finish()?;

    // Only what differs from the weekly schedule is stored.
    let date = date.filter(|d| Some(d) != t.scheduled_date().as_ref());
    let retimed = req.start_time != t.slot.start_time || end_time != t.slot.end_time;
    let start_time = retimed.then(|| req.start_time.clone());
    let end_time = end_time.filter(|_| retimed);
    let location = Some(location).filter(|l| *l != t.slot.location);
    let meeting_url = meeting_url.filter(|u| Some(u) != t.slot.meeting_url.as_ref());
    let unchanged = date.is_none() && !retimed && location.is_none() && meeting_url.is_none() && note.is_empty() && !req.cancelled;

    let previous = t.detail(&state).await?;
    let cancelling = req.cancelled && !previous.cancelled;
    if cancelling {
        // Marks of a class that did not happen would keep counting toward attendance and completion.
        let marked: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM attendance WHERE course_id = ? AND week_number = ? AND day_number = ?")
            .bind(&t.course.id)
            .bind(week)
            .bind(day)
            .fetch_one(&state.pool)
            .await?;
        if marked > 0 {
            return Err(AppError::Conflict("Attendance is already taken for this class; clear it before cancelling".into()));
        }
    }
    let before = previous.current.date;
    if unchanged {
        t.remove(&state).await?;
    } else {
        sqlx::query(
            "INSERT INTO class_overrides (course_id, week_number, day_number, date, start_time, end_time, location, meeting_url, note, cancelled, updated_by, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(course_id, week_number, day_number) DO UPDATE SET date = excluded.date, start_time = excluded.start_time,
               end_time = excluded.end_time, location = excluded.location, meeting_url = excluded.meeting_url, note = excluded.note,
               cancelled = excluded.cancelled, updated_by = excluded.updated_by, updated_at = excluded.updated_at",
        )
        .bind(&t.course.id)
        .bind(week)
        .bind(day)
        .bind(&date)
        .bind(&start_time)
        .bind(&end_time)
        .bind(&location)
        .bind(&meeting_url)
        .bind(&note)
        .bind(req.cancelled)
        .bind(&admin.id)
        .bind(now())
        .execute(&state.pool)
        .await?;
    }
    let after = t.detail(&state).await?;
    t.move_notes(&state, before, after.current.date.clone()).await?;
    audit::log(
        &state.pool,
        Some(&admin.id),
        if cancelling { "course.class.cancel" } else { "course.class.reschedule" },
        "course",
        Some(&t.course.id),
        serde_json::json!({ "week": week, "day": day, "date": after.current.date, "start": after.current.start_time, "location": after.current.location }),
        ip.0.as_deref(),
    )
    .await;
    Ok(json(after))
}

/// Puts the class back on the weekly schedule.
#[utoipa::path(delete, path = "/api/v1/courses/{id}/classes/{week}/{day}", tag = "courses",
    params(("id" = String, Path), ("week" = i64, Path), ("day" = i64, Path)), responses((status = 200, body = ClassDetail)))]
pub async fn reset(
    State(state): State<AppState>,
    Extension(ip): Extension<ClientIp>,
    admin: AdminUser,
    Path((id, week, day)): Path<(String, i64, i64)>,
) -> AppResult<Response> {
    let t = target(&state, &admin, &id, week, day).await?;
    let before = t.detail(&state).await?.current.date;
    t.remove(&state).await?;
    let after = t.detail(&state).await?;
    t.move_notes(&state, before, after.current.date.clone()).await?;
    audit::log(
        &state.pool,
        Some(&admin.id),
        "course.class.reset",
        "course",
        Some(&t.course.id),
        serde_json::json!({ "week": week, "day": day }),
        ip.0.as_deref(),
    )
    .await;
    Ok(json(after))
}
