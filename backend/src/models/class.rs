use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// When and where a class meets. Times are in the schedule timezone.
#[derive(Serialize, ToSchema)]
pub struct ClassValues {
    /// YYYY-MM-DD; absent while the course has no start date.
    pub date: Option<String>,
    /// HH:MM
    pub start_time: String,
    pub end_time: Option<String>,
    pub location: String,
    pub meeting_url: Option<String>,
}

/// One class of a course (course day `day_number` of week `week_number`).
#[derive(Serialize, ToSchema)]
pub struct ClassDetail {
    pub week_number: i64,
    pub day_number: i64,
    pub timezone: String,
    /// What the weekly schedule says.
    pub scheduled: ClassValues,
    /// What applies to this class, including any change.
    pub current: ClassValues,
    pub rescheduled: bool,
    /// This class is called off.
    pub cancelled: bool,
    pub note: String,
}

/// The values this one class should have. Anything equal to the weekly schedule keeps following it.
#[derive(Deserialize, ToSchema)]
pub struct ClassChange {
    pub date: Option<String>,
    pub start_time: String,
    pub end_time: Option<String>,
    #[serde(default)]
    pub location: String,
    pub meeting_url: Option<String>,
    #[serde(default)]
    pub note: String,
    /// Calls the class off; the note tells students why.
    #[serde(default)]
    pub cancelled: bool,
}
