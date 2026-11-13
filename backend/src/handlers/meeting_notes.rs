//! Meeting notes on calendar events: note takers chosen per event write notes per occurrence.

use axum::{
    extract::{Multipart, Path, Query, State},
    response::Response,
    Extension,
};
use chrono::{DateTime, Duration, Utc};
use serde::Deserialize;
use utoipa::IntoParams;

use super::{calendar, created, json, no_content, ApiJson};
use crate::{
    auth::{access, AuthUser},
    errors::{AppError, AppResult},
    middleware::ClientIp,
    models::{
        meeting_notes::{EventNote, EventNoteInput, EventNotes, MeetingNotesEvent},
        misc::CalendarEvent,
        submission::FileMeta,
        user::{User, UserSummary},
    },
    services::{audit, storage},
    util::{fmt_ts, new_id, now, parse_date, Validator},
    AppState,
};

const MAX_FILES: usize = 10;

/// Loads an event whose course the user may see.
async fn visible_event(state: &AppState, user: &User, id: &str) -> AppResult<CalendarEvent> {
    let e = calendar::load(state, id).await?;
    access::course_for(&state.pool, user, &e.course_id).await.map_err(|_| AppError::NotFound("Event"))?;
    Ok(e)
}

fn can_write(user: &User, e: &CalendarEvent) -> bool {
    user.is_admin() || e.note_taker_ids.contains(&user.id)
}

/// Occurrence dates up to two weeks ahead, newest first (at most 200).
fn occurrence_dates(e: &CalendarEvent) -> Vec<String> {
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

async fn summary(state: &AppState, user: &User, e: &CalendarEvent) -> AppResult<MeetingNotesEvent> {
    let note_takers: Vec<UserSummary> = sqlx::query_as(
        "SELECT u.id, u.name, u.email FROM event_note_takers t JOIN users u ON u.id = t.user_id WHERE t.event_id = ? ORDER BY u.name COLLATE NOCASE",
    )
    .bind(&e.id)
    .fetch_all(&state.pool)
    .await?;
    let (note_count, last_note_at): (i64, Option<String>) =
        sqlx::query_as("SELECT COUNT(*), MAX(updated_at) FROM event_notes WHERE event_id = ?").bind(&e.id).fetch_one(&state.pool).await?;
    Ok(MeetingNotesEvent {
        event_id: e.id.clone(),
        title: e.title.clone(),
        kind: e.kind.clone(),
        course_id: e.course_id.clone(),
        course_title: e.course_title.clone(),
        starts_at: e.starts_at.clone(),
        ends_at: e.ends_at.clone(),
        location: e.location.clone(),
        timezone: e.timezone.clone(),
        recurrence: e.recurrence.clone(),
        note_takers,
        can_write: can_write(user, e),
        note_count,
        last_note_at,
    })
}

#[derive(sqlx::FromRow)]
struct NoteRow {
    id: String,
    event_id: String,
    occurrence_date: String,
    title: String,
    body: String,
    author_id: Option<String>,
    author_name: Option<String>,
    created_at: String,
    updated_at: String,
}

const NOTE_SELECT: &str =
    "SELECT n.id, n.event_id, n.occurrence_date, n.title, n.body, n.author_id, u.name AS author_name, n.created_at, n.updated_at
    FROM event_notes n LEFT JOIN users u ON u.id = n.author_id";

async fn to_note(state: &AppState, user: &User, e: &CalendarEvent, r: NoteRow) -> AppResult<EventNote> {
    let files: Vec<FileMeta> = sqlx::query_as(
        "SELECT f.id, f.original_name, f.content_type, f.size_bytes, f.created_at FROM event_note_files nf JOIN files f ON f.id = nf.file_id
         WHERE nf.note_id = ? ORDER BY nf.position",
    )
    .bind(&r.id)
    .fetch_all(&state.pool)
    .await?;
    let can_edit = user.is_admin() || (r.author_id.as_deref() == Some(user.id.as_str()) && can_write(user, e));
    Ok(EventNote {
        id: r.id,
        event_id: r.event_id,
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

async fn load_note(state: &AppState, user: &User, id: &str) -> AppResult<(CalendarEvent, EventNote)> {
    let r: NoteRow = sqlx::query_as(&format!("{NOTE_SELECT} WHERE n.id = ?"))
        .bind(id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or(AppError::NotFound("Note"))?;
    let e = visible_event(state, user, &r.event_id).await.map_err(|_| AppError::NotFound("Note"))?;
    let note = to_note(state, user, &e, r).await?;
    Ok((e, note))
}

#[derive(Deserialize, IntoParams)]
pub struct MeetingNotesQuery {
    pub course_id: Option<String>,
}

/// Events that have note takers or notes, in the courses the user can see.
#[utoipa::path(get, path = "/api/v1/meeting-notes", tag = "meeting-notes", params(MeetingNotesQuery), responses((status = 200, body = [MeetingNotesEvent])))]
pub async fn list(State(state): State<AppState>, user: AuthUser, Query(q): Query<MeetingNotesQuery>) -> AppResult<Response> {
    let mut out = Vec::new();
    for cid in access::visible_course_ids(&state.pool, &user).await? {
        if q.course_id.as_deref().is_some_and(|c| !c.is_empty() && c != cid) {
            continue;
        }
        let events: Vec<CalendarEvent> = sqlx::query_as(&format!(
            "{} WHERE e.course_id = ? AND (EXISTS (SELECT 1 FROM event_note_takers t WHERE t.event_id = e.id)
               OR EXISTS (SELECT 1 FROM event_notes n WHERE n.event_id = e.id))",
            calendar::EVENT_SELECT
        ))
        .bind(&cid)
        .fetch_all(&state.pool)
        .await?;
        for e in events {
            let e = calendar::load(&state, &e.id).await?;
            out.push(summary(&state, &user, &e).await?);
        }
    }
    // Most recently active first, then by title.
    out.sort_by(|a, b| b.last_note_at.cmp(&a.last_note_at).then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase())));
    Ok(json(out))
}

#[utoipa::path(get, path = "/api/v1/calendar/events/{id}/notes", tag = "meeting-notes", params(("id" = String, Path)), responses((status = 200, body = EventNotes)))]
pub async fn event_notes(State(state): State<AppState>, user: AuthUser, Path(id): Path<String>) -> AppResult<Response> {
    let e = visible_event(&state, &user, &id).await?;
    let rows: Vec<NoteRow> = sqlx::query_as(&format!("{NOTE_SELECT} WHERE n.event_id = ? ORDER BY n.occurrence_date DESC, n.created_at"))
        .bind(&e.id)
        .fetch_all(&state.pool)
        .await?;
    let mut notes = Vec::with_capacity(rows.len());
    for r in rows {
        notes.push(to_note(&state, &user, &e, r).await?);
    }
    Ok(json(EventNotes { event: summary(&state, &user, &e).await?, occurrences: occurrence_dates(&e), notes }))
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
    sqlx::query("DELETE FROM event_note_files WHERE note_id = ?").bind(note_id).execute(&mut *tx).await?;
    for (i, fid) in ids.iter().enumerate() {
        sqlx::query("INSERT INTO event_note_files (note_id, file_id, position) VALUES (?, ?, ?)")
            .bind(note_id)
            .bind(fid)
            .bind(i as i64)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}

async fn log_note(state: &AppState, user: &User, action: &str, e: &CalendarEvent, n: &EventNote, ip: &ClientIp) {
    audit::log(
        &state.pool,
        Some(&user.id),
        action,
        "event_note",
        Some(&n.id),
        serde_json::json!({ "event": e.title, "course": e.course_title, "date": n.occurrence_date, "title": n.title, "files": n.files.len() }),
        ip.0.as_deref(),
    )
    .await;
}

#[utoipa::path(post, path = "/api/v1/calendar/events/{id}/notes", tag = "meeting-notes", params(("id" = String, Path)), request_body = EventNoteInput, responses((status = 201, body = EventNote)))]
pub async fn create(
    State(state): State<AppState>,
    Extension(ip): Extension<ClientIp>,
    user: AuthUser,
    Path(id): Path<String>,
    ApiJson(req): ApiJson<EventNoteInput>,
) -> AppResult<Response> {
    let e = visible_event(&state, &user, &id).await?;
    if !can_write(&user, &e) {
        return Err(AppError::forbidden());
    }
    let date = req.occurrence_date.as_deref().map(str::trim).unwrap_or_default();
    let date = parse_date("occurrence_date", date)?.format("%Y-%m-%d").to_string();
    if !occurrence_dates(&e).contains(&date) {
        return Err(AppError::field("occurrence_date", "The event does not take place on this date"));
    }
    let title = req.title.unwrap_or_default().trim().to_string();
    let body = req.body.unwrap_or_default();
    check_text(&title, &body)?;
    let files = check_files(&state, &user, &req.file_ids.unwrap_or_default(), &[]).await?;
    let note_id = new_id();
    let ts = now();
    sqlx::query(
        "INSERT INTO event_notes (id, event_id, occurrence_date, author_id, title, body, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&note_id)
    .bind(&e.id)
    .bind(&date)
    .bind(&user.id)
    .bind(&title)
    .bind(body.trim_end())
    .bind(&ts)
    .bind(&ts)
    .execute(&state.pool)
    .await?;
    write_files(&state, &note_id, &files).await?;
    let (e, note) = load_note(&state, &user, &note_id).await?;
    log_note(&state, &user, "meeting_note.create", &e, &note, &ip).await;
    Ok(created(note))
}

#[utoipa::path(patch, path = "/api/v1/event-notes/{id}", tag = "meeting-notes", params(("id" = String, Path)), request_body = EventNoteInput, responses((status = 200, body = EventNote)))]
pub async fn update(
    State(state): State<AppState>,
    Extension(ip): Extension<ClientIp>,
    user: AuthUser,
    Path(id): Path<String>,
    ApiJson(req): ApiJson<EventNoteInput>,
) -> AppResult<Response> {
    let (e, note) = load_note(&state, &user, &id).await?;
    if !note.can_edit {
        return Err(AppError::forbidden());
    }
    let date = match req.occurrence_date.as_deref().map(str::trim).filter(|d| !d.is_empty()) {
        Some(d) => {
            let d = parse_date("occurrence_date", d)?.format("%Y-%m-%d").to_string();
            if d != note.occurrence_date && !occurrence_dates(&e).contains(&d) {
                return Err(AppError::field("occurrence_date", "The event does not take place on this date"));
            }
            d
        }
        None => note.occurrence_date.clone(),
    };
    let title = req.title.map(|t| t.trim().to_string()).unwrap_or_else(|| note.title.clone());
    let body = req.body.unwrap_or_else(|| note.body.clone());
    check_text(&title, &body)?;
    let current: Vec<String> = note.files.iter().map(|f| f.id.clone()).collect();
    let files = match req.file_ids {
        Some(ids) => Some(check_files(&state, &user, &ids, &current).await?),
        None => None,
    };
    sqlx::query("UPDATE event_notes SET occurrence_date = ?, title = ?, body = ?, updated_at = ? WHERE id = ?")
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
    let (e, note) = load_note(&state, &user, &id).await?;
    log_note(&state, &user, "meeting_note.update", &e, &note, &ip).await;
    Ok(json(note))
}

#[utoipa::path(delete, path = "/api/v1/event-notes/{id}", tag = "meeting-notes", params(("id" = String, Path)), responses((status = 204)))]
pub async fn delete(
    State(state): State<AppState>,
    Extension(ip): Extension<ClientIp>,
    user: AuthUser,
    Path(id): Path<String>,
) -> AppResult<Response> {
    let (e, note) = load_note(&state, &user, &id).await?;
    if !note.can_edit {
        return Err(AppError::forbidden());
    }
    sqlx::query("DELETE FROM event_notes WHERE id = ?").bind(&id).execute(&state.pool).await?;
    for f in &note.files {
        storage::delete_if_orphaned(&state, &f.id).await?;
    }
    log_note(&state, &user, "meeting_note.delete", &e, &note, &ip).await;
    Ok(no_content())
}

/// Uploads a file for a meeting note; attach it by sending its id in `file_ids`.
#[utoipa::path(post, path = "/api/v1/calendar/events/{id}/notes/files", tag = "meeting-notes", params(("id" = String, Path)),
    request_body(content_type = "multipart/form-data", description = "Field `file`"), responses((status = 201, body = FileMeta)))]
pub async fn upload(State(state): State<AppState>, user: AuthUser, Path(id): Path<String>, mut mp: Multipart) -> AppResult<Response> {
    let e = visible_event(&state, &user, &id).await?;
    if !can_write(&user, &e) {
        return Err(AppError::forbidden());
    }
    let field = mp
        .next_field()
        .await
        .map_err(|e| AppError::bad_request(format!("Invalid upload: {e}")))?
        .ok_or_else(|| AppError::bad_request("No file was uploaded"))?;
    let policy = storage::UploadPolicy { allowed_exts: vec![], max_bytes: state.config.max_upload_mb * 1024 * 1024 };
    let meta = storage::store_field(&state, field, &user.id, &policy).await?;
    Ok(created(meta))
}
