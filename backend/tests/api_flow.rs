use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use firm_api::{AppConfig, create_app};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;

async fn test_pool() -> PgPool {
    let database_url = std::env::var("FIRM_TEST_DATABASE_URL")
        .unwrap_or_else(|_| "postgres://firm:firm@127.0.0.1:5432/firm_test".to_string());
    let pool = PgPool::connect(&database_url)
        .await
        .expect("connect test postgres");
    sqlx::migrate!("../migrations")
        .run(&pool)
        .await
        .expect("run migrations");
    sqlx::query("TRUNCATE rate_events, moderation_logs, likes, ideas RESTART IDENTITY CASCADE")
        .execute(&pool)
        .await
        .expect("truncate test tables");
    pool
}

fn config() -> AppConfig {
    AppConfig {
        bind_addr: "127.0.0.1:34567".parse().unwrap(),
        database_url: "postgres://firm:firm@127.0.0.1:5432/firm_test".to_string(),
        cookie_secret: "test-cookie-secret-at-least-32-bytes".to_string(),
        hash_secret: "test-hash-secret-at-least-32-bytes".to_string(),
        moderation_provider: "local_rules".to_string(),
        aliyun_access_key_id: None,
        aliyun_access_key_secret: None,
        aliyun_region_id: "cn-beijing".to_string(),
        aliyun_moderation_service: "comment_detection_pro".to_string(),
        aliyun_helper_path: "/opt/firm/moderation/aliyun-text-moderation.mjs".to_string(),
        public_origin: "http://localhost:5173".to_string(),
        secure_cookie: false,
    }
}

async fn json_request(
    method: Method,
    uri: &str,
    body: Value,
    cookie: Option<&str>,
) -> Request<Body> {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .header("user-agent", "firm-api-test");
    if let Some(cookie) = cookie {
        builder = builder.header("cookie", cookie);
    }
    builder
        .body(Body::from(body.to_string()))
        .expect("request body")
}

async fn empty_request(method: Method, uri: &str, cookie: Option<&str>) -> Request<Body> {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header("user-agent", "firm-api-test");
    if let Some(cookie) = cookie {
        builder = builder.header("cookie", cookie);
    }
    builder.body(Body::empty()).expect("request body")
}

async fn response_json(response: axum::response::Response) -> Value {
    let bytes = response
        .into_body()
        .collect()
        .await
        .expect("read response")
        .to_bytes();
    serde_json::from_slice(&bytes).expect("json response")
}

fn response_cookie(headers: &axum::http::HeaderMap) -> String {
    headers
        .get("set-cookie")
        .expect("set-cookie")
        .to_str()
        .expect("cookie string")
        .split(';')
        .next()
        .expect("cookie pair")
        .to_string()
}

#[tokio::test]
async fn create_idea_publishes_safe_content_and_sets_anon_cookie() {
    let pool = test_pool().await;
    let app = create_app(pool, config());

    let response = app
        .oneshot(
            json_request(
                Method::POST,
                "/api/ideas",
                json!({ "content": "我想每天坚持完成一个小目标。" }),
                None,
            )
            .await,
        )
        .await
        .expect("response");

    assert_eq!(response.status(), StatusCode::CREATED);
    assert!(response.headers().contains_key("set-cookie"));

    let body = response_json(response).await;
    assert_eq!(body["content"], "我想每天坚持完成一个小目标。");
    assert_eq!(body["like_count"], 0);
    assert_eq!(body["status"], "published");
}

#[tokio::test]
async fn create_idea_rejects_blocked_content_without_publishing() {
    let pool = test_pool().await;
    let app = create_app(pool.clone(), config());

    let response = app
        .oneshot(
            json_request(
                Method::POST,
                "/api/ideas",
                json!({ "content": "这是赌博广告，联系我下注。" }),
                None,
            )
            .await,
        )
        .await
        .expect("response");

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM ideas")
        .fetch_one(&pool)
        .await
        .expect("count ideas");
    assert_eq!(count, 0);
}

#[tokio::test]
async fn like_is_idempotent_for_same_anon_cookie() {
    let pool = test_pool().await;
    let app = create_app(pool, config());

    let create_response = app
        .clone()
        .oneshot(
            json_request(
                Method::POST,
                "/api/ideas",
                json!({ "content": "把长期目标拆成今天能做的一步。" }),
                None,
            )
            .await,
        )
        .await
        .expect("create response");
    let cookie = response_cookie(create_response.headers());
    let idea = response_json(create_response).await;
    let idea_id = idea["id"].as_i64().expect("idea id");

    let first = app
        .clone()
        .oneshot(
            empty_request(
                Method::POST,
                &format!("/api/ideas/{idea_id}/like"),
                Some(&cookie),
            )
            .await,
        )
        .await
        .expect("first like");
    assert_eq!(first.status(), StatusCode::OK);
    let first_body = response_json(first).await;
    assert_eq!(first_body["like_count"], 1);
    assert_eq!(first_body["liked"], true);

    let second = app
        .oneshot(
            empty_request(
                Method::POST,
                &format!("/api/ideas/{idea_id}/like"),
                Some(&cookie),
            )
            .await,
        )
        .await
        .expect("second like");
    assert_eq!(second.status(), StatusCode::OK);
    let second_body = response_json(second).await;
    assert_eq!(second_body["like_count"], 1);
    assert_eq!(second_body["liked"], true);
}

#[tokio::test]
async fn get_single_idea_returns_liked_state_for_same_anon_cookie() {
    let pool = test_pool().await;
    let app = create_app(pool, config());

    let create_response = app
        .clone()
        .oneshot(
            json_request(
                Method::POST,
                "/api/ideas",
                json!({ "content": "Share this idea with friends for support." }),
                None,
            )
            .await,
        )
        .await
        .expect("create response");
    let cookie = response_cookie(create_response.headers());
    let idea = response_json(create_response).await;
    let idea_id = idea["id"].as_i64().expect("idea id");

    app.clone()
        .oneshot(
            empty_request(
                Method::POST,
                &format!("/api/ideas/{idea_id}/like"),
                Some(&cookie),
            )
            .await,
        )
        .await
        .expect("like response");

    let response = app
        .oneshot(empty_request(Method::GET, &format!("/api/ideas/{idea_id}"), Some(&cookie)).await)
        .await
        .expect("get response");

    assert_eq!(response.status(), StatusCode::OK);
    let body = response_json(response).await;
    assert_eq!(body["id"], idea_id);
    assert_eq!(body["content"], "Share this idea with friends for support.");
    assert_eq!(body["like_count"], 1);
    assert_eq!(body["liked"], true);
}

#[tokio::test]
async fn get_single_idea_returns_not_found_for_missing_id() {
    let pool = test_pool().await;
    let app = create_app(pool, config());

    let response = app
        .oneshot(empty_request(Method::GET, "/api/ideas/999999", None).await)
        .await
        .expect("response");

    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn top_and_latest_lists_only_published_ideas_in_expected_order() {
    let pool = test_pool().await;
    let app = create_app(pool.clone(), config());

    let first = app
        .clone()
        .oneshot(
            json_request(
                Method::POST,
                "/api/ideas",
                json!({ "content": "第一个想法，先写下来。" }),
                None,
            )
            .await,
        )
        .await
        .expect("first");
    let cookie = response_cookie(first.headers());
    let first_body = response_json(first).await;
    let first_id = first_body["id"].as_i64().expect("first id");

    let second = app
        .clone()
        .oneshot(
            json_request(
                Method::POST,
                "/api/ideas",
                json!({ "content": "第二个想法，公开寻求支持。" }),
                Some(&cookie),
            )
            .await,
        )
        .await
        .expect("second");
    let second_body = response_json(second).await;
    let second_id = second_body["id"].as_i64().expect("second id");

    app.clone()
        .oneshot(
            empty_request(
                Method::POST,
                &format!("/api/ideas/{first_id}/like"),
                Some(&cookie),
            )
            .await,
        )
        .await
        .expect("like first");

    let top = app
        .clone()
        .oneshot(empty_request(Method::GET, "/api/ideas/top?limit=20", Some(&cookie)).await)
        .await
        .expect("top");
    assert_eq!(top.status(), StatusCode::OK);
    let top_body = response_json(top).await;
    assert_eq!(top_body["items"][0]["id"], first_id);

    let latest = app
        .oneshot(empty_request(Method::GET, "/api/ideas?limit=20", Some(&cookie)).await)
        .await
        .expect("latest");
    assert_eq!(latest.status(), StatusCode::OK);
    let latest_body = response_json(latest).await;
    assert_eq!(latest_body["items"][0]["id"], second_id);
    assert_eq!(latest_body["items"][1]["id"], first_id);
}
