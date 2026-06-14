use std::net::SocketAddr;
use std::sync::Arc;

use async_trait::async_trait;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use base64::engine::general_purpose::{STANDARD_NO_PAD, URL_SAFE_NO_PAD};
use chrono::{DateTime, Utc};
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::Sha256;
use sqlx::{FromRow, PgPool, Postgres, Transaction};
use tower_http::trace::TraceLayer;
use uuid::Uuid;

const ANON_COOKIE: &str = "firm_anon_id";
const MAX_CONTENT_CHARS: usize = 500;
const MIN_CONTENT_CHARS: usize = 5;

type HmacSha256 = Hmac<Sha256>;

#[derive(Clone, Debug)]
pub struct AppConfig {
    pub bind_addr: SocketAddr,
    pub database_url: String,
    pub cookie_secret: String,
    pub hash_secret: String,
    pub moderation_provider: String,
    pub aliyun_access_key_id: Option<String>,
    pub aliyun_access_key_secret: Option<String>,
    pub aliyun_region_id: String,
    pub aliyun_moderation_service: String,
    pub aliyun_helper_path: String,
    pub public_origin: String,
    pub secure_cookie: bool,
}

impl AppConfig {
    pub fn from_env() -> anyhow::Result<Self> {
        let bind_addr = std::env::var("FIRM_BIND_ADDR")
            .unwrap_or_else(|_| "127.0.0.1:34567".to_string())
            .parse()?;
        let database_url = std::env::var("DATABASE_URL")
            .unwrap_or_else(|_| "postgres://firm:firm@127.0.0.1:5432/firm".to_string());
        let public_origin = std::env::var("FIRM_PUBLIC_ORIGIN")
            .unwrap_or_else(|_| "https://firm.tianfu-lider.top".to_string());
        let secure_cookie = std::env::var("FIRM_SECURE_COOKIE")
            .map(|value| value == "true" || value == "1")
            .unwrap_or_else(|_| public_origin.starts_with("https://"));

        Ok(Self {
            bind_addr,
            database_url,
            cookie_secret: std::env::var("COOKIE_SECRET")
                .unwrap_or_else(|_| "change-me-cookie-secret-at-least-32-bytes".to_string()),
            hash_secret: std::env::var("HASH_SECRET")
                .unwrap_or_else(|_| "change-me-hash-secret-at-least-32-bytes".to_string()),
            moderation_provider: std::env::var("MODERATION_PROVIDER")
                .unwrap_or_else(|_| "mock".to_string()),
            aliyun_access_key_id: std::env::var("ALIYUN_ACCESS_KEY_ID").ok(),
            aliyun_access_key_secret: std::env::var("ALIYUN_ACCESS_KEY_SECRET").ok(),
            aliyun_region_id: std::env::var("ALIYUN_REGION_ID")
                .unwrap_or_else(|_| "cn-beijing".to_string()),
            aliyun_moderation_service: std::env::var("ALIYUN_MODERATION_SERVICE")
                .unwrap_or_else(|_| "comment_detection_pro".to_string()),
            aliyun_helper_path: std::env::var("ALIYUN_MODERATION_HELPER")
                .unwrap_or_else(|_| "/opt/firm/moderation/aliyun-text-moderation.mjs".to_string()),
            public_origin,
            secure_cookie,
        })
    }
}

#[derive(Clone)]
struct AppState {
    pool: PgPool,
    config: AppConfig,
    moderator: Arc<dyn Moderator>,
}

pub fn create_app(pool: PgPool, config: AppConfig) -> Router {
    let moderator: Arc<dyn Moderator> = match config.moderation_provider.as_str() {
        "aliyun" => Arc::new(AliyunModerator::new(&config)),
        "local_rules" | "mock" => Arc::new(LocalRulesModerator),
        other => {
            tracing::warn!(
                provider = other,
                "unknown moderation provider, using local rules"
            );
            Arc::new(LocalRulesModerator)
        }
    };

    let state = AppState {
        pool,
        config,
        moderator,
    };

    Router::new()
        .route("/api/healthz", get(healthz))
        .route("/api/ideas", post(create_idea).get(list_latest_ideas))
        .route("/api/ideas/top", get(list_top_ideas))
        .route("/api/ideas/{id}", get(get_idea))
        .route("/api/ideas/{id}/like", post(like_idea))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

#[derive(Debug)]
struct AppError {
    status: StatusCode,
    message: &'static str,
}

impl AppError {
    fn bad_request(message: &'static str) -> Self {
        Self {
            status: StatusCode::BAD_REQUEST,
            message,
        }
    }

    fn not_found(message: &'static str) -> Self {
        Self {
            status: StatusCode::NOT_FOUND,
            message,
        }
    }

    fn rate_limited() -> Self {
        Self {
            status: StatusCode::TOO_MANY_REQUESTS,
            message: "操作过于频繁，请稍后再试",
        }
    }

    fn unavailable() -> Self {
        Self {
            status: StatusCode::SERVICE_UNAVAILABLE,
            message: "审核暂不可用，请稍后再试",
        }
    }

    fn internal() -> Self {
        Self {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            message: "服务暂不可用",
        }
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        json_response(self.status, json!({ "error": self.message }), None, false)
    }
}

impl From<sqlx::Error> for AppError {
    fn from(error: sqlx::Error) -> Self {
        tracing::error!(?error, "database error");
        Self::internal()
    }
}

#[derive(Debug, Deserialize)]
struct CreateIdeaRequest {
    content: String,
}

#[derive(Debug, Deserialize)]
struct LimitQuery {
    limit: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct LatestQuery {
    limit: Option<i64>,
    cursor: Option<String>,
}

#[derive(Debug, Serialize, FromRow)]
struct Idea {
    id: i64,
    content: String,
    like_count: i32,
    status: String,
    created_at: DateTime<Utc>,
    liked: bool,
}

#[derive(Debug, Serialize)]
struct IdeaList {
    items: Vec<Idea>,
    next_cursor: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct CursorPayload {
    created_at: DateTime<Utc>,
    id: i64,
}

#[derive(Clone, Debug)]
struct Identity {
    anon_id: String,
    anon_hash: String,
    ip_hash: String,
    ua_hash: String,
    set_cookie: bool,
}

#[derive(Clone, Debug)]
enum ModerationDecision {
    Pass,
    Reject,
}

#[derive(Clone, Debug)]
struct ModerationResult {
    decision: ModerationDecision,
    labels: Vec<String>,
    request_id: Option<String>,
}

#[async_trait]
trait Moderator: Send + Sync {
    async fn moderate(&self, content: &str) -> anyhow::Result<ModerationResult>;
}

struct LocalRulesModerator;

#[async_trait]
impl Moderator for LocalRulesModerator {
    async fn moderate(&self, content: &str) -> anyhow::Result<ModerationResult> {
        let labels = blocked_labels(content);
        let decision = if labels.is_empty() {
            ModerationDecision::Pass
        } else {
            ModerationDecision::Reject
        };
        Ok(ModerationResult {
            decision,
            labels,
            request_id: Some("mock".to_string()),
        })
    }
}

struct AliyunModerator {
    access_key_id: Option<String>,
    access_key_secret: Option<String>,
    region_id: String,
    service: String,
    helper_path: String,
}

impl AliyunModerator {
    fn new(config: &AppConfig) -> Self {
        Self {
            access_key_id: config.aliyun_access_key_id.clone(),
            access_key_secret: config.aliyun_access_key_secret.clone(),
            region_id: config.aliyun_region_id.clone(),
            service: config.aliyun_moderation_service.clone(),
            helper_path: config.aliyun_helper_path.clone(),
        }
    }
}

#[async_trait]
impl Moderator for AliyunModerator {
    async fn moderate(&self, content: &str) -> anyhow::Result<ModerationResult> {
        let access_key_id = self
            .access_key_id
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("missing ALIYUN_ACCESS_KEY_ID"))?;
        let access_key_secret = self
            .access_key_secret
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("missing ALIYUN_ACCESS_KEY_SECRET"))?;

        let output = tokio::process::Command::new("node")
            .arg(&self.helper_path)
            .env("ALIBABA_CLOUD_ACCESS_KEY_ID", access_key_id)
            .env("ALIBABA_CLOUD_ACCESS_KEY_SECRET", access_key_secret)
            .env("ALIYUN_REGION_ID", &self.region_id)
            .env("ALIYUN_MODERATION_SERVICE", &self.service)
            .arg(content)
            .output()
            .await?;
        if !output.status.success() {
            anyhow::bail!(
                "aliyun moderation helper failed: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }

        let value: Value = serde_json::from_slice(&output.stdout)?;
        let decision_text = value
            .get("decision")
            .and_then(Value::as_str)
            .or_else(|| value.get("suggestion").and_then(Value::as_str))
            .unwrap_or("reject");
        let labels = value
            .get("labels")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let request_id = value
            .get("request_id")
            .or_else(|| value.get("requestId"))
            .and_then(Value::as_str)
            .map(str::to_string);
        let decision = match decision_text {
            "pass" | "Pass" | "PASS" | "accept" | "normal" => ModerationDecision::Pass,
            _ => ModerationDecision::Reject,
        };

        Ok(ModerationResult {
            decision,
            labels,
            request_id,
        })
    }
}

async fn healthz(State(state): State<AppState>) -> Result<Response, AppError> {
    sqlx::query_scalar::<_, i32>("SELECT 1")
        .fetch_one(&state.pool)
        .await?;
    Ok(json_response(
        StatusCode::OK,
        json!({
            "status": "ok",
            "database": "postgresql",
            "version": env!("CARGO_PKG_VERSION")
        }),
        None,
        false,
    ))
}

async fn create_idea(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<CreateIdeaRequest>,
) -> Result<Response, AppError> {
    let identity = get_or_create_identity(&headers, &state.config);
    check_rate_limit(&state.pool, "publish", &identity, 5, "10 minutes").await?;
    record_rate_event(&state.pool, "publish", &identity).await?;

    let content = normalize_content(&payload.content)?;
    let local_labels = blocked_labels(&content);
    if !local_labels.is_empty() {
        log_moderation(
            &state.pool,
            &state.config.hash_secret,
            &content,
            "reject",
            local_labels,
            Some("local".to_string()),
        )
        .await?;
        return Err(AppError::bad_request("内容不符合发布规范"));
    }

    let moderation = state.moderator.moderate(&content).await.map_err(|error| {
        tracing::warn!(?error, "moderation provider unavailable");
        AppError::unavailable()
    })?;

    match moderation.decision {
        ModerationDecision::Pass => {
            log_moderation(
                &state.pool,
                &state.config.hash_secret,
                &content,
                "pass",
                moderation.labels,
                moderation.request_id,
            )
            .await?;
        }
        ModerationDecision::Reject => {
            log_moderation(
                &state.pool,
                &state.config.hash_secret,
                &content,
                "reject",
                moderation.labels,
                moderation.request_id,
            )
            .await?;
            return Err(AppError::bad_request("内容不符合发布规范"));
        }
    }

    let idea = sqlx::query_as::<_, Idea>(
        r#"
        INSERT INTO ideas (content, status)
        VALUES ($1, 'published')
        RETURNING id, content, like_count, status, created_at, false AS liked
        "#,
    )
    .bind(&content)
    .fetch_one(&state.pool)
    .await?;

    Ok(json_response(
        StatusCode::CREATED,
        json!(idea),
        cookie_to_set(&identity),
        state.config.secure_cookie,
    ))
}

async fn list_top_ideas(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<LimitQuery>,
) -> Result<Response, AppError> {
    let identity = get_or_create_identity(&headers, &state.config);
    let limit = query.limit.unwrap_or(20).clamp(1, 20);
    let items = sqlx::query_as::<_, Idea>(
        r#"
        SELECT
            i.id,
            i.content,
            i.like_count,
            i.status,
            i.created_at,
            EXISTS (
                SELECT 1 FROM likes l
                WHERE l.idea_id = i.id AND l.anon_hash = $2
            ) AS liked
        FROM ideas i
        WHERE i.status = 'published'
        ORDER BY i.like_count DESC, i.created_at DESC, i.id DESC
        LIMIT $1
        "#,
    )
    .bind(limit)
    .bind(&identity.anon_hash)
    .fetch_all(&state.pool)
    .await?;

    Ok(json_response(
        StatusCode::OK,
        json!({ "items": items }),
        cookie_to_set(&identity),
        state.config.secure_cookie,
    ))
}

async fn list_latest_ideas(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<LatestQuery>,
) -> Result<Response, AppError> {
    let identity = get_or_create_identity(&headers, &state.config);
    let limit = query.limit.unwrap_or(20).clamp(1, 50);
    let fetch_limit = limit + 1;

    let mut items = if let Some(cursor) = query.cursor {
        let cursor = decode_cursor(&cursor)?;
        sqlx::query_as::<_, Idea>(
            r#"
            SELECT
                i.id,
                i.content,
                i.like_count,
                i.status,
                i.created_at,
                EXISTS (
                    SELECT 1 FROM likes l
                    WHERE l.idea_id = i.id AND l.anon_hash = $4
                ) AS liked
            FROM ideas i
            WHERE i.status = 'published'
                AND (i.created_at < $1 OR (i.created_at = $1 AND i.id < $2))
            ORDER BY i.created_at DESC, i.id DESC
            LIMIT $3
            "#,
        )
        .bind(cursor.created_at)
        .bind(cursor.id)
        .bind(fetch_limit)
        .bind(&identity.anon_hash)
        .fetch_all(&state.pool)
        .await?
    } else {
        sqlx::query_as::<_, Idea>(
            r#"
            SELECT
                i.id,
                i.content,
                i.like_count,
                i.status,
                i.created_at,
                EXISTS (
                    SELECT 1 FROM likes l
                    WHERE l.idea_id = i.id AND l.anon_hash = $2
                ) AS liked
            FROM ideas i
            WHERE i.status = 'published'
            ORDER BY i.created_at DESC, i.id DESC
            LIMIT $1
            "#,
        )
        .bind(fetch_limit)
        .bind(&identity.anon_hash)
        .fetch_all(&state.pool)
        .await?
    };

    let next_cursor = if items.len() > limit as usize {
        let extra = items.pop().expect("extra item");
        Some(encode_cursor(extra.created_at, extra.id)?)
    } else {
        None
    };

    Ok(json_response(
        StatusCode::OK,
        json!(IdeaList { items, next_cursor }),
        cookie_to_set(&identity),
        state.config.secure_cookie,
    ))
}

async fn get_idea(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> Result<Response, AppError> {
    let identity = get_or_create_identity(&headers, &state.config);
    let idea = sqlx::query_as::<_, Idea>(
        r#"
        SELECT
            i.id,
            i.content,
            i.like_count,
            i.status,
            i.created_at,
            EXISTS (
                SELECT 1 FROM likes l
                WHERE l.idea_id = i.id AND l.anon_hash = $2
            ) AS liked
        FROM ideas i
        WHERE i.id = $1 AND i.status = 'published'
        "#,
    )
    .bind(id)
    .bind(&identity.anon_hash)
    .fetch_optional(&state.pool)
    .await?;

    let Some(idea) = idea else {
        return Err(AppError::not_found("想法不存在"));
    };

    Ok(json_response(
        StatusCode::OK,
        json!(idea),
        cookie_to_set(&identity),
        state.config.secure_cookie,
    ))
}

async fn like_idea(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> Result<Response, AppError> {
    let identity = get_or_create_identity(&headers, &state.config);
    check_rate_limit(&state.pool, "like", &identity, 60, "1 minute").await?;
    record_rate_event(&state.pool, "like", &identity).await?;

    let mut tx = state.pool.begin().await?;
    let exists: Option<i64> =
        sqlx::query_scalar("SELECT id FROM ideas WHERE id = $1 AND status = 'published'")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
    if exists.is_none() {
        return Err(AppError::not_found("想法不存在"));
    }

    let inserted: Option<i64> = sqlx::query_scalar(
        r#"
        INSERT INTO likes (idea_id, anon_hash, ip_hash, ua_hash)
        VALUES ($1, $2, $3, $4)
        ON CONFLICT (idea_id, anon_hash) DO NOTHING
        RETURNING id
        "#,
    )
    .bind(id)
    .bind(&identity.anon_hash)
    .bind(&identity.ip_hash)
    .bind(&identity.ua_hash)
    .fetch_optional(&mut *tx)
    .await?;

    if inserted.is_some() {
        sqlx::query(
            "UPDATE ideas SET like_count = like_count + 1, updated_at = now() WHERE id = $1",
        )
        .bind(id)
        .execute(&mut *tx)
        .await?;
    }

    let like_count: i32 = sqlx::query_scalar("SELECT like_count FROM ideas WHERE id = $1")
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;

    Ok(json_response(
        StatusCode::OK,
        json!({ "id": id, "like_count": like_count, "liked": true }),
        cookie_to_set(&identity),
        state.config.secure_cookie,
    ))
}

fn normalize_content(raw: &str) -> Result<String, AppError> {
    let content = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let len = content.chars().count();
    if len < MIN_CONTENT_CHARS {
        return Err(AppError::bad_request("想法至少需要 5 个字"));
    }
    if len > MAX_CONTENT_CHARS {
        return Err(AppError::bad_request("想法不能超过 500 个字"));
    }
    Ok(content)
}

fn blocked_labels(content: &str) -> Vec<String> {
    let lowered = content.to_lowercase();
    let rules = [
        ("辱骂", ["傻逼", "操你", "去死", "废物"].as_slice()),
        (
            "黄赌毒",
            ["赌博", "下注", "毒品", "吸毒", "色情", "卖淫"].as_slice(),
        ),
        ("违法广告", ["贷款秒批", "代开发票", "刷单"].as_slice()),
        ("涉政违规", ["辱华", "分裂国家", "颠覆国家"].as_slice()),
        ("暴恐", ["炸药", "恐怖袭击"].as_slice()),
    ];

    let mut labels = Vec::new();
    for (label, words) in rules {
        if words.iter().any(|word| lowered.contains(word)) {
            labels.push(label.to_string());
        }
    }
    labels
}

async fn check_rate_limit(
    pool: &PgPool,
    action: &str,
    identity: &Identity,
    limit: i64,
    window: &str,
) -> Result<(), AppError> {
    let sql = format!(
        "SELECT COUNT(*) FROM rate_events WHERE action = $1 AND (anon_hash = $2 OR ip_hash = $3) AND created_at > now() - interval '{}'",
        window.replace('\'', "")
    );
    let count: i64 = sqlx::query_scalar(&sql)
        .bind(action)
        .bind(&identity.anon_hash)
        .bind(&identity.ip_hash)
        .fetch_one(pool)
        .await?;
    if count >= limit {
        return Err(AppError::rate_limited());
    }
    Ok(())
}

async fn record_rate_event(
    pool: &PgPool,
    action: &str,
    identity: &Identity,
) -> Result<(), AppError> {
    sqlx::query("INSERT INTO rate_events (action, anon_hash, ip_hash) VALUES ($1, $2, $3)")
        .bind(action)
        .bind(&identity.anon_hash)
        .bind(&identity.ip_hash)
        .execute(pool)
        .await?;
    Ok(())
}

async fn log_moderation(
    pool: &PgPool,
    hash_secret: &str,
    content: &str,
    decision: &str,
    labels: Vec<String>,
    request_id: Option<String>,
) -> Result<(), AppError> {
    sqlx::query(
        r#"
        INSERT INTO moderation_logs (content_hash, decision, labels, provider_request_id)
        VALUES ($1, $2, $3, $4)
        "#,
    )
    .bind(stable_hash(hash_secret, content))
    .bind(decision)
    .bind(serde_json::to_value(labels).map_err(|_| AppError::internal())?)
    .bind(request_id)
    .execute(pool)
    .await?;
    Ok(())
}

fn get_or_create_identity(headers: &HeaderMap, config: &AppConfig) -> Identity {
    let anon_id = read_cookie(headers, ANON_COOKIE).unwrap_or_else(|| Uuid::new_v4().to_string());
    let set_cookie = read_cookie(headers, ANON_COOKIE).is_none();
    let ip = headers
        .get("x-forwarded-for")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(',').next())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("127.0.0.1");
    let ua = headers
        .get(header::USER_AGENT)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("unknown");

    Identity {
        anon_hash: stable_hash(&config.hash_secret, &anon_id),
        ip_hash: stable_hash(&config.hash_secret, ip),
        ua_hash: stable_hash(&config.hash_secret, ua),
        anon_id,
        set_cookie,
    }
}

fn read_cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    let cookie = headers.get(header::COOKIE)?.to_str().ok()?;
    cookie.split(';').find_map(|part| {
        let mut parts = part.trim().splitn(2, '=');
        let key = parts.next()?.trim();
        let value = parts.next()?.trim();
        (key == name && !value.is_empty()).then(|| value.to_string())
    })
}

fn cookie_to_set(identity: &Identity) -> Option<String> {
    identity.set_cookie.then(|| identity.anon_id.clone())
}

fn stable_hash(secret: &str, value: &str) -> String {
    let mut mac = HmacSha256::new_from_slice(secret.as_bytes()).expect("hmac accepts any key size");
    mac.update(value.as_bytes());
    STANDARD_NO_PAD.encode(mac.finalize().into_bytes())
}

fn json_response(
    status: StatusCode,
    value: Value,
    cookie: Option<String>,
    secure: bool,
) -> Response {
    let mut response = (status, Json(value)).into_response();
    if let Some(cookie) = cookie {
        let secure_suffix = if secure { "; Secure" } else { "" };
        let header_value = format!(
            "{ANON_COOKIE}={cookie}; Path=/; Max-Age=31536000; HttpOnly; SameSite=Lax{secure_suffix}"
        );
        response.headers_mut().insert(
            header::SET_COOKIE,
            HeaderValue::from_str(&header_value).expect("valid set-cookie"),
        );
    }
    response
}

fn encode_cursor(created_at: DateTime<Utc>, id: i64) -> Result<String, AppError> {
    let payload = CursorPayload { created_at, id };
    let bytes = serde_json::to_vec(&payload).map_err(|_| AppError::internal())?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

fn decode_cursor(cursor: &str) -> Result<CursorPayload, AppError> {
    let bytes = URL_SAFE_NO_PAD
        .decode(cursor.as_bytes())
        .map_err(|_| AppError::bad_request("分页游标无效"))?;
    serde_json::from_slice(&bytes).map_err(|_| AppError::bad_request("分页游标无效"))
}

#[allow(dead_code)]
async fn _tx_marker(_: &mut Transaction<'_, Postgres>) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_content_trims_whitespace_and_rejects_short_input() {
        assert_eq!(
            normalize_content("  每天  完成 一个 小目标  ").expect("valid content"),
            "每天 完成 一个 小目标"
        );
        assert!(normalize_content("想法").is_err());
    }

    #[test]
    fn blocked_labels_detects_policy_keywords() {
        let labels = blocked_labels("这是赌博广告，联系我下注。");
        assert!(labels.contains(&"黄赌毒".to_string()));
    }

    #[test]
    fn cursor_round_trip_preserves_created_at_and_id() {
        let created_at = DateTime::parse_from_rfc3339("2026-06-13T12:00:00Z")
            .expect("date")
            .with_timezone(&Utc);
        let encoded = encode_cursor(created_at, 42).expect("encode cursor");
        let decoded = decode_cursor(&encoded).expect("decode cursor");
        assert_eq!(decoded.created_at, created_at);
        assert_eq!(decoded.id, 42);
    }
}
