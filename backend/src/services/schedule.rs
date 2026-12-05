//! Course class schedule: when course day N of week W takes place.

use std::collections::HashMap;

use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveTime, Utc};
use chrono_tz::Tz;
use sqlx::SqlitePool;

use super::recurrence::to_utc;
use crate::{errors::AppResult, models::course::ScheduleSlot};

/// A one-off change to a single class; `None` fields follow the weekly schedule.
#[derive(Debug, Clone, Default, sqlx::FromRow)]
pub struct ClassOverride {
    pub week_number: i64,
    pub day_number: i64,
    pub date: Option<String>,
    pub start_time: Option<String>,
    pub end_time: Option<String>,
    pub location: Option<String>,
    pub meeting_url: Option<String>,
    pub note: String,
    pub cancelled: bool,
}

/// Overrides of a course, keyed by (week number, course day).
pub async fn overrides(pool: &SqlitePool, course_id: &str) -> AppResult<HashMap<(i64, i64), ClassOverride>> {
    let rows: Vec<ClassOverride> = sqlx::query_as(
        "SELECT week_number, day_number, date, start_time, end_time, location, meeting_url, note, cancelled FROM class_overrides WHERE course_id = ?",
    )
    .bind(course_id)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|r| ((r.week_number, r.day_number), r)).collect())
}

/// When and where one class actually meets.
pub struct Class {
    pub date: Option<NaiveDate>,
    pub starts: Option<DateTime<Utc>>,
    pub ends: Option<DateTime<Utc>>,
    pub location: String,
    /// Link set for this one class; it wins over lesson and weekly links.
    pub meeting_url: Option<String>,
    pub note: String,
    /// Moved or changed, and still taking place.
    pub rescheduled: bool,
    /// Called off; `note` says why. Show no join link and take no attendance.
    pub cancelled: bool,
}

/// Applies a class's override, if any, to its weekly slot.
pub fn class(start_date: Option<NaiveDate>, week_number: i64, slot: &ScheduleSlot, change: Option<&ClassOverride>, tz: Tz) -> Class {
    let date = change
        .and_then(|c| c.date.as_deref())
        .and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
        .or_else(|| start_date.map(|s| class_date(s, week_number, slot.weekday as u32)));
    let (start, end) = match change.and_then(|c| c.start_time.as_deref().map(|s| (s, c.end_time.as_deref()))) {
        Some(times) => times,
        None => (slot.start_time.as_str(), slot.end_time.as_deref()),
    };
    let times = match (date, parse_time(start)) {
        (Some(d), Some(t)) => Some(class_times(d, t, end.and_then(parse_time), tz)),
        _ => None,
    };
    let cancelled = change.is_some_and(|c| c.cancelled);
    Class {
        date,
        starts: times.map(|(s, _)| s),
        ends: times.and_then(|(_, e)| e),
        location: change.and_then(|c| c.location.clone()).unwrap_or_else(|| slot.location.clone()),
        meeting_url: change.filter(|c| !c.cancelled).and_then(|c| c.meeting_url.clone()),
        note: change.map(|c| c.note.clone()).unwrap_or_default(),
        rescheduled: change.is_some() && !cancelled,
        cancelled,
    }
}

/// Date of the class on ISO `weekday` (1 = Monday) in course week `week_number`. Weeks are the
/// 7 days starting at `start_date + (week_number - 1) * 7`, as in `progress::week_start_date`,
/// so a course starting on a Wednesday has its Monday class on day 6 of each week.
pub fn class_date(start_date: NaiveDate, week_number: i64, weekday: u32) -> NaiveDate {
    let week_start = start_date + Duration::days((week_number - 1) * 7);
    let offset = (i64::from(weekday) - i64::from(week_start.weekday().number_from_monday())).rem_euclid(7);
    week_start + Duration::days(offset)
}

pub fn parse_time(v: &str) -> Option<NaiveTime> {
    NaiveTime::parse_from_str(v, "%H:%M").ok()
}

/// Start and end of a class in UTC.
pub fn class_times(date: NaiveDate, start: NaiveTime, end: Option<NaiveTime>, tz: Tz) -> (DateTime<Utc>, Option<DateTime<Utc>>) {
    (to_utc(tz, date.and_time(start)), end.map(|e| to_utc(tz, date.and_time(e))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn class_dates_fall_inside_their_week() {
        // Course starts Monday 2026-10-19.
        assert_eq!(class_date(d("2026-10-19"), 1, 1), d("2026-10-19"));
        assert_eq!(class_date(d("2026-10-19"), 1, 3), d("2026-10-21"));
        assert_eq!(class_date(d("2026-10-19"), 2, 5), d("2026-10-30"));
        // Course starts Wednesday 2026-10-21: week 1 runs Wed..Tue, so its Monday is the 26th.
        assert_eq!(class_date(d("2026-10-21"), 1, 3), d("2026-10-21"));
        assert_eq!(class_date(d("2026-10-21"), 1, 1), d("2026-10-26"));
        assert_eq!(class_date(d("2026-10-21"), 2, 2), d("2026-11-03"));
    }

    #[test]
    fn class_times_use_the_schedule_timezone() {
        let (s, e) = class_times(d("2026-10-19"), parse_time("10:00").unwrap(), parse_time("12:30"), chrono_tz::Europe::Istanbul);
        assert_eq!(s.to_rfc3339(), "2026-10-19T07:00:00+00:00");
        assert_eq!(e.unwrap().to_rfc3339(), "2026-10-19T09:30:00+00:00");
        assert!(parse_time("24:00").is_none() && parse_time("9:5x").is_none());
    }
}
