//! Grading students who submitted nothing, and one-off class changes.

mod common;

use axum::http::StatusCode;
use common::*;
use serde_json::json;

#[tokio::test]
async fn instructor_grades_students_without_a_submission() {
    let app = TestApp::new().await;
    let mut admin = app.admin().await;
    let (course_id, week_id, _) = published_course(&mut admin).await;
    admin.patch(&format!("/api/v1/weeks/{week_id}"), json!({ "status": "published" })).await.assert(StatusCode::OK);
    let ada = create_student(&mut admin, "ada@example.com", &course_id).await;
    let r = admin
        .post(
            "/api/v1/assignments",
            json!({ "course_id": course_id, "week_id": week_id, "title": "Report", "kind": "written", "max_grade": 100,
                    "due_at": "2020-01-01T00:00:00Z", "late_policy": "penalty", "late_penalty_percent": 50, "status": "published" }),
        )
        .await
        .assert(StatusCode::CREATED);
    let id = r.body["id"].as_str().unwrap().to_string();
    let base = format!("/api/v1/assignments/{id}/students/{ada}");

    let empty = admin.get(&format!("{base}/submission")).await.assert(StatusCode::OK);
    assert_eq!(empty.body["status"], "not_started");

    // Rejected and hidden reviews leave nothing behind.
    admin.post(&format!("{base}/review"), json!({ "action": "return", "score": 500 })).await.assert(StatusCode::UNPROCESSABLE_ENTITY);
    admin.post(&format!("{base}/review"), json!({ "action": "save", "score": 50 })).await.assert(StatusCode::CONFLICT);
    let gb = admin.get(&format!("/api/v1/courses/{course_id}/gradebook")).await.assert(StatusCode::OK);
    assert_eq!(gb.body["rows"][0]["cells"][&id]["state"], "missing");

    let graded = admin.post(&format!("{base}/review"), json!({ "action": "return", "score": 80 })).await.assert(StatusCode::OK);
    assert_eq!(graded.body["status"], "graded");
    assert_eq!(graded.body["grade"]["score"], 80.0, "nothing was handed in late, so no penalty");
    assert!(graded.body["submitted_at"].is_null());
    admin.post(&format!("{base}/review"), json!({ "action": "return", "score": 90 })).await.assert(StatusCode::OK);

    let mut s = app.client();
    s.login("ada@example.com", "student-pass-1").await;
    let mine = s.get(&format!("/api/v1/assignments/{id}/submission")).await.assert(StatusCode::OK);
    assert_eq!(mine.body["grade"]["score"], 90.0);
    assert_eq!(mine.body["can_edit"], false);
    s.get(&format!("{base}/submission")).await.assert(StatusCode::FORBIDDEN);
    s.post(&format!("{base}/review"), json!({ "action": "return", "score": 100 })).await.assert(StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn group_members_are_graded_through_the_leader() {
    let app = TestApp::new().await;
    let mut admin = app.admin().await;
    let (course_id, week_id, _) = published_course(&mut admin).await;
    admin.patch(&format!("/api/v1/weeks/{week_id}"), json!({ "status": "published" })).await.assert(StatusCode::OK);
    let ada = create_student(&mut admin, "ada@example.com", &course_id).await;
    let bob = create_student(&mut admin, "bob@example.com", &course_id).await;
    let eve = create_student(&mut admin, "eve@example.com", &course_id).await;
    let r = admin
        .post(
            "/api/v1/assignments",
            json!({ "course_id": course_id, "week_id": week_id, "title": "Team", "kind": "written", "is_group": true, "status": "published" }),
        )
        .await
        .assert(StatusCode::CREATED);
    let id = r.body["id"].as_str().unwrap().to_string();
    admin
        .post(&format!("/api/v1/assignments/{id}/groups"), json!({ "name": "A", "leader_id": ada, "member_ids": [ada, bob] }))
        .await
        .assert(StatusCode::CREATED);

    admin
        .post(&format!("/api/v1/assignments/{id}/students/{eve}/review"), json!({ "action": "return", "score": 10 }))
        .await
        .assert(StatusCode::BAD_REQUEST);
    let graded = admin
        .post(&format!("/api/v1/assignments/{id}/students/{bob}/review"), json!({ "action": "return", "score": 70 }))
        .await
        .assert(StatusCode::OK);
    assert_eq!(graded.body["student_id"], ada.as_str());

    let mut s = app.client();
    s.login("bob@example.com", "student-pass-1").await;
    let mine = s.get(&format!("/api/v1/assignments/{id}/submission")).await.assert(StatusCode::OK);
    assert_eq!(mine.body["grade"]["score"], 70.0);
}

#[tokio::test]
async fn one_class_can_be_moved_without_touching_the_weekly_schedule() {
    let app = TestApp::new().await;
    let mut admin = app.admin().await;
    let (course_id, week_id, lessons) = published_course(&mut admin).await;
    admin.patch(&format!("/api/v1/weeks/{week_id}"), json!({ "status": "published" })).await.assert(StatusCode::OK);
    admin.patch(&format!("/api/v1/lessons/{}", lessons[0]), json!({ "status": "published" })).await.assert(StatusCode::OK);
    create_student(&mut admin, "ada@example.com", &course_id).await;
    admin.patch(&format!("/api/v1/courses/{course_id}"), json!({ "start_date": "2020-01-06" })).await.assert(StatusCode::OK);
    admin
        .put(
            &format!("/api/v1/courses/{course_id}/schedule"),
            json!({ "timezone": "Europe/Istanbul", "slots": [{ "day_number": 1, "weekday": 1, "start_time": "10:00", "end_time": "12:00", "location": "Lab" }] }),
        )
        .await
        .assert(StatusCode::OK);
    admin
        .post(&format!("/api/v1/lessons/{}/notes", lessons[0]), json!({ "title": "Minutes", "body": "x" }))
        .await
        .assert(StatusCode::CREATED);
    let url = format!("/api/v1/courses/{course_id}/classes/1/1");
    admin.get(&format!("/api/v1/courses/{course_id}/classes/9/1")).await.assert(StatusCode::NOT_FOUND);
    admin.put(&url, json!({ "start_time": "14:00", "end_time": "13:00" })).await.assert(StatusCode::UNPROCESSABLE_ENTITY);

    let moved = admin
        .put(&url, json!({ "date": "2020-01-09", "start_time": "14:00", "end_time": "16:00", "location": "Room 5", "note": "Holiday" }))
        .await
        .assert(StatusCode::OK);
    assert_eq!(moved.body["rescheduled"], true);
    assert_eq!(moved.body["scheduled"]["date"], "2020-01-06");

    let att = admin.get(&format!("/api/v1/courses/{course_id}/attendance")).await.assert(StatusCode::OK);
    assert_eq!(att.body["sessions"][0]["date"], "2020-01-09");
    assert_eq!(att.body["sessions"][0]["location"], "Room 5");
    assert_eq!(att.body["sessions"][0]["rescheduled"], true);
    assert_eq!(att.body["sessions"][1]["date"], "2020-01-13", "other weeks stay on the weekly schedule");

    let mut s = app.client();
    s.login("ada@example.com", "student-pass-1").await;
    let lesson = s.get(&format!("/api/v1/lessons/{}", lessons[0])).await.assert(StatusCode::OK);
    assert_eq!(lesson.body["class_starts_at"].as_str().unwrap(), "2020-01-09T11:00:00.000Z");
    assert_eq!(lesson.body["class_location"], "Room 5");
    assert_eq!(lesson.body["class_note"], "Holiday");
    let cal = s.get("/api/v1/calendar?from=2020-01-01T00:00:00Z&to=2020-01-12T00:00:00Z").await.assert(StatusCode::OK);
    let class = cal.body.as_array().unwrap().iter().find(|e| e["kind"] == "class").unwrap();
    assert_eq!(class["location"], "Room 5");
    assert_eq!(class["class_session"]["rescheduled"], true);
    s.put(&url, json!({ "start_time": "09:00" })).await.assert(StatusCode::FORBIDDEN);
    let notes = admin.get(&format!("/api/v1/lessons/{}/notes", lessons[0])).await.assert(StatusCode::OK);
    assert!(notes.body.to_string().contains("\"occurrence_date\":\"2020-01-09\""), "{}", notes.body);

    let back = admin.delete(&url).await.assert(StatusCode::OK);
    assert_eq!(back.body["rescheduled"], false);
    assert_eq!(back.body["current"]["date"], "2020-01-06");
    let notes = admin.get(&format!("/api/v1/lessons/{}/notes", lessons[0])).await.assert(StatusCode::OK);
    assert!(notes.body.to_string().contains("\"occurrence_date\":\"2020-01-06\""));
}

#[tokio::test]
async fn one_class_can_be_cancelled_and_restored() {
    let app = TestApp::new().await;
    let mut admin = app.admin().await;
    let (course_id, week_id, lessons) = published_course(&mut admin).await;
    admin.patch(&format!("/api/v1/weeks/{week_id}"), json!({ "status": "published" })).await.assert(StatusCode::OK);
    admin.patch(&format!("/api/v1/lessons/{}", lessons[0]), json!({ "status": "published" })).await.assert(StatusCode::OK);
    let ada = create_student(&mut admin, "ada@example.com", &course_id).await;
    admin.patch(&format!("/api/v1/courses/{course_id}"), json!({ "start_date": "2020-01-06" })).await.assert(StatusCode::OK);
    admin
        .put(
            &format!("/api/v1/courses/{course_id}/schedule"),
            json!({ "timezone": "Europe/Istanbul", "slots": [{ "day_number": 1, "weekday": 1, "start_time": "10:00", "meeting_url": "https://meet.example.com/x" }] }),
        )
        .await
        .assert(StatusCode::OK);
    let url = format!("/api/v1/courses/{course_id}/classes/1/1");
    let attendance = format!("/api/v1/courses/{course_id}/attendance");
    let mark = |status: Option<&str>| json!({ "week_number": 1, "day_number": 1, "records": [{ "student_id": ada, "status": status }] });
    let cancel = json!({ "start_time": "10:00", "note": "Instructor is ill", "cancelled": true });

    admin.put(&attendance, mark(Some("present"))).await.assert(StatusCode::OK);
    admin.put(&url, cancel.clone()).await.assert(StatusCode::CONFLICT);
    admin.put(&attendance, mark(None)).await.assert(StatusCode::OK);
    let done = admin.put(&url, cancel.clone()).await.assert(StatusCode::OK);
    assert_eq!(done.body["cancelled"], true);
    assert_eq!(done.body["rescheduled"], false);

    let att = admin.get(&attendance).await.assert(StatusCode::OK);
    assert!(att.body["sessions"].as_array().unwrap().iter().all(|s| s["key"] != "class:1-1"));
    admin.put(&attendance, mark(Some("present"))).await.assert(StatusCode::BAD_REQUEST);

    let mut s = app.client();
    s.login("ada@example.com", "student-pass-1").await;
    s.put(&url, cancel).await.assert(StatusCode::FORBIDDEN);
    let lesson = s.get(&format!("/api/v1/lessons/{}", lessons[0])).await.assert(StatusCode::OK);
    assert_eq!(lesson.body["class_cancelled"], true);
    assert_eq!(lesson.body["class_note"], "Instructor is ill");
    assert!(lesson.body["class_meeting_url"].is_null());
    let range = "/api/v1/calendar?from=2020-01-01T00:00:00Z&to=2020-01-12T00:00:00Z";
    let cal = s.get(range).await.assert(StatusCode::OK);
    let class = cal.body.as_array().unwrap().iter().find(|e| e["kind"] == "class").unwrap();
    assert_eq!(class["class_session"]["cancelled"], true);
    assert!(class["meeting_url"].is_null());

    admin.delete(&url).await.assert(StatusCode::OK);
    let cal = s.get(range).await.assert(StatusCode::OK);
    let class = cal.body.as_array().unwrap().iter().find(|e| e["kind"] == "class").unwrap();
    assert_eq!(class["class_session"]["cancelled"], false);
    assert_eq!(class["meeting_url"], "https://meet.example.com/x");
}
