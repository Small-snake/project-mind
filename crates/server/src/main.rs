mod auth;
mod chat;
mod chat_settings;
mod documents;
mod embedding;
mod indexer;
mod knowledge;
mod projects;
mod search;
mod team;

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{delete, get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{PgPool, Postgres, Transaction};
use tower_http::{services::ServeDir, set_header::SetResponseHeaderLayer};
use uuid::Uuid;

type Tx = Transaction<'static, Postgres>;
type Api = Result<Json<Value>, Error>;
#[derive(Debug)]
struct Error(StatusCode, &'static str);
const DENIED: Error = Error(StatusCode::FORBIDDEN, "无此操作权限");
const MISSING: Error = Error(StatusCode::NOT_FOUND, "未找到对应内容");
const LOGIN: Error = Error(StatusCode::UNAUTHORIZED, "登录信息无效或已过期");
const INTERNAL: Error = Error(StatusCode::INTERNAL_SERVER_ERROR, "服务暂时不可用");
fn bad(msg: &'static str) -> Error {
    Error(StatusCode::BAD_REQUEST, msg)
}
fn label(s: &str) -> Result<&str, Error> {
    let val = s.trim();
    if val.is_empty() || val.chars().count() > 160 || val.chars().any(char::is_control) {
        return Err(bad("名称需为 1 至 160 个可见字符"));
    }
    Ok(val)
}
impl From<sqlx::Error> for Error {
    fn from(e: sqlx::Error) -> Self {
        match &e {
            sqlx::Error::RowNotFound => MISSING,
            sqlx::Error::Database(d) if d.is_unique_violation() => {
                Error(StatusCode::CONFLICT, "已存在同名条目或生效规则，请提交变更")
            }
            sqlx::Error::Database(d) if d.is_foreign_key_violation() => bad("关联数据不可用"),
            _ => {
                eprintln!(
                    "database operation failed ({:?})",
                    e.as_database_error().and_then(|d| d.code())
                );
                INTERNAL
            }
        }
    }
}
impl IntoResponse for Error {
    fn into_response(self) -> Response {
        (self.0, Json(json!({"error":self.1}))).into_response()
    }
}
fn routes(pool: PgPool, model: embedding::Provider) -> Router {
    let scoped = Router::new()
        .route(
            "/members",
            get(projects::members).post(projects::change_member),
        )
        .route("/tokens", get(projects::tokens).post(projects::issue))
        .route("/tokens/{id}", delete(projects::revoke))
        .route("/audit", get(team::project_log))
        .route("/categories", get(documents::categories))
        .route("/conflicts", get(documents::conflicts))
        .route("/records/{id}/category", post(documents::classify))
        .route(
            "/import",
            post(documents::import).layer(axum::extract::DefaultBodyLimit::max(8 * 1024 * 1024)),
        )
        .route("/records", post(knowledge::record))
        .route("/records/{id}", get(knowledge::source))
        .route("/search", get(search::search))
        .route("/ask", post(chat::ask))
        .route(
            "/versions",
            get(knowledge::history).post(knowledge::propose),
        )
        .route("/versions/{id}/decision", post(knowledge::decide));
    let api = Router::new()
        .route(
            "/settings/chat",
            get(chat_settings::get).post(chat_settings::save),
        )
        .route("/settings/chat/models", post(chat_settings::models))
        .route("/status", get(auth::status))
        .route("/setup", post(auth::setup))
        .route("/login", post(auth::login))
        .route("/logout", post(auth::logout))
        .route("/users", get(team::accounts).post(auth::create_user))
        .route("/users/{id}", post(team::change))
        .route("/audit", get(team::account_log))
        .route("/settings/chat/test", post(chat_settings::test))
        .route("/me", get(projects::me))
        .route("/projects", post(projects::create))
        .nest("/projects/{pid}", scoped)
        .fallback(|| async { MISSING })
        .layer(SetResponseHeaderLayer::overriding(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ));
    Router::new().nest("/api",api)
        .fallback_service(ServeDir::new(std::env::var("WEB_ROOT").unwrap_or_else(|_|"/web".into())))
        .layer(SetResponseHeaderLayer::overriding(header::CONTENT_SECURITY_POLICY,HeaderValue::from_static("default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; frame-ancestors 'none'; base-uri 'none'; object-src 'none'")))
        .layer(axum::Extension(chat_settings::Provider::configure()))
        .layer(axum::Extension(model)).with_state(pool)
}
#[tokio::main]
async fn main() {
    let url = std::env::var("DATABASE_URL").expect("missing DATABASE_URL");
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(12)
        .connect(&url)
        .await
        .expect("database unavailable");
    let valid:bool=sqlx::query_scalar("SELECT current_user='pmind_app' AND NOT rolsuper AND NOT rolbypassrls AND row_security_active('records') FROM pg_roles WHERE rolname=current_user")
        .fetch_one(&pool).await.expect("schema unavailable");
    assert!(valid, "runtime must use restricted role with RLS");
    sqlx::query("SELECT disabled,category FROM users,records,account_audit LIMIT 0")
        .execute(&pool)
        .await
        .expect("Run sh scripts/upgrade-team.sh before upgrading an existing database");
    let model = embedding::Embedder::configure();
    if let Some(m) = &model {
        let ready:bool=sqlx::query_scalar("SELECT CASE WHEN to_regclass('search_items') IS NULL THEN false ELSE row_security_active('search_items'::text) END").fetch_one(&pool).await.unwrap_or(false);
        assert!(
            ready,
            "Apply migrations/003-semantic.sql using scripts/upgrade-search.sh first"
        );
        tokio::spawn(indexer::run(pool.clone(), m.clone()));
    }
    let listener = tokio::net::TcpListener::bind("0.0.0.0:8080").await.unwrap();
    axum::serve(listener, routes(pool, model)).await.unwrap();
}
