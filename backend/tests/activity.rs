//! Page tracking and the instructor's activity report.

mod common;

use axum::http::StatusCode;
use common::*;
use serde_json::json;

#[tokio::test]
async fn student_pages_are_counted_for_the_instructor() {
    let app = TestApp::new().await;
    let mut admin = app.admin().await;
    let (course_id, week_id, lessons) = published_course(&mut admin).await;
    admin.patch(&format!("/api/v1/weeks/{week_id}"), json!({ "status": "published" })).await.assert(StatusCode::OK);
    admin.patch(&format!("/api/v1/lessons/{}", lessons[0]), json!({ "status": "published" })).await.assert(StatusCode::OK);
    let ada = create_student(&mut admin, "ada@example.com", &course_id).await;
    let mut s = app.client();
    s.login("ada@example.com", "student-pass-1").await;

    let lesson = format!("/lessons/{}", lessons[0]);
    let hidden = format!("/lessons/{}", lessons[1]);
    for path in [lesson.as_str(), lesson.as_str(), "/calendar", "/admin/reports", "/nothing", hidden.as_str()] {
        s.post("/api/v1/me/activity", json!({ "path": path })).await.assert(StatusCode::NO_CONTENT);
    }
    admin.post("/api/v1/me/activity", json!({ "path": lesson })).await.assert(StatusCode::NO_CONTENT);

    // A signal 40 seconds after the last one counts that time; one after a long gap does not.
    let rewind = |seconds: i64| {
        let at = (chrono::Utc::now() - chrono::Duration::seconds(seconds)).to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        sqlx::query("UPDATE page_views SET last_seen_at = ? WHERE path = ?").bind(at).bind(lesson.clone())
    };
    rewind(40).execute(&app.state.pool).await.unwrap();
    s.post("/api/v1/me/activity", json!({ "path": lesson, "kind": "ping" })).await.assert(StatusCode::NO_CONTENT);
    rewind(600).execute(&app.state.pool).await.unwrap();
    s.post("/api/v1/me/activity", json!({ "path": lesson, "kind": "ping" })).await.assert(StatusCode::NO_CONTENT);

    let url = format!("/api/v1/courses/{course_id}/report/activity");
    s.get(&url).await.assert(StatusCode::FORBIDDEN);
    let r = admin.get(&url).await.assert(StatusCode::OK);
    let students = r.body["students"].as_array().unwrap();
    assert_eq!(students.len(), 1);
    let a = &students[0];
    assert_eq!(a["student_id"], ada.as_str());
    assert_eq!(a["visits"], 2, "reloads, unknown pages, hidden lessons and the instructor are left out: {a}");
    let seconds = a["seconds"].as_i64().unwrap();
    assert!((40..=42).contains(&seconds), "{seconds}");
    assert_eq!(a["categories"][0]["category"], "lessons");
    assert_eq!(a["pages"][0]["path"], lesson.as_str());
    assert!(!a["pages"][0]["title"].as_str().unwrap().is_empty());
    assert_eq!(a["active_days"], 1);
    assert_eq!(a["sign_ins"], 1);
    assert!(a["history"].as_array().unwrap().iter().any(|h| h["kind"] == "sign_in"));
}
