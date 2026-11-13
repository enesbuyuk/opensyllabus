//! Activity log search: filters, paging and the user list.

mod common;

use axum::http::StatusCode;
use common::*;

#[tokio::test]
async fn audit_log_search_filters_and_pages() {
    let app = TestApp::new().await;
    let mut admin = app.admin().await;
    let (course_id, _, _) = published_course(&mut admin).await;
    let ada = create_student(&mut admin, "ada@example.com", &course_id).await;
    let mut s = app.client();
    s.login("ada@example.com", "student-pass-1").await.assert(StatusCode::OK);
    s.get("/api/v1/audit-logs/search").await.assert(StatusCode::FORBIDDEN);
    s.login("ada@example.com", "wrong-password").await;

    let all = admin.get("/api/v1/audit-logs/search?per_page=500").await.assert(StatusCode::OK);
    let total = all.body["total"].as_i64().unwrap();
    assert!(total >= 4, "admin login, course and student setup, student sign-ins");
    assert_eq!(all.body["items"].as_array().unwrap().len() as i64, total);

    // Paging keeps the newest first and splits the same set.
    let p1 = admin.get("/api/v1/audit-logs/search?per_page=2&page=1").await.assert(StatusCode::OK);
    let p2 = admin.get("/api/v1/audit-logs/search?per_page=2&page=2").await.assert(StatusCode::OK);
    assert_eq!(p1.body["total"], total);
    assert_eq!(p1.body["items"][0]["id"], all.body["items"][0]["id"]);
    assert_eq!(p2.body["items"][0]["id"], all.body["items"][2]["id"]);

    // By user.
    let mine = admin.get(&format!("/api/v1/audit-logs/search?actor_id={ada}")).await.assert(StatusCode::OK);
    let items = mine.body["items"].as_array().unwrap();
    assert!(!items.is_empty());
    assert!(items.iter().all(|i| i["actor_id"] == ada.as_str()));

    // Free text, with LIKE wildcards taken literally.
    let failed = admin.get("/api/v1/audit-logs/search?q=login_failed").await.assert(StatusCode::OK);
    assert_eq!(failed.body["total"], 1);
    assert_eq!(admin.get("/api/v1/audit-logs/search?q=login%25failed").await.body["total"], 0);
    assert_eq!(admin.get("/api/v1/audit-logs/search?action=auth.login_failed").await.body["total"], 1);

    // Date range.
    let past = admin.get("/api/v1/audit-logs/search?to=2000-01-01T00:00:00Z").await.assert(StatusCode::OK);
    assert_eq!(past.body["total"], 0);
    let recent = admin.get("/api/v1/audit-logs/search?from=2000-01-01T00:00:00Z&to=2999-01-01T00:00:00Z").await;
    assert_eq!(recent.body["total"], total);
    admin.get("/api/v1/audit-logs/search?from=2026-01-02T00:00:00Z&to=2026-01-01T00:00:00Z").await.assert(StatusCode::UNPROCESSABLE_ENTITY);
    admin.get("/api/v1/audit-logs/search?from=yesterday").await.assert(StatusCode::UNPROCESSABLE_ENTITY);

    let actors = admin.get("/api/v1/audit-logs/actors").await.assert(StatusCode::OK);
    let actors = actors.body.as_array().unwrap();
    assert!(actors.iter().any(|a| a["id"] == ada.as_str() && a["entries"].as_i64().unwrap() >= 1));
    assert!(actors.iter().any(|a| a["role"] == "admin"));
}
