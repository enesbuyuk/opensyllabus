use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::{misc::Recurrence, submission::FileMeta, user::UserSummary};

/// A note written for one occurrence of a calendar event.
#[derive(Serialize, ToSchema)]
pub struct EventNote {
    pub id: String,
    pub event_id: String,
    /// Occurrence the note is about (YYYY-MM-DD in the event timezone).
    pub occurrence_date: String,
    pub title: String,
    /// Markdown.
    pub body: String,
    pub author_id: Option<String>,
    pub author_name: Option<String>,
    pub files: Vec<FileMeta>,
    pub created_at: String,
    pub updated_at: String,
    /// The viewer may edit or delete this note.
    pub can_edit: bool,
}

/// An event on the meeting notes page.
#[derive(Serialize, ToSchema)]
pub struct MeetingNotesEvent {
    pub event_id: String,
    pub title: String,
    pub kind: String,
    pub course_id: String,
    pub course_title: String,
    /// First occurrence.
    pub starts_at: String,
    pub ends_at: Option<String>,
    pub location: String,
    pub timezone: String,
    pub recurrence: Option<Recurrence>,
    pub note_takers: Vec<UserSummary>,
    /// The viewer may add notes (admin or note taker).
    pub can_write: bool,
    pub note_count: i64,
    pub last_note_at: Option<String>,
}

/// One event with its notes, newest occurrence first.
#[derive(Serialize, ToSchema)]
pub struct EventNotes {
    pub event: MeetingNotesEvent,
    /// Occurrence dates a note can be written for: past ones and those in the next two weeks, newest first.
    pub occurrences: Vec<String>,
    pub notes: Vec<EventNote>,
}

#[derive(Deserialize, ToSchema)]
pub struct EventNoteInput {
    /// Required when creating.
    pub occurrence_date: Option<String>,
    pub title: Option<String>,
    pub body: Option<String>,
    /// Attached files (uploaded through `POST /calendar/events/{id}/notes/files`), in order; omitted leaves them unchanged.
    pub file_ids: Option<Vec<String>>,
}
