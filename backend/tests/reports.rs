//! The instructor's student report.

mod common;

use axum::http::StatusCode;
use common::*;
use serde_json::json;

#[tokio::test]
async fn report_summarises_every_student_for_instructors_only() {
    let app = TestApp::new().await;
    let mut admin = app.admin().await;
    let (course_id, week_id, lessons) = published_course(&mut admin).await;
    admin.patch(&format!("/api/v1/weeks/{week_id}"), json!({ "status": "published" })).await.assert(StatusCode::OK);
    for lesson in &lessons[..2] {
        admin.patch(&format!("/api/v1/lessons/{lesson}"), json!({ "status": "published" })).await.assert(StatusCode::OK);
    }
    let ada = create_student(&mut admin, "ada@example.com", &course_id).await;
    let bob = create_student(&mut admin, "bob@example.com", &course_id).await;
    let mut ids = Vec::new();
    for (title, due) in [("Old", "2020-01-01T00:00:00Z"), ("Drafted", "2020-01-02T00:00:00Z"), ("Future", "2999-01-01T00:00:00Z")] {
        let r = admin
            .post(
                "/api/v1/assignments",
                json!({ "course_id": course_id, "week_id": week_id, "title": title, "kind": "written", "max_grade": 100,
                        "due_at": due, "status": "published" }),
            )
            .await
            .assert(StatusCode::CREATED);
        ids.push(r.body["id"].as_str().unwrap().to_string());
    }
    admin
        .post(&format!("/api/v1/assignments/{}/students/{ada}/review", ids[0]), json!({ "action": "return", "score": 80 }))
        .await
        .assert(StatusCode::OK);
    admin
        .put(
            &format!("/api/v1/courses/{course_id}/schedule"),
            json!({ "timezone": "Europe/Istanbul", "slots": [{ "day_number": 1, "weekday": 1, "start_time": "10:00", "end_time": "12:00" }] }),
        )
        .await
        .assert(StatusCode::OK);
    for (week, status) in [(1, "present"), (2, "absent")] {
        admin
            .put(
                &format!("/api/v1/courses/{course_id}/attendance"),
                json!({ "week_number": week, "day_number": 1, "records": [{ "student_id": ada, "status": status }] }),
            )
            .await
            .assert(StatusCode::OK);
    }

    let mut a = app.client();
    a.login("ada@example.com", "student-pass-1").await;
    a.post(&format!("/api/v1/lessons/{}/complete", lessons[0]), json!({})).await.assert(StatusCode::NO_CONTENT);

    let mut s = app.client();
    s.login("bob@example.com", "student-pass-1").await;
    s.send(axum::http::Method::PUT, &format!("/api/v1/assignments/{}/submission", ids[1]), Some(json!({ "body_md": "wip" })))
        .await
        .assert(StatusCode::OK);
    let url = format!("/api/v1/courses/{course_id}/report");
    s.get(&url).await.assert(StatusCode::FORBIDDEN);
    s.get(&format!("{url}.csv")).await.assert(StatusCode::FORBIDDEN);

    let r = admin.get(&url).await.assert(StatusCode::OK);
    let students = r.body["students"].as_array().unwrap();
    let of = |id: &str| students.iter().find(|x| x["student"]["id"] == id).unwrap();
    assert_eq!(of(&ada)["assignments_missing"], 1);
    assert_eq!(of(&ada)["assignments_completed"], 1);
    assert_eq!(of(&ada)["average_grade_percent"], 80.0);
    assert_eq!(of(&ada)["attendance"]["rate_percent"], 50.0);
    assert_eq!(of(&bob)["assignments_missing"], 2, "a saved draft past due is still missing");
    assert!(of(&bob)["attendance"]["rate_percent"].is_null());
    assert!(of(&bob)["last_login_at"].is_string());

    assert_eq!(r.body["lessons"].as_array().unwrap().len(), 2, "draft lessons are left out");
    assert_eq!(of(&ada)["completed_lessons"][&lessons[0]]["source"], "student");
    assert_eq!(of(&ada)["work"][&ids[0]]["state"], "graded");
    assert_eq!(of(&ada)["work"][&ids[0]]["score"], 80.0);
    assert_eq!(of(&bob)["work"][&ids[1]]["state"], "missing");
    assert_eq!(of(&bob)["work"][&ids[2]]["state"], "not_started");
    assert_eq!(of(&ada)["marks"]["class:1-1"], "present");
    assert_eq!(r.body["sessions"].as_array().unwrap().len(), 2, "unmarked classes without a date are left out");

    let csv = admin.get(&format!("{url}.csv")).await.assert(StatusCode::OK);
    let text = String::from_utf8(csv.raw).unwrap();
    assert!(text.contains("\"ada@example.com\"") && text.contains("\"50.0\""), "{text}");
}

#[tokio::test]
async fn report_dates_lessons_and_assignments() {
    let app = TestApp::new().await;
    let mut admin = app.admin().await;
    let (course_id, week_id, lessons) = published_course(&mut admin).await;
    admin.patch(&format!("/api/v1/weeks/{week_id}"), json!({ "status": "published" })).await.assert(StatusCode::OK);
    for l in &lessons[..2] {
        admin.patch(&format!("/api/v1/lessons/{l}"), json!({ "status": "published" })).await.assert(StatusCode::OK);
    }
    admin.patch(&format!("/api/v1/courses/{course_id}"), json!({ "start_date": "2020-01-06" })).await.assert(StatusCode::OK);
    admin
        .put(
            &format!("/api/v1/courses/{course_id}/schedule"),
            json!({ "timezone": "Europe/Istanbul", "slots": [
                { "day_number": 1, "weekday": 1, "start_time": "10:00" },
                { "day_number": 2, "weekday": 2, "start_time": "10:00" } ] }),
        )
        .await
        .assert(StatusCode::OK);
    admin
        .put(&format!("/api/v1/courses/{course_id}/classes/1/1"), json!({ "date": "2020-01-09", "start_time": "10:00" }))
        .await
        .assert(StatusCode::OK);
    admin
        .put(&format!("/api/v1/courses/{course_id}/classes/1/2"), json!({ "start_time": "10:00", "cancelled": true }))
        .await
        .assert(StatusCode::OK);
    admin
        .post(
            "/api/v1/assignments",
            json!({ "course_id": course_id, "week_id": week_id, "title": "Report", "kind": "written", "status": "published" }),
        )
        .await
        .assert(StatusCode::CREATED);
    let r = admin.get(&format!("/api/v1/courses/{course_id}/report")).await.assert(StatusCode::OK);
    assert_eq!(r.body["lessons"][0]["date"], "2020-01-09");
    assert_eq!(r.body["lessons"][0]["cancelled"], false);
    assert_eq!(r.body["lessons"][1]["date"], "2020-01-07");
    assert_eq!(r.body["lessons"][1]["cancelled"], true);
    assert!(r.body["assignments"][0]["given_at"].as_str().unwrap().starts_with("20"));
}
