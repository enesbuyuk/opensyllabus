use axum::{
    extract::{Query, State},
    response::Response,
    Extension,
};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use super::{json, ApiJson};
use crate::{
    auth::AdminUser,
    errors::{AppError, AppResult},
    middleware::ClientIp,
    models::misc::{AuditLog, PlatformSettings, PlatformSettingsInput},
    services::{audit, settings, storage},
    util::{is_valid_email, is_valid_timezone, parse_opt_ts, Validator},
    AppState,
};

#[derive(Serialize, ToSchema)]
pub struct PublicSettings {
    #[serde(flatten)]
    pub settings: PlatformSettings,
    pub supported_file_types: Vec<&'static str>,
    pub max_upload_mb: u64,
}

#[utoipa::path(get, path = "/api/v1/settings", tag = "settings", responses((status = 200, body = PublicSettings)))]
pub async fn get(State(state): State<AppState>) -> AppResult<Response> {
    let s = state.settings.read().map_err(|_| AppError::Internal(anyhow::anyhow!("settings lock poisoned")))?.clone();
    Ok(json(PublicSettings {
        settings: s,
        supported_file_types: storage::supported_extensions(),
        max_upload_mb: state.config.max_upload_mb,
    }))
}

#[utoipa::path(patch, path = "/api/v1/settings", tag = "settings", request_body = PlatformSettingsInput, responses((status = 200, body = PlatformSettings)))]
pub async fn update(
    State(state): State<AppState>,
    Extension(ip): Extension<ClientIp>,
    admin: AdminUser,
    ApiJson(req): ApiJson<PlatformSettingsInput>,
) -> AppResult<Response> {
    let current = state.settings.read().map_err(|_| AppError::Internal(anyhow::anyhow!("settings lock poisoned")))?.clone();
    let next = PlatformSettings {
        platform_name: req.platform_name.map(|s| s.trim().to_string()).unwrap_or(current.platform_name),
        default_timezone: req.default_timezone.unwrap_or(current.default_timezone),
        support_email: req.support_email.map(|s| s.trim().to_string()).unwrap_or(current.support_email),
    };
    Validator::new()
        .len(&next.platform_name, "platform_name", 1, 80)
        .check(is_valid_timezone(&next.default_timezone), "default_timezone", "Unknown timezone")
        .check(next.support_email.is_empty() || is_valid_email(&next.support_email), "support_email", "Enter a valid email address")
        .finish()?;
    settings::save(&state.pool, &next).await.map_err(AppError::Internal)?;
    if let Ok(mut s) = state.settings.write() {
        *s = next.clone();
    }
    audit::log(
        &state.pool,
        Some(&admin.id),
        "settings.update",
        "settings",
        None,
        serde_json::to_value(&next).unwrap_or_default(),
        ip.0.as_deref(),
    )
    .await;
    Ok(json(next))
}

#[derive(Deserialize, IntoParams)]
pub struct AuditQuery {
    /// Page size (1-500, default 100).
    pub limit: Option<i64>,
    /// Action prefix, for example `attendance` or `auth.login`.
    pub action: Option<String>,
    /// Only entries older than this timestamp (the `created_at` of the last entry of the previous page).
    pub before: Option<String>,
}

#[utoipa::path(get, path = "/api/v1/audit-logs", tag = "settings", params(AuditQuery), responses((status = 200, body = [AuditLog])))]
pub async fn audit_logs(State(state): State<AppState>, _admin: AdminUser, Query(q): Query<AuditQuery>) -> AppResult<Response> {
    let rows: Vec<AuditLog> = sqlx::query_as(
        "SELECT a.id, a.actor_id, u.name AS actor_name, a.action, a.entity_type, a.entity_id, a.details, a.ip_address, a.created_at
         FROM audit_logs a LEFT JOIN users u ON u.id = a.actor_id
         WHERE (?1 IS NULL OR a.action LIKE ?1 || '%') AND (?2 IS NULL OR a.created_at < ?2)
         ORDER BY a.created_at DESC LIMIT ?3",
    )
    .bind(q.action.as_deref().filter(|a| !a.is_empty()))
    .bind(q.before.as_deref().filter(|b| !b.is_empty()))
    .bind(q.limit.unwrap_or(100).clamp(1, 500))
    .fetch_all(&state.pool)
    .await?;
    Ok(json(rows))
}

#[derive(Deserialize, IntoParams)]
pub struct AuditSearchQuery {
    /// 1-based page number (default 1).
    pub page: Option<i64>,
    /// Entries per page (1-500, default 50).
    pub per_page: Option<i64>,
    /// Action prefix, for example `attendance` or `auth.login`.
    pub action: Option<String>,
    /// Only entries by this user.
    pub actor_id: Option<String>,
    /// Inclusive range start (ISO-8601).
    pub from: Option<String>,
    /// Exclusive range end (ISO-8601).
    pub to: Option<String>,
    /// Free text matched against the actor name and email, action, details and IP address.
    pub q: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct AuditLogPage {
    pub items: Vec<AuditLog>,
    /// Number of entries matching the filters.
    pub total: i64,
    pub page: i64,
    pub per_page: i64,
}

const AUDIT_FILTER: &str = "FROM audit_logs a LEFT JOIN users u ON u.id = a.actor_id
     WHERE (?1 IS NULL OR a.action LIKE ?1 || '%') AND (?2 IS NULL OR a.actor_id = ?2)
       AND (?3 IS NULL OR a.created_at >= ?3) AND (?4 IS NULL OR a.created_at < ?4)
       AND (?5 IS NULL OR a.action LIKE ?5 ESCAPE '\\' OR a.details LIKE ?5 ESCAPE '\\' OR a.ip_address LIKE ?5 ESCAPE '\\'
            OR u.name LIKE ?5 ESCAPE '\\' OR u.email LIKE ?5 ESCAPE '\\')";

/// Filtered, paged audit log for the activity log page.
#[utoipa::path(get, path = "/api/v1/audit-logs/search", tag = "settings", params(AuditSearchQuery), responses((status = 200, body = AuditLogPage)))]
pub async fn search_audit_logs(State(state): State<AppState>, _admin: AdminUser, Query(q): Query<AuditSearchQuery>) -> AppResult<Response> {
    let nonempty = |v: &Option<String>| v.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    let from = parse_opt_ts("from", q.from.as_deref())?;
    let to = parse_opt_ts("to", q.to.as_deref())?;
    if let (Some(f), Some(t)) = (&from, &to) {
        if f >= t {
            return Err(AppError::field("to", "The end must be after the start"));
        }
    }
    let action = nonempty(&q.action);
    let actor = nonempty(&q.actor_id);
    let text = nonempty(&q.q).map(|t| format!("%{}%", t.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")));
    let per_page = q.per_page.unwrap_or(50).clamp(1, 500);
    let page = q.page.unwrap_or(1).max(1);
    let total: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) {AUDIT_FILTER}"))
        .bind(&action)
        .bind(&actor)
        .bind(&from)
        .bind(&to)
        .bind(&text)
        .fetch_one(&state.pool)
        .await?;
    let items: Vec<AuditLog> = sqlx::query_as(&format!(
        "SELECT a.id, a.actor_id, u.name AS actor_name, a.action, a.entity_type, a.entity_id, a.details, a.ip_address, a.created_at
         {AUDIT_FILTER} ORDER BY a.created_at DESC, a.id DESC LIMIT ?6 OFFSET ?7"
    ))
    .bind(&action)
    .bind(&actor)
    .bind(&from)
    .bind(&to)
    .bind(&text)
    .bind(per_page)
    .bind((page - 1) * per_page)
    .fetch_all(&state.pool)
    .await?;
    Ok(json(AuditLogPage { items, total, page, per_page }))
}

#[derive(Serialize, sqlx::FromRow, ToSchema)]
pub struct AuditActor {
    pub id: String,
    pub name: String,
    pub email: String,
    pub role: String,
    /// Number of log entries by this user.
    pub entries: i64,
}

/// Users that appear in the audit log, for the activity log's user filter.
#[utoipa::path(get, path = "/api/v1/audit-logs/actors", tag = "settings", responses((status = 200, body = [AuditActor])))]
pub async fn audit_actors(State(state): State<AppState>, _admin: AdminUser) -> AppResult<Response> {
    let rows: Vec<AuditActor> = sqlx::query_as(
        "SELECT u.id, u.name, u.email, u.role, COUNT(*) AS entries FROM audit_logs a JOIN users u ON u.id = a.actor_id
         GROUP BY u.id ORDER BY u.name COLLATE NOCASE",
    )
    .fetch_all(&state.pool)
    .await?;
    Ok(json(rows))
}
