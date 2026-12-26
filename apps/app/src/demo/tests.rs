use super::bureau;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use serde_json::json;
use tower::ServiceExt as _;

#[test]
fn answers_depend_on_the_last_digit() {
    assert_eq!(bureau::answer("CM-100")["worstDaysPastDue"], 0);
    assert_eq!(bureau::answer("CM-107")["worstDaysPastDue"], 45);
    assert_eq!(bureau::answer("CM-109")["worstDaysPastDue"], 120);
    assert_eq!(bureau::answer("")["checked"], true);
}

#[tokio::test]
async fn the_bureau_refuses_a_request_without_its_key() {
    let call = |key: Option<&str>| {
        let mut req = Request::post("/report").header("content-type", "application/json");
        if let Some(key) = key {
            req = req.header("x-api-key", key);
        }
        bureau::router("secret".into()).oneshot(
            req.body(Body::from(json!({ "nationalId": "CM-109" }).to_string()))
                .unwrap(),
        )
    };
    assert_eq!(call(None).await.unwrap().status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        call(Some("other")).await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
    let ok = call(Some("secret")).await.unwrap();
    assert_eq!(ok.status(), StatusCode::OK);
    let body = axum::body::to_bytes(ok.into_body(), 1024).await.unwrap();
    let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(body, bureau::answer("CM-109"));
}
