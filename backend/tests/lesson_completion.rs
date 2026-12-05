//! Lessons completed from attendance or by the instructor.

mod common;

use axum::http::StatusCode;
use common::*;
use serde_json::json;

#[tokio::test]
async fn attendance_and_the_instructor_complete_lessons() {
    let app = TestApp::new().await;
    let mut admin = app.admin().await;
    let (course_id, week_id, lessons) = published_course(&mut admin).await;
    admin.patch(&format!("/api/v1/weeks/{week_id}"), json!({ "status": "published" })).await.assert(StatusCode::OK);
    for l in &lessons {
        admin.patch(&format!("/api/v1/lessons/{l}"), json!({ "status": "published" })).await.assert(StatusCode::OK);
    }
    let ada = create_student(&mut admin, "ada@example.com", &course_id).await;
    admin
        .put(
            &format!("/api/v1/courses/{course_id}/schedule"),
            json!({ "timezone": "Europe/Istanbul", "slots": [
                { "day_number": 1, "weekday": 1, "start_time": "10:00" },
                { "day_number": 2, "weekday": 2, "start_time": "10:00" } ] }),
        )
        .await
        .assert(StatusCode::OK);
    let attendance = format!("/api/v1/courses/{course_id}/attendance");
    let mark =
        |day: i64, status: &str| json!({ "week_number": 1, "day_number": day, "records": [{ "student_id": ada, "status": status }] });
    let report = format!("/api/v1/courses/{course_id}/report");
    let source = |body: &serde_json::Value, lesson: &str| body["students"][0]["completed_lessons"][lesson]["source"].clone();

    admin.put(&attendance, mark(1, "present")).await.assert(StatusCode::OK);
    let r = admin.get(&report).await.assert(StatusCode::OK);
    assert!(source(&r.body, &lessons[0]).is_null(), "off by default");

    // Switching it on counts attendance already taken.
    admin.patch(&format!("/api/v1/lessons/{}", lessons[0]), json!({ "complete_on_attendance": true })).await.assert(StatusCode::OK);
    let r = admin.get(&report).await.assert(StatusCode::OK);
    assert_eq!(source(&r.body, &lessons[0]), "attendance");

    let mut s = app.client();
    s.login("ada@example.com", "student-pass-1").await;
    let own = format!("/api/v1/lessons/{}/complete", lessons[0]);
    s.delete(&own).await.assert(StatusCode::CONFLICT);
    let by_hand = |lesson: &str| format!("/api/v1/courses/{course_id}/students/{ada}/lessons/{lesson}/complete");
    s.put(&by_hand(&lessons[1]), json!({})).await.assert(StatusCode::FORBIDDEN);
    admin.delete(&by_hand(&lessons[0])).await.assert(StatusCode::CONFLICT);

    admin.put(&attendance, mark(1, "absent")).await.assert(StatusCode::OK);
    let r = admin.get(&report).await.assert(StatusCode::OK);
    assert!(source(&r.body, &lessons[0]).is_null(), "absent takes the attendance completion back");

    // A student's own completion survives an absence, and undoing it falls back to attendance.
    s.post(&own, json!({})).await.assert(StatusCode::NO_CONTENT);
    admin.put(&attendance, mark(1, "late")).await.assert(StatusCode::OK);
    admin.put(&attendance, mark(1, "absent")).await.assert(StatusCode::OK);
    let r = admin.get(&report).await.assert(StatusCode::OK);
    assert_eq!(source(&r.body, &lessons[0]), "student");
    admin.put(&attendance, mark(1, "present")).await.assert(StatusCode::OK);
    s.delete(&own).await.assert(StatusCode::NO_CONTENT);
    let r = admin.get(&report).await.assert(StatusCode::OK);
    assert_eq!(source(&r.body, &lessons[0]), "attendance");

    admin.put(&by_hand(&lessons[1]), json!({})).await.assert(StatusCode::NO_CONTENT);
    s.delete(&format!("/api/v1/lessons/{}/complete", lessons[1])).await.assert(StatusCode::CONFLICT);
    let lesson = s.get(&format!("/api/v1/lessons/{}", lessons[1])).await.assert(StatusCode::OK);
    assert_eq!(lesson.body["completed_by"], "instructor");
    admin.delete(&by_hand(&lessons[1])).await.assert(StatusCode::NO_CONTENT);

    // The course-wide switch covers every lesson, and turning it off keeps completions made by hand.
    admin.put(&attendance, mark(2, "present")).await.assert(StatusCode::OK);
    admin.put(&by_hand(&lessons[2]), json!({})).await.assert(StatusCode::NO_CONTENT);
    let url = format!("/api/v1/courses/{course_id}/attendance-completion");
    s.put(&url, json!({ "enabled": true })).await.assert(StatusCode::FORBIDDEN);
    admin.put(&url, json!({ "enabled": true })).await.assert(StatusCode::OK);
    let r = admin.get(&report).await.assert(StatusCode::OK);
    assert_eq!(source(&r.body, &lessons[1]), "attendance");
    assert_eq!(r.body["students"][0]["lessons_completed"], 3);
    admin.put(&url, json!({ "enabled": false })).await.assert(StatusCode::OK);
    let r = admin.get(&report).await.assert(StatusCode::OK);
    assert_eq!(r.body["students"][0]["lessons_completed"], 1);
    assert_eq!(source(&r.body, &lessons[2]), "instructor");
}
