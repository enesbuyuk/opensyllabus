//! Meeting notes for calendar events and lessons. The instructor picks note takers per event or
//! lesson; they (and admins) write notes with files. Everyone who can see the event or lesson reads them.

use axum::{
    extract::{Multipart, Path, Query, State},
    response::Response,
    Extension,
};
use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde::Deserialize;
use utoipa::IntoParams;

use super::{calendar, courses::load_schedule, created, json, no_content, ApiJson};
use crate::{
    auth::{access, AdminUser, AuthUser},
    errors::{AppError, AppResult},
    middleware::ClientIp,
    models::{
        course::Course,
        curriculum::{Lesson, Week},
        meeting_notes::{EventNote, EventNoteInput, EventNotes, MeetingNotesSubject, NoteTakersInput},
        misc::CalendarEvent,
        submission::FileMeta,
        user::{User, UserSummary},
    },
    services::{audit, schedule, storage},
    util::{fmt_ts, new_id, now, parse_date, Validator},
    AppState,
};

const MAX_FILES: usize = 10;

/// What a note belongs to.
enum Subject {
    Event(Box<CalendarEvent>),
    Lesson(Box<LessonSubject>),
}

struct LessonSubject {
    lesson: Lesson,
    week: Week,
    course: Course,
    note_taker_ids: Vec<String>,
    /// Class date and times from the schedule, when known.
    date: Option<String>,
    starts_at: Option<String>,
    ends_at: Option<String>,
    location: String,
    timezone: String,
}

impl Subject {
    fn kind(&self) -> &'static str {
        match self {
            Subject::Event(_) => "event",
            Subject::Lesson(_) => "lesson",
        }
    }
    fn id(&self) -> &str {
        match self {
            Subject::Event(e) => &e.id,
            Subject::Lesson(l) => &l.lesson.id,
        }
    }
    fn title(&self) -> String {
        match self {
            Subject::Event(e) => e.title.clone(),
            Subject::Lesson(l) => format!("W{} · {}", l.week.week_number, l.lesson.title),
        }
    }
    fn course(&self) -> (&str, &str) {
        match self {
            Subject::Event(e) => (&e.course_id, &e.course_title),
            Subject::Lesson(l) => (&l.course.id, &l.course.title),
        }
    }
    fn note_taker_ids(&self) -> &[String] {
        match self {
            Subject::Event(e) => &e.note_taker_ids,
            Subject::Lesson(l) => &l.note_taker_ids,
        }
    }
    /// Column of `meeting_notes` that points at this subject.
    fn column(&self) -> &'static str {
        match self {
            Subject::Event(_) => "event_id",
            Subject::Lesson(_) => "lesson_id",
        }
    }
    fn can_write(&self, user: &User) -> bool {
        user.is_admin() || self.note_taker_ids().contains(&user.id)
    }
    /// Meeting dates a note can be for, newest first.
    fn occurrences(&self) -> Vec<String> {
        match self {
            Subject::Event(e) => event_occurrences(e),
            Subject::Lesson(l) => vec![l.date.clone().unwrap_or_default()],
        }
    }
}

/// Event occurrence dates up to two weeks ahead, newest first (at most 200).
fn event_occurrences(e: &CalendarEvent) -> Vec<String> {
    let to = fmt_ts(Utc::now() + Duration::days(15));
    let tz: chrono_tz::Tz = e.timezone.parse().unwrap_or(chrono_tz::UTC);
    let mut dates: Vec<String> = calendar::event_entries(e, &e.starts_at, &to)
        .into_iter()
        .filter_map(|entry| match entry.series {
            Some(s) => Some(s.occurrence_date),
            None => DateTime::parse_from_rfc3339(&entry.starts_at).ok().map(|t| t.with_timezone(&tz).format("%Y-%m-%d").to_string()),
        })
        .collect();
    dates.dedup();
    dates.reverse();
    dates.truncate(200);
    dates
}

/// Loads an event whose course the user may see.
async fn visible_event(state: &AppState, user: &User, id: &str) -> AppResult<Subject> {
    let e = calendar::load(state, id).await?;
    access::course_for(&state.pool, user, &e.course_id).await.map_err(|_| AppError::NotFound("Event"))?;
    Ok(Subject::Event(Box::new(e)))
}

/// Loads a lesson the user may open, with its class date from the schedule.
async fn visible_lesson(state: &AppState, user: &User, id: &str) -> AppResult<Subject> {
    let (lesson, week, course) = access::lesson_for(&state.pool, user, id, &state.today()).await?;
    let note_taker_ids = sqlx::query_scalar(
        "SELECT t.user_id FROM lesson_note_takers t JOIN users u ON u.id = t.user_id WHERE t.lesson_id = ? ORDER BY u.name COLLATE NOCASE",
    )
    .bind(&lesson.id)
    .fetch_all(&state.pool)
    .await?;
    let sched = load_schedule(state, &course.id).await?;
    let slot = sched.slots.iter().find(|s| s.day_number == lesson.day_number);
    let start = course.start_date.as_deref().and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok());
    let date = match (start, slot) {
        (Some(s), Some(slot)) => Some(schedule::class_date(s, week.week_number, slot.weekday as u32)),
        _ => None,
    };
    let tz: chrono_tz::Tz = sched.timezone.parse().unwrap_or(chrono_tz::UTC);
    let times = match (date, slot.and_then(|s| schedule::parse_time(&s.start_time))) {
        (Some(d), Some(t)) => {
            Some(schedule::class_times(d, t, slot.and_then(|s| s.end_time.as_deref()).and_then(schedule::parse_time), tz))
        }
        _ => None,
    };
    Ok(Subject::Lesson(Box::new(LessonSubject {
        location: slot.map(|s| s.location.clone()).unwrap_or_default(),
        timezone: sched.timezone.clone(),
        date: date.map(|d| d.format("%Y-%m-%d").to_string()),
        starts_at: times.map(|(s, _)| fmt_ts(s)),
        ends_at: times.and_then(|(_, e)| e.map(fmt_ts)),
        lesson,
        week,
        course,
        note_taker_ids,
    })))
}

async fn summary(state: &AppState, user: &User, s: &Subject) -> AppResult<MeetingNotesSubject> {
    let takers_sql = match s {
        Subject::Event(_) => "SELECT u.id, u.name, u.email FROM event_note_takers t JOIN users u ON u.id = t.user_id WHERE t.event_id = ?",
        Subject::Lesson(_) => {
            "SELECT u.id, u.name, u.email FROM lesson_note_takers t JOIN users u ON u.id = t.user_id WHERE t.lesson_id = ?"
        }
    };
    let note_takers: Vec<UserSummary> =
        sqlx::query_as(&format!("{takers_sql} ORDER BY u.name COLLATE NOCASE")).bind(s.id()).fetch_all(&state.pool).await?;
    let (note_count, last_note_at): (i64, Option<String>) =
        sqlx::query_as(&format!("SELECT COUNT(*), MAX(updated_at) FROM meeting_notes WHERE {} = ?", s.column()))
            .bind(s.id())
            .fetch_one(&state.pool)
            .await?;
    let (course_id, course_title) = s.course();
    let mut out = MeetingNotesSubject {
        subject: s.kind().into(),
        id: s.id().into(),
        title: s.title(),
        kind: "lesson".into(),
        course_id: course_id.into(),
        course_title: course_title.into(),
        week_number: None,
        starts_at: None,
        ends_at: None,
        location: String::new(),
        timezone: String::new(),
        recurrence: None,
        note_takers,
        can_write: s.can_write(user),
        note_count,
        last_note_at,
    };
    match s {
        Subject::Event(e) => {
            out.kind = e.kind.clone();
            out.starts_at = Some(e.starts_at.clone());
            out.ends_at = e.ends_at.clone();
            out.location = e.location.clone();
            out.timezone = e.timezone.clone();
            out.recurrence = e.recurrence.clone();
        }
        Subject::Lesson(l) => {
            out.week_number = Some(l.week.week_number);
            out.starts_at = l.starts_at.clone();
            out.ends_at = l.ends_at.clone();
            out.location = l.location.clone();
            out.timezone = l.timezone.clone();
        }
    }
    Ok(out)
}

#[derive(sqlx::FromRow)]
struct NoteRow {
    id: String,
    event_id: Option<String>,
    lesson_id: Option<String>,
    occurrence_date: String,
    title: String,
    body: String,
    author_id: Option<String>,
    author_name: Option<String>,
    created_at: String,
    updated_at: String,
}

const NOTE_SELECT: &str = "SELECT n.id, n.event_id, n.lesson_id, n.occurrence_date, n.title, n.body, n.author_id, u.name AS author_name,
    n.created_at, n.updated_at FROM meeting_notes n LEFT JOIN users u ON u.id = n.author_id";

async fn to_note(state: &AppState, user: &User, s: &Subject, r: NoteRow) -> AppResult<EventNote> {
    let files: Vec<FileMeta> = sqlx::query_as(
        "SELECT f.id, f.original_name, f.content_type, f.size_bytes, f.created_at FROM meeting_note_files nf JOIN files f ON f.id = nf.file_id
         WHERE nf.note_id = ? ORDER BY nf.position",
    )
    .bind(&r.id)
    .fetch_all(&state.pool)
    .await?;
    let can_edit = user.is_admin() || (r.author_id.as_deref() == Some(user.id.as_str()) && s.can_write(user));
    Ok(EventNote {
        id: r.id,
        event_id: r.event_id,
        lesson_id: r.lesson_id,
        occurrence_date: r.occurrence_date,
        title: r.title,
        body: r.body,
        author_id: r.author_id,
        author_name: r.author_name,
        files,
        created_at: r.created_at,
        updated_at: r.updated_at,
        can_edit,
    })
}

async fn load_note(state: &AppState, user: &User, id: &str) -> AppResult<(Subject, EventNote)> {
    let r: NoteRow = sqlx::query_as(&format!("{NOTE_SELECT} WHERE n.id = ?"))
        .bind(id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or(AppError::NotFound("Note"))?;
    let s = match (&r.event_id, &r.lesson_id) {
        (Some(e), _) => visible_event(state, user, e).await,
        (None, Some(l)) => visible_lesson(state, user, l).await,
        _ => Err(AppError::NotFound("Note")),
    }
    .map_err(|_| AppError::NotFound("Note"))?;
    let note = to_note(state, user, &s, r).await?;
    Ok((s, note))
}

async fn notes_of(state: &AppState, user: &User, s: Subject) -> AppResult<Response> {
    let rows: Vec<NoteRow> =
        sqlx::query_as(&format!("{NOTE_SELECT} WHERE n.{} = ? ORDER BY n.occurrence_date DESC, n.created_at", s.column()))
            .bind(s.id())
            .fetch_all(&state.pool)
            .await?;
    let mut notes = Vec::with_capacity(rows.len());
    for r in rows {
        notes.push(to_note(state, user, &s, r).await?);
    }
    Ok(json(EventNotes { subject: summary(state, user, &s).await?, occurrences: s.occurrences(), notes }))
}

#[derive(Deserialize, IntoParams)]
pub struct MeetingNotesQuery {
    pub course_id: Option<String>,
}

/// Events and lessons that have note takers or notes, in the courses the user can see.
#[utoipa::path(get, path = "/api/v1/meeting-notes", tag = "meeting-notes", params(MeetingNotesQuery), responses((status = 200, body = [MeetingNotesSubject])))]
pub async fn list(State(state): State<AppState>, user: AuthUser, Query(q): Query<MeetingNotesQuery>) -> AppResult<Response> {
    let mut out = Vec::new();
    for cid in access::visible_course_ids(&state.pool, &user).await? {
        if q.course_id.as_deref().is_some_and(|c| !c.is_empty() && c != cid) {
            continue;
        }
        let events: Vec<String> = sqlx::query_scalar(
            "SELECT e.id FROM calendar_events e WHERE e.course_id = ? AND (EXISTS (SELECT 1 FROM event_note_takers t WHERE t.event_id = e.id)
               OR EXISTS (SELECT 1 FROM meeting_notes n WHERE n.event_id = e.id))",
        )
        .bind(&cid)
        .fetch_all(&state.pool)
        .await?;
        let lessons: Vec<String> = sqlx::query_scalar(
            "SELECT l.id FROM lessons l JOIN weeks w ON w.id = l.week_id WHERE w.course_id = ?
               AND (EXISTS (SELECT 1 FROM lesson_note_takers t WHERE t.lesson_id = l.id) OR EXISTS (SELECT 1 FROM meeting_notes n WHERE n.lesson_id = l.id))
             ORDER BY w.week_number, l.day_number, l.position",
        )
        .bind(&cid)
        .fetch_all(&state.pool)
        .await?;
        for id in events {
            let s = visible_event(&state, &user, &id).await?;
            out.push(summary(&state, &user, &s).await?);
        }
        for id in lessons {
            // Skips lessons the user cannot open yet (unpublished, or their week is not open).
            if let Ok(s) = visible_lesson(&state, &user, &id).await {
                out.push(summary(&state, &user, &s).await?);
            }
        }
    }
    // Most recently active first, then by title.
    out.sort_by(|a, b| b.last_note_at.cmp(&a.last_note_at).then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase())));
    Ok(json(out))
}

#[utoipa::path(get, path = "/api/v1/calendar/events/{id}/notes", tag = "meeting-notes", params(("id" = String, Path)), responses((status = 200, body = EventNotes)))]
pub async fn event_notes(State(state): State<AppState>, user: AuthUser, Path(id): Path<String>) -> AppResult<Response> {
    let s = visible_event(&state, &user, &id).await?;
    notes_of(&state, &user, s).await
}

#[utoipa::path(get, path = "/api/v1/lessons/{id}/notes", tag = "meeting-notes", params(("id" = String, Path)), responses((status = 200, body = EventNotes)))]
pub async fn lesson_notes(State(state): State<AppState>, user: AuthUser, Path(id): Path<String>) -> AppResult<Response> {
    let s = visible_lesson(&state, &user, &id).await?;
    notes_of(&state, &user, s).await
}

/// Replaces a lesson's note takers.
#[utoipa::path(put, path = "/api/v1/lessons/{id}/note-takers", tag = "meeting-notes", params(("id" = String, Path)), request_body = NoteTakersInput, responses((status = 200, body = [UserSummary])))]
pub async fn set_lesson_note_takers(
    State(state): State<AppState>,
    Extension(ip): Extension<ClientIp>,
    admin: AdminUser,
    Path(id): Path<String>,
    ApiJson(req): ApiJson<NoteTakersInput>,
) -> AppResult<Response> {
    let (lesson, _, course) = access::lesson_for(&state.pool, &admin, &id, &state.today()).await?;
    let mut ids = req.user_ids;
    ids.sort();
    ids.dedup();
    for uid in &ids {
        let ok: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM users u WHERE u.id = ?1 AND u.is_active = 1
               AND (u.role = 'admin' OR EXISTS (SELECT 1 FROM course_enrollments e WHERE e.user_id = ?1 AND e.course_id = ?2))",
        )
        .bind(uid)
        .bind(&course.id)
        .fetch_one(&state.pool)
        .await?;
        if ok == 0 {
            return Err(AppError::field("user_ids", "Note takers must be enrolled in the course"));
        }
    }
    let mut tx = state.pool.begin().await?;
    sqlx::query("DELETE FROM lesson_note_takers WHERE lesson_id = ?").bind(&lesson.id).execute(&mut *tx).await?;
    for uid in &ids {
        sqlx::query("INSERT INTO lesson_note_takers (lesson_id, user_id) VALUES (?, ?)")
            .bind(&lesson.id)
            .bind(uid)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    audit::log(
        &state.pool,
        Some(&admin.id),
        "lesson.note_takers",
        "lesson",
        Some(&lesson.id),
        serde_json::json!({ "lesson": lesson.title, "course": course.title, "note_takers": ids.len() }),
        ip.0.as_deref(),
    )
    .await;
    let takers: Vec<UserSummary> = sqlx::query_as(
        "SELECT u.id, u.name, u.email FROM lesson_note_takers t JOIN users u ON u.id = t.user_id WHERE t.lesson_id = ? ORDER BY u.name COLLATE NOCASE",
    )
    .bind(&lesson.id)
    .fetch_all(&state.pool)
    .await?;
    Ok(json(takers))
}

fn check_text(title: &str, body: &str) -> AppResult<()> {
    Validator::new()
        .len(title, "title", 0, 200)
        .len(body, "body", 0, 50_000)
        .check(!title.trim().is_empty() || !body.trim().is_empty(), "body", "Write something or add a title")
        .finish()
}

/// Checks attachments: at most `MAX_FILES`, each uploaded by the user (or any file for admins).
async fn check_files(state: &AppState, user: &User, ids: &[String], current: &[String]) -> AppResult<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for id in ids {
        if !out.contains(id) {
            out.push(id.clone());
        }
    }
    if out.len() > MAX_FILES {
        return Err(AppError::field("file_ids", &format!("A note can have at most {MAX_FILES} files")));
    }
    for id in &out {
        if current.contains(id) {
            continue;
        }
        let uploader: Option<String> =
            sqlx::query_scalar("SELECT uploaded_by FROM files WHERE id = ?").bind(id).fetch_optional(&state.pool).await?;
        if !uploader.is_some_and(|u| user.is_admin() || u == user.id) {
            return Err(AppError::field("file_ids", "Unknown file"));
        }
    }
    Ok(out)
}

async fn write_files(state: &AppState, note_id: &str, ids: &[String]) -> AppResult<()> {
    let mut tx = state.pool.begin().await?;
    sqlx::query("DELETE FROM meeting_note_files WHERE note_id = ?").bind(note_id).execute(&mut *tx).await?;
    for (i, fid) in ids.iter().enumerate() {
        sqlx::query("INSERT INTO meeting_note_files (note_id, file_id, position) VALUES (?, ?, ?)")
            .bind(note_id)
            .bind(fid)
            .bind(i as i64)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}

async fn log_note(state: &AppState, user: &User, action: &str, s: &Subject, n: &EventNote, ip: &ClientIp) {
    audit::log(
        &state.pool,
        Some(&user.id),
        action,
        "meeting_note",
        Some(&n.id),
        serde_json::json!({
            "for": s.kind(), "name": s.title(), "course": s.course().1, "date": n.occurrence_date, "title": n.title, "files": n.files.len(),
        }),
        ip.0.as_deref(),
    )
    .await;
}

async fn create_note(state: &AppState, ip: &ClientIp, user: &User, s: Subject, req: EventNoteInput) -> AppResult<Response> {
    if !s.can_write(user) {
        return Err(AppError::forbidden());
    }
    let date = match &s {
        Subject::Event(_) => {
            let d = req.occurrence_date.as_deref().map(str::trim).unwrap_or_default();
            let d = parse_date("occurrence_date", d)?.format("%Y-%m-%d").to_string();
            if !s.occurrences().contains(&d) {
                return Err(AppError::field("occurrence_date", "The event does not take place on this date"));
            }
            d
        }
        Subject::Lesson(l) => l.date.clone().unwrap_or_default(),
    };
    let title = req.title.unwrap_or_default().trim().to_string();
    let body = req.body.unwrap_or_default();
    check_text(&title, &body)?;
    let files = check_files(state, user, &req.file_ids.unwrap_or_default(), &[]).await?;
    let note_id = new_id();
    let ts = now();
    sqlx::query(&format!(
        "INSERT INTO meeting_notes (id, {}, occurrence_date, author_id, title, body, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        s.column()
    ))
    .bind(&note_id)
    .bind(s.id())
    .bind(&date)
    .bind(&user.id)
    .bind(&title)
    .bind(body.trim_end())
    .bind(&ts)
    .bind(&ts)
    .execute(&state.pool)
    .await?;
    write_files(state, &note_id, &files).await?;
    let (s, note) = load_note(state, user, &note_id).await?;
    log_note(state, user, "meeting_note.create", &s, &note, ip).await;
    Ok(created(note))
}

#[utoipa::path(post, path = "/api/v1/calendar/events/{id}/notes", tag = "meeting-notes", params(("id" = String, Path)), request_body = EventNoteInput, responses((status = 201, body = EventNote)))]
pub async fn create(
    State(state): State<AppState>,
    Extension(ip): Extension<ClientIp>,
    user: AuthUser,
    Path(id): Path<String>,
    ApiJson(req): ApiJson<EventNoteInput>,
) -> AppResult<Response> {
    let s = visible_event(&state, &user, &id).await?;
    create_note(&state, &ip, &user, s, req).await
}

#[utoipa::path(post, path = "/api/v1/lessons/{id}/notes", tag = "meeting-notes", params(("id" = String, Path)), request_body = EventNoteInput, responses((status = 201, body = EventNote)))]
pub async fn create_lesson_note(
    State(state): State<AppState>,
    Extension(ip): Extension<ClientIp>,
    user: AuthUser,
    Path(id): Path<String>,
    ApiJson(req): ApiJson<EventNoteInput>,
) -> AppResult<Response> {
    let s = visible_lesson(&state, &user, &id).await?;
    create_note(&state, &ip, &user, s, req).await
}

#[utoipa::path(patch, path = "/api/v1/event-notes/{id}", tag = "meeting-notes", params(("id" = String, Path)), request_body = EventNoteInput, responses((status = 200, body = EventNote)))]
pub async fn update(
    State(state): State<AppState>,
    Extension(ip): Extension<ClientIp>,
    user: AuthUser,
    Path(id): Path<String>,
    ApiJson(req): ApiJson<EventNoteInput>,
) -> AppResult<Response> {
    let (s, note) = load_note(&state, &user, &id).await?;
    if !note.can_edit {
        return Err(AppError::forbidden());
    }
    let date = match (&s, req.occurrence_date.as_deref().map(str::trim).filter(|d| !d.is_empty())) {
        (Subject::Event(_), Some(d)) => {
            let d = parse_date("occurrence_date", d)?.format("%Y-%m-%d").to_string();
            if d != note.occurrence_date && !s.occurrences().contains(&d) {
                return Err(AppError::field("occurrence_date", "The event does not take place on this date"));
            }
            d
        }
        _ => note.occurrence_date.clone(),
    };
    let title = req.title.map(|t| t.trim().to_string()).unwrap_or_else(|| note.title.clone());
    let body = req.body.unwrap_or_else(|| note.body.clone());
    check_text(&title, &body)?;
    let current: Vec<String> = note.files.iter().map(|f| f.id.clone()).collect();
    let files = match req.file_ids {
        Some(ids) => Some(check_files(&state, &user, &ids, &current).await?),
        None => None,
    };
    sqlx::query("UPDATE meeting_notes SET occurrence_date = ?, title = ?, body = ?, updated_at = ? WHERE id = ?")
        .bind(&date)
        .bind(&title)
        .bind(body.trim_end())
        .bind(now())
        .bind(&id)
        .execute(&state.pool)
        .await?;
    if let Some(files) = &files {
        write_files(&state, &id, files).await?;
        for old in current.iter().filter(|f| !files.contains(f)) {
            storage::delete_if_orphaned(&state, old).await?;
        }
    }
    let (s, note) = load_note(&state, &user, &id).await?;
    log_note(&state, &user, "meeting_note.update", &s, &note, &ip).await;
    Ok(json(note))
}

#[utoipa::path(delete, path = "/api/v1/event-notes/{id}", tag = "meeting-notes", params(("id" = String, Path)), responses((status = 204)))]
pub async fn delete(
    State(state): State<AppState>,
    Extension(ip): Extension<ClientIp>,
    user: AuthUser,
    Path(id): Path<String>,
) -> AppResult<Response> {
    let (s, note) = load_note(&state, &user, &id).await?;
    if !note.can_edit {
        return Err(AppError::forbidden());
    }
    sqlx::query("DELETE FROM meeting_notes WHERE id = ?").bind(&id).execute(&state.pool).await?;
    for f in &note.files {
        storage::delete_if_orphaned(&state, &f.id).await?;
    }
    log_note(&state, &user, "meeting_note.delete", &s, &note, &ip).await;
    Ok(no_content())
}

async fn upload_for(state: &AppState, user: &User, s: Subject, mut mp: Multipart) -> AppResult<Response> {
    if !s.can_write(user) {
        return Err(AppError::forbidden());
    }
    let field = mp
        .next_field()
        .await
        .map_err(|e| AppError::bad_request(format!("Invalid upload: {e}")))?
        .ok_or_else(|| AppError::bad_request("No file was uploaded"))?;
    let policy = storage::UploadPolicy { allowed_exts: vec![], max_bytes: state.config.max_upload_mb * 1024 * 1024 };
    let meta = storage::store_field(state, field, &user.id, &policy).await?;
    Ok(created(meta))
}

/// Uploads a file for a note on this event; attach it by sending its id in `file_ids`.
#[utoipa::path(post, path = "/api/v1/calendar/events/{id}/notes/files", tag = "meeting-notes", params(("id" = String, Path)),
    request_body(content_type = "multipart/form-data", description = "Field `file`"), responses((status = 201, body = FileMeta)))]
pub async fn upload(State(state): State<AppState>, user: AuthUser, Path(id): Path<String>, mp: Multipart) -> AppResult<Response> {
    let s = visible_event(&state, &user, &id).await?;
    upload_for(&state, &user, s, mp).await
}

/// Uploads a file for a note on this lesson; attach it by sending its id in `file_ids`.
#[utoipa::path(post, path = "/api/v1/lessons/{id}/notes/files", tag = "meeting-notes", params(("id" = String, Path)),
    request_body(content_type = "multipart/form-data", description = "Field `file`"), responses((status = 201, body = FileMeta)))]
pub async fn upload_lesson_file(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
    mp: Multipart,
) -> AppResult<Response> {
    let s = visible_lesson(&state, &user, &id).await?;
    upload_for(&state, &user, s, mp).await
}
