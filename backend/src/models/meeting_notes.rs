use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::{misc::Recurrence, submission::FileMeta, user::UserSummary};

/// A note written for one meeting: an occurrence of a calendar event, or a lesson's class.
#[derive(Serialize, ToSchema)]
pub struct EventNote {
    pub id: String,
    pub event_id: Option<String>,
    pub lesson_id: Option<String>,
    /// Meeting date (YYYY-MM-DD; for an event in its timezone). Empty for a lesson without a class date.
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

/// Something meeting notes are kept for: a calendar event or a lesson.
#[derive(Serialize, ToSchema)]
pub struct MeetingNotesSubject {
    /// `event` or `lesson`.
    pub subject: String,
    /// Event or lesson id.
    pub id: String,
    pub title: String,
    /// Event type (`session`, `lab`, ...) or `lesson`.
    pub kind: String,
    pub course_id: String,
    pub course_title: String,
    /// Lessons: their week.
    pub week_number: Option<i64>,
    /// Event: first occurrence. Lesson: its class start, when scheduled.
    pub starts_at: Option<String>,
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

/// One event or lesson with its notes, newest meeting first.
#[derive(Serialize, ToSchema)]
pub struct EventNotes {
    pub subject: MeetingNotesSubject,
    /// Meeting dates a note can be written for, newest first: past occurrences and those in the next
    /// two weeks for an event; the class date (or `""`) for a lesson.
    pub occurrences: Vec<String>,
    pub notes: Vec<EventNote>,
}

#[derive(Deserialize, ToSchema)]
pub struct EventNoteInput {
    /// Required when creating a note for an event; ignored for lessons.
    pub occurrence_date: Option<String>,
    pub title: Option<String>,
    pub body: Option<String>,
    /// Attached files (uploaded through the `notes/files` endpoint), in order; omitted leaves them unchanged.
    pub file_ids: Option<Vec<String>>,
}

#[derive(Deserialize, ToSchema)]
pub struct NoteTakersInput {
    /// Users who may write notes: enrolled in the course, or admins.
    pub user_ids: Vec<String>,
}
