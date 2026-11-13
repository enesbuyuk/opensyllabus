//! Meeting notes on calendar events.

mod common;

use axum::http::StatusCode;
use common::*;
use serde_json::json;

#[tokio::test]
async fn note_takers_write_notes_and_course_members_read_them() {
    let app = TestApp::new().await;
    let mut admin = app.admin().await;
    let (course_id, _, _) = published_course(&mut admin).await;
    let ada = create_student(&mut admin, "ada@example.com", &course_id).await;
    let _bob = create_student(&mut admin, "bob@example.com", &course_id).await;
    let other = admin.post("/api/v1/courses", json!({ "title": "Other Course", "duration_weeks": 4, "days_per_week": 3 })).await;
    let other_course = other.assert(StatusCode::CREATED).body["id"].as_str().unwrap().to_string();
    let eve = create_student(&mut admin, "eve@example.com", &other_course).await;

    // Only people in the course can take notes.
    let base = json!({ "course_id": course_id, "title": "Weekly sync", "starts_at": "2026-01-02T18:00:00Z", "timezone": "UTC",
                       "recurrence": { "freq": "weekly", "count": 3 } });
    let mut bad = base.clone();
    bad["note_taker_ids"] = json!([eve]);
    admin.post("/api/v1/calendar/events", bad).await.assert(StatusCode::UNPROCESSABLE_ENTITY);
    let mut good = base.clone();
    good["note_taker_ids"] = json!([ada]);
    let ev = admin.post("/api/v1/calendar/events", good).await.assert(StatusCode::CREATED);
    let id = ev.body["id"].as_str().unwrap().to_string();
    assert_eq!(ev.body["note_taker_ids"], json!([ada]));

    let list = admin.get("/api/v1/meeting-notes").await.assert(StatusCode::OK);
    assert_eq!(list.body.as_array().unwrap().len(), 1);
    assert_eq!(list.body[0]["note_takers"][0]["id"], ada.as_str());

    let notes_url = format!("/api/v1/calendar/events/{id}/notes");
    let mut a = app.client();
    a.login("ada@example.com", "student-pass-1").await;
    let view = a.get(&notes_url).await.assert(StatusCode::OK);
    assert_eq!(view.body["event"]["can_write"], true);
    assert_eq!(view.body["occurrences"], json!(["2026-01-16", "2026-01-09", "2026-01-02"]));

    // Ada uploads a file and writes a note for the second meeting.
    let file = a.upload(&format!("{notes_url}/files"), "agenda.txt", b"1. robot hand").await.assert(StatusCode::CREATED);
    let file_id = file.body["id"].as_str().unwrap().to_string();
    a.post(&notes_url, json!({ "occurrence_date": "2026-01-05", "body": "x" })).await.assert(StatusCode::UNPROCESSABLE_ENTITY);
    a.post(&notes_url, json!({ "occurrence_date": "2026-01-09", "body": "  " })).await.assert(StatusCode::UNPROCESSABLE_ENTITY);
    let note = a
        .post(&notes_url, json!({ "occurrence_date": "2026-01-09", "title": "Gündem", "body": "- Işık sensörü", "file_ids": [file_id] }))
        .await
        .assert(StatusCode::CREATED);
    let note_id = note.body["id"].as_str().unwrap().to_string();
    assert_eq!(note.body["files"][0]["original_name"], "agenda.txt");
    assert_eq!(note.body["can_edit"], true);

    // Bob is in the course: he reads notes and files but cannot write or edit.
    let mut b = app.client();
    b.login("bob@example.com", "student-pass-1").await;
    let view = b.get(&notes_url).await.assert(StatusCode::OK);
    assert_eq!(view.body["event"]["can_write"], false);
    assert_eq!(view.body["notes"][0]["can_edit"], false);
    b.get(&format!("/api/v1/files/{file_id}")).await.assert(StatusCode::OK);
    b.post(&notes_url, json!({ "occurrence_date": "2026-01-09", "body": "x" })).await.assert(StatusCode::FORBIDDEN);
    b.patch(&format!("/api/v1/event-notes/{note_id}"), json!({ "body": "x" })).await.assert(StatusCode::FORBIDDEN);
    b.upload(&format!("{notes_url}/files"), "x.txt", b"x").await.assert(StatusCode::FORBIDDEN);

    // Eve is in another course and sees nothing.
    let mut e = app.client();
    e.login("eve@example.com", "student-pass-1").await;
    e.get(&notes_url).await.assert(StatusCode::NOT_FOUND);
    e.get(&format!("/api/v1/files/{file_id}")).await.assert(StatusCode::NOT_FOUND);
    assert!(e.get("/api/v1/meeting-notes").await.body.as_array().unwrap().is_empty());

    // Ada edits her note; removing the file deletes it.
    let edited = a.patch(&format!("/api/v1/event-notes/{note_id}"), json!({ "body": "- Işık sensörü\n- Servo", "file_ids": [] })).await;
    let edited = edited.assert(StatusCode::OK);
    assert_eq!(edited.body["title"], "Gündem");
    assert!(edited.body["files"].as_array().unwrap().is_empty());
    admin.get(&format!("/api/v1/files/{file_id}")).await.assert(StatusCode::NOT_FOUND);

    // Once Ada is no longer a note taker she cannot edit; the admin still can.
    admin.patch(&format!("/api/v1/calendar/events/{id}"), json!({ "note_taker_ids": [] })).await.assert(StatusCode::OK);
    a.patch(&format!("/api/v1/event-notes/{note_id}"), json!({ "body": "x" })).await.assert(StatusCode::FORBIDDEN);
    let list = admin.get("/api/v1/meeting-notes").await;
    assert_eq!(list.body[0]["note_count"], 1, "events with notes stay listed");
    admin.delete(&format!("/api/v1/event-notes/{note_id}")).await.assert(StatusCode::NO_CONTENT);
    assert!(admin.get("/api/v1/meeting-notes").await.body.as_array().unwrap().is_empty());

    let logs = admin.get("/api/v1/audit-logs/search?action=meeting_note").await.assert(StatusCode::OK);
    assert_eq!(logs.body["total"], 3);
}
