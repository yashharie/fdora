use argon2::{
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use axum::{
    extract::{Path, Query, State},
    http::{header::AUTHORIZATION, HeaderMap, StatusCode},
    routing::{get, patch, post},
    Json, Router,
};
use rand::{distributions::Alphanumeric, Rng};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::{postgres::PgPoolOptions, FromRow, PgPool};
use std::{env, io::Read, net::SocketAddr, time::Duration};
use tower_http::trace::TraceLayer;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};
use uuid::Uuid;

mod email;

#[derive(Clone)]
struct AppState {
    db: PgPool,
}


#[derive(Serialize, FromRow)]
struct RestaurantSettings {
    restaurant_name: String,
    address: String,
    phone: String,
    email: String,
    receipt_footer: String,
    updated_at: String,
}

#[derive(Deserialize)]
struct UpdateRestaurantSettings {
    restaurant_name: String,
    address: String,
    phone: String,
    email: String,
    receipt_footer: String,
}

#[derive(Serialize)]
struct SystemDiagnostics {
    database_name: String,
    server_version: String,
    schema_version: i64,
    api_host: String,
    pg_dump_available: bool,
    pg_restore_available: bool,
}

#[derive(Serialize)]
struct BackupCreated {
    filename: String,
    path: String,
    size_bytes: u64,
    sha256: String,
    created_at_epoch: u64,
}

#[derive(Serialize)]
struct HealthResponse {
    status: &'static str,
    service: &'static str,
}

#[derive(Serialize)]
struct ReadinessResponse {
    status: &'static str,
    database: &'static str,
}

#[derive(Serialize, FromRow)]
struct CategoryResponse {
    id: Uuid,
    name: String,
    sort_order: i32,
}

#[derive(Serialize, FromRow)]
struct ProductResponse {
    id: Uuid,
    category_id: Option<Uuid>,
    category_name: Option<String>,
    name: String,
    description: Option<String>,
    current_price: String,
    is_available: bool,
}

#[derive(Serialize, FromRow)]
struct DiningTableResponse {
    id: Uuid,
    table_number: String,
    capacity: i16,
    is_occupied: bool,
}

#[derive(Serialize, FromRow)]
struct AdminOverviewResponse {
    total_users: i64,
    active_users: i64,
    disabled_users: i64,
    owner_count: i64,
    cashier_count: i64,
    waiter_count: i64,
    installation_id: Uuid,
    registry_enabled: bool,
    registered_at: Option<String>,
}

#[derive(Serialize, FromRow)]
struct AdminUserResponse {
    id: Uuid,
    display_name: String,
    username: String,
    role: String,
    is_active: bool,
    created_at: String,
    last_login_at: Option<String>,
}

#[derive(Deserialize)]
struct CreateStaffRequest {
    display_name: String,
    username: String,
    role: String,
}

#[derive(Serialize)]
struct CreatedStaffResponse {
    id: Uuid,
    display_name: String,
    username: String,
    role: String,
    temporary_password: String,
    must_change_password: bool,
    message: &'static str,
}

#[derive(Deserialize)]
struct UpdateStaffRequest {
    display_name: Option<String>,
    role: Option<String>,
    is_active: Option<bool>,
}

#[derive(Serialize)]
struct StaffMutationResponse {
    message: &'static str,
}

#[derive(Serialize, FromRow)]
struct AdminAuditLogResponse {
    id: i64,
    actor_name: Option<String>,
    action: String,
    entity_type: String,
    entity_id: Option<Uuid>,
    details: String,
    created_at: String,
}

#[derive(Serialize)]
struct SetupStatus {
    initialized: bool,
}

#[derive(Serialize)]
struct InitialCredentials {
    message: &'static str,
    username: String,
    temporary_password: String,
    recovery_key: String,
    recovery_email: String,
    warning: &'static str,
}

#[derive(Deserialize)]
struct InitializeRequest {
    recovery_email: String,
}

#[derive(Deserialize)]
struct LoginRequest {
    username: String,
    password: String,
}

#[derive(Serialize)]
struct LoginResponse {
    access_token: String,
    token_type: &'static str,
    expires_in_seconds: i64,
    must_change_password: bool,
    user: LoginUser,
}

#[derive(Serialize)]
struct LoginUser {
    id: Uuid,
    display_name: String,
    username: String,
    role: String,
}

#[derive(Deserialize)]
struct ChangePasswordRequest {
    current_password: String,
    new_password: String,
}

#[derive(Deserialize)]
struct RecoveryRequest {
    username: String,
    recovery_key: String,
    new_password: String,
}

#[derive(Serialize)]
struct MessageResponse {
    message: &'static str,
}

#[derive(FromRow)]
struct AuthUser {
    id: Uuid,
    display_name: String,
    username: String,
    role: String,
    password_hash: String,
    must_change_password: bool,
}

async fn live() -> Json<HealthResponse> {
    Json(HealthResponse { status: "ok", service: "fdora-api" })
}

async fn ready(State(state): State<AppState>) -> Result<Json<ReadinessResponse>, StatusCode> {
    sqlx::query("SELECT 1")
        .execute(&state.db)
        .await
        .map_err(|error| {
            tracing::error!(?error, "database readiness check failed");
            StatusCode::SERVICE_UNAVAILABLE
        })?;
    Ok(Json(ReadinessResponse { status: "ready", database: "connected" }))
}

fn hash_secret(value: &str) -> String {
    let digest = Sha256::digest(value.as_bytes());
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn hash_password(password: &str) -> Result<String, StatusCode> {
    let salt = SaltString::generate(&mut rand::thread_rng());
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(|error| {
            tracing::error!(?error, "password hashing failed");
            StatusCode::INTERNAL_SERVER_ERROR
        })
}

fn verify_password(password: &str, encoded_hash: &str) -> bool {
    let Ok(parsed_hash) = PasswordHash::new(encoded_hash) else { return false };
    Argon2::default().verify_password(password.as_bytes(), &parsed_hash).is_ok()
}

fn random_secret(length: usize) -> String {
    rand::thread_rng()
        .sample_iter(&Alphanumeric)
        .take(length)
        .map(char::from)
        .collect()
}

async fn setup_status(State(state): State<AppState>) -> Result<Json<SetupStatus>, StatusCode> {
    let owner_exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM users WHERE role = 'owner')",
    )
    .fetch_one(&state.db)
    .await
    .map_err(|error| {
        tracing::error!(?error, "failed to read setup status");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    Ok(Json(SetupStatus { initialized: owner_exists }))
}

async fn initialize(
    State(state): State<AppState>,
    Json(request): Json<InitializeRequest>,
) -> Result<(StatusCode, Json<InitialCredentials>), StatusCode> {
    let email = request.recovery_email.trim().to_lowercase();
    if email.len() > 254 || !email.contains('@') || email.chars().any(char::is_whitespace) {
        return Err(StatusCode::BAD_REQUEST);
    }

    let mut tx = state.db.begin().await.map_err(|error| {
        tracing::error!(?error, "failed to begin initial setup");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    // Serializes concurrent first-run requests so only one owner can be initialized.
    sqlx::query("LOCK TABLE users IN EXCLUSIVE MODE")
        .execute(&mut *tx)
        .await
        .map_err(|error| {
            tracing::error!(?error, "failed to lock users during setup");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;

    let owner_exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM users WHERE role = 'owner')",
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(|error| {
        tracing::error!(?error, "failed to check initial owner");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    if owner_exists {
        return Err(StatusCode::CONFLICT);
    }

    let username = "owner".to_string();
    let temporary_password = random_secret(20);
    let recovery_key = format!("FDORA-{}", random_secret(40));
    let password_hash = hash_password(&temporary_password)?;
    let recovery_key_hash = hash_secret(&recovery_key);

    sqlx::query(
        "INSERT INTO users (display_name, username, password_hash, role, recovery_email, recovery_key_hash, must_change_password) \
         VALUES ('Restaurant Owner', $1, $2, 'owner', $3, $4, TRUE)",
    )
    .bind(&username)
    .bind(&password_hash)
    .bind(&email)
    .bind(&recovery_key_hash)
    .execute(&mut *tx)
    .await
    .map_err(|error| {
        tracing::error!(?error, "failed to create initial owner");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;

    tx.commit().await.map_err(|error| {
        tracing::error!(?error, "failed to commit initial setup");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;

    Ok((StatusCode::CREATED, Json(InitialCredentials {
        message: "Save these credentials securely. The temporary password and recovery key are shown only once.",
        username,
        temporary_password,
        recovery_key,
        recovery_email: email,
        warning: "Change the temporary password immediately after your first login. Store the recovery key offline.",
    })))
}

async fn record_failed_login(db: &PgPool, username: &str) -> Result<(), StatusCode> {
    sqlx::query(
        "INSERT INTO auth_login_attempts (username, failed_attempts, locked_until, updated_at) \
         VALUES ($1, 1, NULL, NOW()) \
         ON CONFLICT (username) DO UPDATE SET \
         failed_attempts = CASE WHEN auth_login_attempts.updated_at < NOW() - INTERVAL '15 minutes' THEN 1 ELSE auth_login_attempts.failed_attempts + 1 END, \
         locked_until = CASE WHEN (CASE WHEN auth_login_attempts.updated_at < NOW() - INTERVAL '15 minutes' THEN 1 ELSE auth_login_attempts.failed_attempts + 1 END) >= 5 \
             THEN NOW() + INTERVAL '15 minutes' ELSE NULL END, \
         updated_at = NOW()",
    )
    .bind(username)
    .execute(db)
    .await
    .map_err(|error| {
        tracing::error!(?error, "failed to record login attempt");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    Ok(())
}

async fn login(
    State(state): State<AppState>,
    Json(request): Json<LoginRequest>,
) -> Result<Json<LoginResponse>, StatusCode> {
    let username = request.username.trim().to_lowercase();
    if username.is_empty() || request.password.is_empty() {
        return Err(StatusCode::BAD_REQUEST);
    }

    let locked: bool = sqlx::query_scalar(
        "SELECT COALESCE((SELECT locked_until > NOW() FROM auth_login_attempts WHERE username = $1), FALSE)",
    )
    .bind(&username)
    .fetch_one(&state.db)
    .await
    .map_err(|error| {
        tracing::error!(?error, "failed to check login lockout");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    if locked {
        return Err(StatusCode::TOO_MANY_REQUESTS);
    }

    let user = sqlx::query_as::<_, AuthUser>(
        "SELECT id, display_name, username, role::text AS role, password_hash, must_change_password \
         FROM users WHERE username = $1 AND is_active = TRUE",
    )
    .bind(&username)
    .fetch_optional(&state.db)
    .await
    .map_err(|error| {
        tracing::error!(?error, "login lookup failed");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;

    let Some(user) = user else {
        record_failed_login(&state.db, &username).await?;
        return Err(StatusCode::UNAUTHORIZED);
    };
    if !verify_password(&request.password, &user.password_hash) {
        record_failed_login(&state.db, &username).await?;
        return Err(StatusCode::UNAUTHORIZED);
    }
    sqlx::query("DELETE FROM auth_login_attempts WHERE username = $1")
        .bind(&username)
        .execute(&state.db)
        .await
        .map_err(|error| {
            tracing::error!(?error, "failed to clear login attempts");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;

    sqlx::query("UPDATE users SET last_login_at = NOW(), updated_at = NOW() WHERE id = $1")
        .bind(user.id)
        .execute(&state.db)
        .await
        .map_err(|error| {
            tracing::error!(?error, "failed to update last login timestamp");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;

    let token = Uuid::new_v4().to_string() + &random_secret(48);
    let token_hash = hash_secret(&token);
    let expires_in_seconds = 12 * 60 * 60_i64;
    sqlx::query(
        "INSERT INTO auth_sessions (user_id, token_hash, expires_at) \
         VALUES ($1, $2, NOW() + ($3 * INTERVAL '1 second'))",
    )
    .bind(user.id)
    .bind(token_hash)
    .bind(expires_in_seconds as f64)
    .execute(&state.db)
    .await
    .map_err(|error| {
        tracing::error!(?error, "failed to create login session");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;

    Ok(Json(LoginResponse {
        access_token: token,
        token_type: "Bearer",
        expires_in_seconds,
        must_change_password: user.must_change_password,
        user: LoginUser { id: user.id, display_name: user.display_name, username: user.username, role: user.role },
    }))
}

async fn authenticated_user(
    state: &AppState,
    headers: &HeaderMap,
) -> Result<AuthUser, StatusCode> {    let header = headers.get(AUTHORIZATION).and_then(|value| value.to_str().ok()).ok_or(StatusCode::UNAUTHORIZED)?;
    let token = header.strip_prefix("Bearer ").ok_or(StatusCode::UNAUTHORIZED)?;
    if token.is_empty() { return Err(StatusCode::UNAUTHORIZED); }
    let token_hash = hash_secret(token);
    sqlx::query_as::<_, AuthUser>(
        "SELECT u.id, u.display_name, u.username, u.role::text AS role, u.password_hash, u.must_change_password \
         FROM auth_sessions s JOIN users u ON u.id = s.user_id \
         WHERE s.token_hash = $1 AND s.revoked_at IS NULL AND s.expires_at > NOW() AND u.is_active = TRUE",
    )
    .bind(token_hash)
    .fetch_optional(&state.db)
    .await
    .map_err(|error| {
        tracing::error!(?error, "session validation failed");
        StatusCode::INTERNAL_SERVER_ERROR
    })?
    .ok_or(StatusCode::UNAUTHORIZED)
}

async fn me(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<LoginUser>, StatusCode> {
    let user = authenticated_user(&state, &headers).await?;
    if user.must_change_password { return Err(StatusCode::FORBIDDEN); }
    Ok(Json(LoginUser { id: user.id, display_name: user.display_name, username: user.username, role: user.role }))
}

async fn change_password(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<ChangePasswordRequest>,
) -> Result<Json<MessageResponse>, StatusCode> {
    if request.new_password.len() < 12 || request.new_password.len() > 128 {
        return Err(StatusCode::BAD_REQUEST);
    }
    let user = authenticated_user(&state, &headers).await?;
    if !verify_password(&request.current_password, &user.password_hash) {
        return Err(StatusCode::UNAUTHORIZED);
    }
    let new_hash = hash_password(&request.new_password)?;
    sqlx::query("UPDATE users SET password_hash = $1, must_change_password = FALSE, updated_at = NOW() WHERE id = $2")
        .bind(new_hash)
        .bind(user.id)
        .execute(&state.db)
        .await
        .map_err(|error| {
            tracing::error!(?error, "password update failed");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;
    sqlx::query("UPDATE auth_sessions SET revoked_at = NOW() WHERE user_id = $1 AND revoked_at IS NULL")
        .bind(user.id)
        .execute(&state.db)
        .await
        .map_err(|error| {
            tracing::error!(?error, "failed to rotate sessions after password change");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;
    Ok(Json(MessageResponse { message: "Password changed. Please log in again." }))
}

async fn recover_password(
    State(state): State<AppState>,
    Json(request): Json<RecoveryRequest>,
) -> Result<Json<MessageResponse>, StatusCode> {
    if request.new_password.len() < 12 || request.new_password.len() > 128 {
        return Err(StatusCode::BAD_REQUEST);
    }
    let username = request.username.trim().to_lowercase();
    let recovery_hash = hash_secret(request.recovery_key.trim());
    let user_id: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM users WHERE username = $1 AND recovery_key_hash = $2 AND is_active = TRUE",
    )
    .bind(username)
    .bind(recovery_hash)
    .fetch_optional(&state.db)
    .await
    .map_err(|error| {
        tracing::error!(?error, "password recovery lookup failed");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    let Some(user_id) = user_id else { return Err(StatusCode::UNAUTHORIZED) };

    let new_hash = hash_password(&request.new_password)?;
    let mut tx = state.db.begin().await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    sqlx::query(
        "UPDATE users SET password_hash = $1, must_change_password = FALSE, recovery_key_hash = NULL, updated_at = NOW() WHERE id = $2",
    )
    .bind(new_hash)
    .bind(user_id)
    .execute(&mut *tx)
    .await
    .map_err(|error| {
        tracing::error!(?error, "password recovery update failed");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    sqlx::query("UPDATE auth_sessions SET revoked_at = NOW() WHERE user_id = $1 AND revoked_at IS NULL")
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(|error| {
            tracing::error!(?error, "failed to revoke sessions during recovery");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;
    tx.commit().await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(MessageResponse { message: "Password reset. Log in with your new password." }))
}

async fn require_owner(state: &AppState, headers: &HeaderMap) -> Result<AuthUser, StatusCode> {
    let user = authenticated_user(state, headers).await?;
    if user.must_change_password || user.role != "owner" {
        return Err(StatusCode::FORBIDDEN);
    }
    Ok(user)
}

async fn admin_overview(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<AdminOverviewResponse>, StatusCode> {
    require_owner(&state, &headers).await?;
    let row = sqlx::query_as::<_, AdminOverviewResponse>(
        "SELECT          COUNT(u.id)::bigint AS total_users,          COUNT(u.id) FILTER (WHERE u.is_active = TRUE)::bigint AS active_users,          COUNT(u.id) FILTER (WHERE u.is_active = FALSE)::bigint AS disabled_users,          COUNT(u.id) FILTER (WHERE u.role = 'owner')::bigint AS owner_count,          COUNT(u.id) FILTER (WHERE u.role = 'cashier')::bigint AS cashier_count,          COUNT(u.id) FILTER (WHERE u.role = 'waiter')::bigint AS waiter_count,          i.installation_id, i.registry_enabled, i.registered_at::text AS registered_at          FROM users u CROSS JOIN app_installation i          WHERE i.singleton_id = 1          GROUP BY i.installation_id, i.registry_enabled, i.registered_at",
    )
    .fetch_one(&state.db)
    .await
    .map_err(|error| {
        tracing::error!(?error, "failed to load admin overview");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    Ok(Json(row))
}

async fn admin_list_users(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<AdminUserResponse>>, StatusCode> {
    require_owner(&state, &headers).await?;
    let users = sqlx::query_as::<_, AdminUserResponse>(
        "SELECT id, display_name, username, role::text AS role, is_active,          created_at::text AS created_at, last_login_at::text AS last_login_at          FROM users ORDER BY created_at DESC, display_name",
    )
    .fetch_all(&state.db)
    .await
    .map_err(|error| {
        tracing::error!(?error, "failed to list staff accounts");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    Ok(Json(users))
}

async fn create_staff_user(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<CreateStaffRequest>,
) -> Result<(StatusCode, Json<CreatedStaffResponse>), StatusCode> {
    let owner = require_owner(&state, &headers).await?;
    let display_name = request.display_name.trim();
    let username = request.username.trim().to_lowercase();
    let role = request.role.trim().to_lowercase();

    if display_name.is_empty() || display_name.len() > 120
        || username.len() < 3 || username.len() > 80
        || !username.chars().all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-'))
        || !matches!(role.as_str(), "cashier" | "waiter")
    {
        return Err(StatusCode::BAD_REQUEST);
    }

    let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM users WHERE username = $1)")
        .bind(&username)
        .fetch_one(&state.db)
        .await
        .map_err(|error| {
            tracing::error!(?error, "failed to check staff username");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;
    if exists { return Err(StatusCode::CONFLICT); }

    let temporary_password = random_secret(24);
    let password_hash = hash_password(&temporary_password)?;
    let mut tx = state.db.begin().await.map_err(|error| {
        tracing::error!(?error, "failed to begin staff account creation");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;

    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO users (display_name, username, password_hash, role, is_active, must_change_password, created_by)          VALUES ($1, $2, $3, $4::user_role, TRUE, TRUE, $5) RETURNING id",
    )
    .bind(display_name)
    .bind(&username)
    .bind(password_hash)
    .bind(&role)
    .bind(owner.id)
    .fetch_one(&mut *tx)
    .await
    .map_err(|error| {
        tracing::error!(?error, "failed to create staff account");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;

    sqlx::query(
        "INSERT INTO audit_logs (actor_id, action, entity_type, entity_id, details)          VALUES ($1, 'staff.created', 'user', $2, $3)",
    )
    .bind(owner.id)
    .bind(id)
    .bind(serde_json::json!({"username": username, "role": role}))
    .execute(&mut *tx)
    .await
    .map_err(|error| {
        tracing::error!(?error, "failed to audit staff account creation");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;

    tx.commit().await.map_err(|error| {
        tracing::error!(?error, "failed to commit staff account creation");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;

    Ok((StatusCode::CREATED, Json(CreatedStaffResponse {
        id,
        display_name: display_name.to_string(),
        username,
        role,
        temporary_password,
        must_change_password: true,
        message: "Staff account created. Share the temporary password securely; it is shown only once.",
    })))
}

async fn update_staff_user(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(user_id): Path<Uuid>,
    Json(request): Json<UpdateStaffRequest>,
) -> Result<Json<StaffMutationResponse>, StatusCode> {
    let owner = require_owner(&state, &headers).await?;
    if request.display_name.is_none() && request.role.is_none() && request.is_active.is_none() {
        return Err(StatusCode::BAD_REQUEST);
    }

    let display_name = match request.display_name {
        Some(value) => {
            let trimmed = value.trim().to_string();
            if trimmed.is_empty() || trimmed.len() > 120 {
                return Err(StatusCode::BAD_REQUEST);
            }
            Some(trimmed)
        }
        None => None,
    };

    let role = request.role.map(|value| value.trim().to_lowercase());
    if role.as_deref().is_some_and(|value| !matches!(value, "cashier" | "waiter")) {
        return Err(StatusCode::BAD_REQUEST);
    }
    if user_id == owner.id && request.is_active == Some(false) {
        return Err(StatusCode::FORBIDDEN);
    }

    let mut tx = state.db.begin().await.map_err(|error| {
        tracing::error!(?error, "failed to begin staff account update");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    let target_role: Option<String> = sqlx::query_scalar(
        "SELECT role::text FROM users WHERE id = $1 FOR UPDATE",
    )
    .bind(user_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|error| {
        tracing::error!(?error, "failed to find staff account");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    let Some(target_role) = target_role else { return Err(StatusCode::NOT_FOUND) };
    if target_role == "owner" { return Err(StatusCode::FORBIDDEN); }

    sqlx::query(
        "UPDATE users SET          display_name = COALESCE($1, display_name),          role = COALESCE($2::user_role, role),          is_active = COALESCE($3, is_active),          updated_at = NOW() WHERE id = $4",
    )
    .bind(display_name.clone())
    .bind(role.clone())
    .bind(request.is_active)
    .bind(user_id)
    .execute(&mut *tx)
    .await
    .map_err(|error| {
        tracing::error!(?error, "failed to update staff account");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;

    if request.is_active == Some(false) {
        sqlx::query("UPDATE auth_sessions SET revoked_at = NOW() WHERE user_id = $1 AND revoked_at IS NULL")
            .bind(user_id)
            .execute(&mut *tx)
            .await
            .map_err(|error| {
                tracing::error!(?error, "failed to revoke sessions for disabled staff account");
                StatusCode::INTERNAL_SERVER_ERROR
            })?;
    }

    sqlx::query(
        "INSERT INTO audit_logs (actor_id, action, entity_type, entity_id, details)          VALUES ($1, 'staff.updated', 'user', $2, $3)",
    )
    .bind(owner.id)
    .bind(user_id)
    .bind(serde_json::json!({
        "display_name_changed": display_name.is_some(),
        "role": role,
        "is_active": request.is_active
    }))
    .execute(&mut *tx)
    .await
    .map_err(|error| {
        tracing::error!(?error, "failed to audit staff account update");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;

    tx.commit().await.map_err(|error| {
        tracing::error!(?error, "failed to commit staff account update");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    Ok(Json(StaffMutationResponse { message: "Staff account updated." }))
}

async fn reset_staff_password(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(user_id): Path<Uuid>,
) -> Result<Json<CreatedStaffResponse>, StatusCode> {
    let owner = require_owner(&state, &headers).await?;
    let temporary_password = random_secret(24);
    let password_hash = hash_password(&temporary_password)?;

    let mut tx = state.db.begin().await.map_err(|error| {
        tracing::error!(?error, "failed to begin staff password reset");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    let target = sqlx::query_as::<_, (String, String, String)>(
        "SELECT display_name, username, role::text FROM users WHERE id = $1 AND is_active = TRUE FOR UPDATE",
    )
    .bind(user_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|error| {
        tracing::error!(?error, "failed to load staff account for password reset");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    let Some((display_name, username, role)) = target else { return Err(StatusCode::NOT_FOUND) };
    if role == "owner" { return Err(StatusCode::FORBIDDEN); }

    sqlx::query(
        "UPDATE users SET password_hash = $1, must_change_password = TRUE, updated_at = NOW() WHERE id = $2",
    )
    .bind(password_hash)
    .bind(user_id)
    .execute(&mut *tx)
    .await
    .map_err(|error| {
        tracing::error!(?error, "failed to reset staff password");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;

    sqlx::query("UPDATE auth_sessions SET revoked_at = NOW() WHERE user_id = $1 AND revoked_at IS NULL")
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(|error| {
            tracing::error!(?error, "failed to revoke staff sessions after password reset");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;

    sqlx::query(
        "INSERT INTO audit_logs (actor_id, action, entity_type, entity_id, details) VALUES ($1, 'staff.password_reset', 'user', $2, $3)",
    )
    .bind(owner.id)
    .bind(user_id)
    .bind(serde_json::json!({"username": username}))
    .execute(&mut *tx)
    .await
    .map_err(|error| {
        tracing::error!(?error, "failed to audit staff password reset");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;

    tx.commit().await.map_err(|error| {
        tracing::error!(?error, "failed to commit staff password reset");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;

    Ok(Json(CreatedStaffResponse {
        id: user_id,
        display_name,
        username,
        role,
        temporary_password,
        must_change_password: true,
        message: "Password reset. Share the temporary password securely; it is shown only once.",
    }))
}

async fn admin_list_audit_logs(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<AdminAuditLogResponse>>, StatusCode> {
    require_owner(&state, &headers).await?;
    let logs = sqlx::query_as::<_, AdminAuditLogResponse>(
        "SELECT a.id, u.display_name AS actor_name, a.action, a.entity_type,          a.entity_id, a.details::text AS details, a.created_at::text AS created_at          FROM audit_logs a LEFT JOIN users u ON u.id = a.actor_id          ORDER BY a.created_at DESC LIMIT 100",
    )
    .fetch_all(&state.db)
    .await
    .map_err(|error| {
        tracing::error!(?error, "failed to list audit history");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    Ok(Json(logs))
}


#[derive(Deserialize)]
struct CreateCategoryRequest {
    name: String,
    sort_order: Option<i32>,
}

#[derive(Serialize, FromRow)]
struct CreatedCategoryResponse {
    id: Uuid,
    name: String,
    sort_order: i32,
}

#[derive(Deserialize)]
struct CreateProductRequest {
    category_id: Option<Uuid>,
    name: String,
    description: Option<String>,
    current_price: String,
    is_available: Option<bool>,
}

#[derive(Deserialize)]
struct UpdateProductRequest {
    category_id: Option<Uuid>,
    name: Option<String>,
    description: Option<String>,
    current_price: Option<String>,
    is_available: Option<bool>,
}

#[derive(Serialize)]
struct MutationMessage {
    message: &'static str,
}

fn valid_price(value: &str) -> bool {
    let Ok(price) = value.parse::<f64>() else { return false };
    price.is_finite() && price >= 0.0 && price <= 9_999_999_999.99
}

async fn create_category(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<CreateCategoryRequest>,
) -> Result<(StatusCode, Json<CreatedCategoryResponse>), StatusCode> {
    let owner = require_owner(&state, &headers).await?;
    let name = request.name.trim();
    if name.is_empty() || name.len() > 80 { return Err(StatusCode::BAD_REQUEST); }
    let sort_order = request.sort_order.unwrap_or(0);
    let mut tx = state.db.begin().await.map_err(|error| {
        tracing::error!(?error, "failed to begin category creation");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    let row = sqlx::query_as::<_, CreatedCategoryResponse>(
        "INSERT INTO product_categories (name, sort_order) VALUES ($1, $2) RETURNING id, name, sort_order",
    )
    .bind(name)
    .bind(sort_order)
    .fetch_one(&mut *tx)
    .await
    .map_err(|error| {
        if error.to_string().contains("unique") { StatusCode::CONFLICT }
        else { tracing::error!(?error, "failed to create category"); StatusCode::INTERNAL_SERVER_ERROR }
    })?;
    sqlx::query("INSERT INTO audit_logs (actor_id, action, entity_type, entity_id, details) VALUES ($1, 'product_category.created', 'product_category', $2, $3)")
        .bind(owner.id).bind(row.id).bind(serde_json::json!({"name": row.name, "sort_order": row.sort_order}))
        .execute(&mut *tx).await.map_err(|error| { tracing::error!(?error, "failed to audit category creation"); StatusCode::INTERNAL_SERVER_ERROR })?;
    tx.commit().await.map_err(|error| { tracing::error!(?error, "failed to commit category creation"); StatusCode::INTERNAL_SERVER_ERROR })?;
    Ok((StatusCode::CREATED, Json(row)))
}

async fn create_product(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<CreateProductRequest>,
) -> Result<(StatusCode, Json<ProductResponse>), StatusCode> {
    let owner = require_owner(&state, &headers).await?;
    let name = request.name.trim();
    if name.is_empty() || name.len() > 140 || !valid_price(&request.current_price) { return Err(StatusCode::BAD_REQUEST); }
    if let Some(category_id) = request.category_id {
        let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM product_categories WHERE id = $1 AND is_active = TRUE)")
            .bind(category_id).fetch_one(&state.db).await.map_err(|error| { tracing::error!(?error, "category validation failed"); StatusCode::INTERNAL_SERVER_ERROR })?;
        if !exists { return Err(StatusCode::BAD_REQUEST); }
    }
    let mut tx = state.db.begin().await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let row = sqlx::query_as::<_, ProductResponse>(
        "INSERT INTO products (category_id, name, description, current_price, is_available) VALUES ($1, $2, $3, $4::numeric, $5) RETURNING id, category_id, (SELECT name FROM product_categories WHERE id = products.category_id) AS category_name, name, description, current_price::text AS current_price, is_available",
    )
    .bind(request.category_id).bind(name).bind(request.description.as_deref().map(str::trim)).bind(&request.current_price).bind(request.is_available.unwrap_or(true))
    .fetch_one(&mut *tx).await.map_err(|error| { tracing::error!(?error, "failed to create product"); StatusCode::INTERNAL_SERVER_ERROR })?;
    sqlx::query("INSERT INTO audit_logs (actor_id, action, entity_type, entity_id, details) VALUES ($1, 'product.created', 'product', $2, $3)")
        .bind(owner.id).bind(row.id).bind(serde_json::json!({"name": row.name, "current_price": row.current_price}))
        .execute(&mut *tx).await.map_err(|error| { tracing::error!(?error, "failed to audit product creation"); StatusCode::INTERNAL_SERVER_ERROR })?;
    tx.commit().await.map_err(|error| { tracing::error!(?error, "failed to commit product creation"); StatusCode::INTERNAL_SERVER_ERROR })?;
    Ok((StatusCode::CREATED, Json(row)))
}

async fn update_product(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(product_id): Path<Uuid>,
    Json(request): Json<UpdateProductRequest>,
) -> Result<Json<MutationMessage>, StatusCode> {
    let owner = require_owner(&state, &headers).await?;
    if request.name.is_none() && request.category_id.is_none() && request.description.is_none() && request.current_price.is_none() && request.is_available.is_none() {
        return Err(StatusCode::BAD_REQUEST);
    }
    if let Some(name) = request.name.as_deref() {
        if name.trim().is_empty() || name.trim().len() > 140 { return Err(StatusCode::BAD_REQUEST); }
    }
    if request.current_price.as_deref().is_some_and(|price| !valid_price(price)) { return Err(StatusCode::BAD_REQUEST); }
    if let Some(category_id) = request.category_id {
        let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM product_categories WHERE id = $1 AND is_active = TRUE)")
            .bind(category_id).fetch_one(&state.db).await.map_err(|error| { tracing::error!(?error, "category validation failed"); StatusCode::INTERNAL_SERVER_ERROR })?;
        if !exists { return Err(StatusCode::BAD_REQUEST); }
    }
    let result = sqlx::query(
        "UPDATE products SET category_id = COALESCE($1, category_id), name = COALESCE($2, name), description = COALESCE($3, description), current_price = COALESCE($4::numeric, current_price), is_available = COALESCE($5, is_available), updated_at = NOW() WHERE id = $6 AND is_active = TRUE",
    )
    .bind(request.category_id).bind(request.name.as_deref().map(str::trim)).bind(request.description.as_deref().map(str::trim)).bind(request.current_price.as_deref()).bind(request.is_available).bind(product_id)
    .execute(&state.db).await.map_err(|error| { tracing::error!(?error, "failed to update product"); StatusCode::INTERNAL_SERVER_ERROR })?;
    if result.rows_affected() == 0 { return Err(StatusCode::NOT_FOUND); }
    sqlx::query("INSERT INTO audit_logs (actor_id, action, entity_type, entity_id, details) VALUES ($1, 'product.updated', 'product', $2, $3)")
        .bind(owner.id).bind(product_id).bind(serde_json::json!({"name_changed": request.name.is_some(), "price_changed": request.current_price.is_some(), "availability": request.is_available}))
        .execute(&state.db).await.map_err(|error| { tracing::error!(?error, "failed to audit product update"); StatusCode::INTERNAL_SERVER_ERROR })?;
    Ok(Json(MutationMessage { message: "Product updated." }))
}


#[derive(Deserialize)]
struct CreateOrderRequest {
    order_type: String,
    table_id: Option<Uuid>,
    customer_name: Option<String>,
    customer_phone: Option<String>,
    notes: Option<String>,
    items: Vec<CreateOrderItemRequest>,
}

#[derive(Deserialize)]
struct CreateOrderItemRequest {
    product_id: Uuid,
    quantity: f64,
    special_instructions: Option<String>,
}

#[derive(Serialize)]
struct CreatedOrderResponse {
    id: Uuid,
    order_number: i64,
    order_type: String,
    table_number: Option<String>,
    status: String,
    item_count: usize,
    subtotal: String,
    kitchen_ticket_number: i64,
    message: &'static str,
}

async fn create_order(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<CreateOrderRequest>,
) -> Result<(StatusCode, Json<CreatedOrderResponse>), StatusCode> {
    let user = authenticated_user(&state, &headers).await?;
    if user.must_change_password { return Err(StatusCode::FORBIDDEN); }
    if !matches!(user.role.as_str(), "owner" | "cashier" | "waiter") { return Err(StatusCode::FORBIDDEN); }
    if !matches!(request.order_type.as_str(), "dine_in" | "takeaway")
        || request.items.is_empty() || request.items.len() > 100 {
        return Err(StatusCode::BAD_REQUEST);
    }
    if (request.order_type == "dine_in" && request.table_id.is_none())
        || (request.order_type == "takeaway" && request.table_id.is_some()) {
        return Err(StatusCode::BAD_REQUEST);
    }
    if request.items.iter().any(|item| !item.quantity.is_finite() || item.quantity <= 0.0 || item.quantity > 9999.0) {
        return Err(StatusCode::BAD_REQUEST);
    }

    let mut tx = state.db.begin().await.map_err(|error| {
        tracing::error!(?error, "failed to begin order transaction");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;

    let table_number = if let Some(table_id) = request.table_id {
        let table = sqlx::query_as::<_, (String, bool)>(
            "SELECT table_number, is_active FROM dining_tables WHERE id = $1 FOR UPDATE",
        )
        .bind(table_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|error| { tracing::error!(?error, "failed to lock dining table"); StatusCode::INTERNAL_SERVER_ERROR })?
        .ok_or(StatusCode::BAD_REQUEST)?;
        if !table.1 { return Err(StatusCode::BAD_REQUEST); }
        let occupied: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM orders WHERE table_id = $1 AND status IN ('open','submitted','preparing','ready','served'))",
        )
        .bind(table_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|error| { tracing::error!(?error, "failed to check table occupancy"); StatusCode::INTERNAL_SERVER_ERROR })?;
        if occupied { return Err(StatusCode::CONFLICT); }
        Some(table.0)
    } else { None };

    let order_id: Uuid = sqlx::query_scalar(
        "INSERT INTO orders (type, table_id, customer_name, customer_phone, notes, opened_by) VALUES ($1::order_type, $2, $3, $4, $5, $6) RETURNING id",
    )
    .bind(&request.order_type)
    .bind(request.table_id)
    .bind(request.customer_name.as_deref().map(str::trim))
    .bind(request.customer_phone.as_deref().map(str::trim))
    .bind(request.notes.as_deref().map(str::trim))
    .bind(user.id)
    .fetch_one(&mut *tx)
    .await
    .map_err(|error| { tracing::error!(?error, "failed to create order"); StatusCode::INTERNAL_SERVER_ERROR })?;

    let mut subtotal = 0.0_f64;
    let mut created_items = Vec::with_capacity(request.items.len());
    for item in &request.items {
        let product = sqlx::query_as::<_, (String, String, bool)>(
            "SELECT name, current_price::text, is_available FROM products WHERE id = $1 AND is_active = TRUE FOR SHARE",
        )
        .bind(item.product_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|error| { tracing::error!(?error, "failed to read order product"); StatusCode::INTERNAL_SERVER_ERROR })?
        .ok_or(StatusCode::BAD_REQUEST)?;
        if !product.2 { return Err(StatusCode::CONFLICT); }
        let price = product.1.parse::<f64>().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        subtotal += price * item.quantity;
        if !subtotal.is_finite() || subtotal > 99_999_999_999.0 { return Err(StatusCode::BAD_REQUEST); }
        let order_item_id: Uuid = sqlx::query_scalar(
            "INSERT INTO order_items (order_id, product_id, product_name_snapshot, unit_price_snapshot, quantity, special_instructions, added_by) VALUES ($1, $2, $3, $4::numeric, $5::numeric, $6, $7) RETURNING id",
        )
        .bind(order_id).bind(item.product_id).bind(&product.0).bind(&product.1).bind(item.quantity.to_string())
        .bind(item.special_instructions.as_deref().map(str::trim)).bind(user.id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|error| { tracing::error!(?error, "failed to add order item"); StatusCode::INTERNAL_SERVER_ERROR })?;
        created_items.push((order_item_id, item.quantity));
    }

    let (order_number, ticket_number): (i64, i64) = {
        let order_number: i64 = sqlx::query_scalar("SELECT order_number FROM orders WHERE id = $1")
            .bind(order_id).fetch_one(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        let ticket_number: i64 = sqlx::query_scalar(
            "INSERT INTO kitchen_tickets (order_id, created_by, ticket_kind) VALUES ($1, $2, 'initial') RETURNING ticket_number",
        )
        .bind(order_id).bind(user.id).fetch_one(&mut *tx).await.map_err(|error| { tracing::error!(?error, "failed to create kitchen ticket"); StatusCode::INTERNAL_SERVER_ERROR })?;
        (order_number, ticket_number)
    };

    for (order_item_id, quantity) in &created_items {
        sqlx::query("INSERT INTO kitchen_ticket_items (ticket_id, order_item_id, quantity) VALUES ((SELECT id FROM kitchen_tickets WHERE ticket_number = $1), $2, $3::numeric)")
            .bind(ticket_number).bind(order_item_id).bind(quantity.to_string())
            .execute(&mut *tx).await.map_err(|error| { tracing::error!(?error, "failed to attach kitchen ticket item"); StatusCode::INTERNAL_SERVER_ERROR })?;
    }

    sqlx::query("INSERT INTO audit_logs (actor_id, action, entity_type, entity_id, details) VALUES ($1, 'order.created', 'order', $2, $3)")
        .bind(user.id).bind(order_id).bind(serde_json::json!({"order_number": order_number, "type": request.order_type, "table_number": table_number, "items": created_items.len(), "subtotal": format!("{subtotal:.2}"), "kitchen_ticket_number": ticket_number}))
        .execute(&mut *tx).await.map_err(|error| { tracing::error!(?error, "failed to audit order creation"); StatusCode::INTERNAL_SERVER_ERROR })?;

    tx.commit().await.map_err(|error| { tracing::error!(?error, "failed to commit order"); StatusCode::INTERNAL_SERVER_ERROR })?;
    Ok((StatusCode::CREATED, Json(CreatedOrderResponse {
        id: order_id, order_number, order_type: request.order_type, table_number,
        status: "open".to_string(), item_count: created_items.len(),
        subtotal: format!("{subtotal:.2}"), kitchen_ticket_number: ticket_number,
        message: "Order saved and initial kitchen ticket created.",
    })))
}

async fn list_categories(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<CategoryResponse>>, StatusCode> {
    let user = authenticated_user(&state, &headers).await?;
    if user.must_change_password { return Err(StatusCode::FORBIDDEN); }
    let rows = sqlx::query_as::<_, CategoryResponse>(
        "SELECT id, name, sort_order FROM product_categories WHERE is_active = TRUE ORDER BY sort_order, name",
    )
    .fetch_all(&state.db)
    .await
    .map_err(|error| {
        tracing::error!(?error, "failed to list product categories");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    Ok(Json(rows))
}

async fn list_products(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<ProductResponse>>, StatusCode> {
    let user = authenticated_user(&state, &headers).await?;
    if user.must_change_password { return Err(StatusCode::FORBIDDEN); }
    let rows = sqlx::query_as::<_, ProductResponse>(
        "SELECT p.id, p.category_id, c.name AS category_name, p.name, p.description, \
         p.current_price::text AS current_price, p.is_available \
         FROM products p LEFT JOIN product_categories c ON c.id = p.category_id \
         WHERE p.is_active = TRUE ORDER BY c.sort_order NULLS LAST, c.name, p.name",
    )
    .fetch_all(&state.db)
    .await
    .map_err(|error| {
        tracing::error!(?error, "failed to list products");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    Ok(Json(rows))
}


#[derive(Deserialize)]
struct CreateDiningTableRequest { table_number: String, capacity: i16 }
#[derive(Deserialize)]
struct UpdateDiningTableRequest { table_number: Option<String>, capacity: Option<i16>, is_active: Option<bool> }
#[derive(Serialize, FromRow)]
struct ManagedTableResponse { id: Uuid, table_number: String, capacity: i16, is_active: bool, is_occupied: bool }
#[derive(Serialize, FromRow)]
struct OrderListResponse {
    id: Uuid, order_number: i64, order_type: String, table_number: Option<String>,
    status: String, item_count: i64, subtotal: String, items_summary: Option<String>,
    opened_at: String, opened_by: String, latest_ticket_number: Option<i64>,
}
#[derive(Deserialize)]
struct AddOrderItemsRequest { items: Vec<CreateOrderItemRequest> }

async fn list_managed_tables(State(state): State<AppState>, headers: HeaderMap)
    -> Result<Json<Vec<ManagedTableResponse>>, StatusCode> {
    let user = authenticated_user(&state, &headers).await?;
    if user.must_change_password { return Err(StatusCode::FORBIDDEN); }
    let rows = sqlx::query_as::<_, ManagedTableResponse>(
        "SELECT t.id, t.table_number, t.capacity, t.is_active, EXISTS(SELECT 1 FROM orders o WHERE o.table_id=t.id AND o.status IN ('open','submitted','preparing','ready','served')) AS is_occupied FROM dining_tables t ORDER BY t.table_number")
        .fetch_all(&state.db).await.map_err(|error| { tracing::error!(?error, "failed to list managed tables"); StatusCode::INTERNAL_SERVER_ERROR })?;
    Ok(Json(rows))
}

async fn create_dining_table(State(state): State<AppState>, headers: HeaderMap, Json(request): Json<CreateDiningTableRequest>)
    -> Result<(StatusCode, Json<ManagedTableResponse>), StatusCode> {
    let owner = require_owner(&state, &headers).await?;
    let number = request.table_number.trim();
    if number.is_empty() || number.len() > 20 || !(1..=100).contains(&request.capacity) { return Err(StatusCode::BAD_REQUEST); }
    let mut tx = state.db.begin().await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let row = sqlx::query_as::<_, ManagedTableResponse>(
        "INSERT INTO dining_tables(table_number,capacity) VALUES($1,$2) RETURNING id,table_number,capacity,is_active,FALSE AS is_occupied")
        .bind(number).bind(request.capacity).fetch_one(&mut *tx).await.map_err(|error| {
            tracing::error!(?error, "failed to create dining table");
            if error.to_string().to_lowercase().contains("unique") { StatusCode::CONFLICT } else { StatusCode::INTERNAL_SERVER_ERROR }
        })?;
    sqlx::query("INSERT INTO audit_logs(actor_id,action,entity_type,entity_id,details) VALUES($1,'table.created','dining_table',$2,$3)")
        .bind(owner.id).bind(row.id).bind(serde_json::json!({"table_number":row.table_number,"capacity":row.capacity}))
        .execute(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    tx.commit().await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok((StatusCode::CREATED, Json(row)))
}

async fn update_dining_table(State(state): State<AppState>, headers: HeaderMap, Path(table_id): Path<Uuid>, Json(request): Json<UpdateDiningTableRequest>)
    -> Result<Json<ManagedTableResponse>, StatusCode> {
    let owner = require_owner(&state, &headers).await?;
    if request.table_number.as_ref().is_some_and(|n| n.trim().is_empty() || n.trim().len() > 20)
        || request.capacity.is_some_and(|n| !(1..=100).contains(&n)) { return Err(StatusCode::BAD_REQUEST); }
    let mut tx = state.db.begin().await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let current = sqlx::query_as::<_, (bool,)>("SELECT is_occupied FROM (SELECT EXISTS(SELECT 1 FROM orders WHERE table_id=$1 AND status IN ('open','submitted','preparing','ready','served')) AS is_occupied) x")
        .bind(table_id).fetch_optional(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?.ok_or(StatusCode::NOT_FOUND)?;
    if current.0 && request.is_active == Some(false) { return Err(StatusCode::CONFLICT); }
    let row = sqlx::query_as::<_, ManagedTableResponse>(
        "UPDATE dining_tables SET table_number=COALESCE($2,table_number), capacity=COALESCE($3,capacity), is_active=COALESCE($4,is_active) WHERE id=$1 RETURNING id,table_number,capacity,is_active,EXISTS(SELECT 1 FROM orders o WHERE o.table_id=dining_tables.id AND o.status IN ('open','submitted','preparing','ready','served')) AS is_occupied")
        .bind(table_id).bind(request.table_number.as_deref().map(str::trim)).bind(request.capacity).bind(request.is_active)
        .fetch_optional(&mut *tx).await.map_err(|error| { tracing::error!(?error,"failed to update table"); if error.to_string().to_lowercase().contains("unique") { StatusCode::CONFLICT } else { StatusCode::INTERNAL_SERVER_ERROR } })?.ok_or(StatusCode::NOT_FOUND)?;
    sqlx::query("INSERT INTO audit_logs(actor_id,action,entity_type,entity_id,details) VALUES($1,'table.updated','dining_table',$2,$3)")
        .bind(owner.id).bind(row.id).bind(serde_json::json!({"table_number":row.table_number,"capacity":row.capacity,"is_active":row.is_active}))
        .execute(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    tx.commit().await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(row))
}

async fn list_orders(State(state): State<AppState>, headers: HeaderMap) -> Result<Json<Vec<OrderListResponse>>, StatusCode> {
    let user = authenticated_user(&state, &headers).await?;
    if user.must_change_password { return Err(StatusCode::FORBIDDEN); }
    let rows = sqlx::query_as::<_, OrderListResponse>(
        "SELECT o.id,o.order_number,o.type::text AS order_type,t.table_number,o.status::text AS status,
         COUNT(oi.id) FILTER (WHERE oi.is_voided=FALSE) AS item_count,
         COALESCE(SUM(oi.quantity*oi.unit_price_snapshot) FILTER (WHERE oi.is_voided=FALSE),0)::numeric(12,2)::text AS subtotal,
         STRING_AGG((oi.product_name_snapshot || ' × ' || oi.quantity::text), ', ' ORDER BY oi.added_at) FILTER (WHERE oi.is_voided=FALSE) AS items_summary,
         o.opened_at::text AS opened_at,u.display_name AS opened_by,
         (SELECT kt.ticket_number FROM kitchen_tickets kt WHERE kt.order_id=o.id ORDER BY kt.created_at DESC LIMIT 1) AS latest_ticket_number
         FROM orders o LEFT JOIN dining_tables t ON t.id=o.table_id JOIN users u ON u.id=o.opened_by
         LEFT JOIN order_items oi ON oi.order_id=o.id
         WHERE o.status NOT IN ('completed','cancelled')
         GROUP BY o.id,t.table_number,u.display_name ORDER BY o.opened_at DESC LIMIT 150")
        .fetch_all(&state.db).await.map_err(|error| { tracing::error!(?error,"failed to list orders"); StatusCode::INTERNAL_SERVER_ERROR })?;
    Ok(Json(rows))
}

async fn add_order_items(State(state): State<AppState>, headers: HeaderMap, Path(order_id): Path<Uuid>, Json(request): Json<AddOrderItemsRequest>)
    -> Result<(StatusCode, Json<CreatedOrderResponse>), StatusCode> {
    let user = authenticated_user(&state, &headers).await?;
    if user.must_change_password || !matches!(user.role.as_str(),"owner"|"cashier"|"waiter") { return Err(StatusCode::FORBIDDEN); }
    if request.items.is_empty() || request.items.len()>100 || request.items.iter().any(|i| !i.quantity.is_finite() || i.quantity<=0.0 || i.quantity>9999.0) { return Err(StatusCode::BAD_REQUEST); }
    let mut tx = state.db.begin().await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let order = sqlx::query_as::<_, (i64,String,Option<String>,String)>(
        "SELECT o.order_number,o.type::text,t.table_number,o.status::text FROM orders o LEFT JOIN dining_tables t ON t.id=o.table_id WHERE o.id=$1 FOR UPDATE OF o")
        .bind(order_id).fetch_optional(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?.ok_or(StatusCode::NOT_FOUND)?;
    if !matches!(order.3.as_str(),"open"|"submitted"|"preparing"|"ready"|"served") { return Err(StatusCode::CONFLICT); }
    let mut new_items=Vec::new();
    let mut added_total=0.0_f64;
    for item in &request.items {
        let product=sqlx::query_as::<_,(String,String,bool)>("SELECT name,current_price::text,is_available FROM products WHERE id=$1 AND is_active=TRUE FOR SHARE")
            .bind(item.product_id).fetch_optional(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?.ok_or(StatusCode::BAD_REQUEST)?;
        if !product.2 { return Err(StatusCode::CONFLICT); }
        let price=product.1.parse::<f64>().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        added_total+=price*item.quantity;
        if !added_total.is_finite() || added_total>99_999_999_999.0 { return Err(StatusCode::BAD_REQUEST); }
        let item_id:Uuid=sqlx::query_scalar("INSERT INTO order_items(order_id,product_id,product_name_snapshot,unit_price_snapshot,quantity,special_instructions,added_by) VALUES($1,$2,$3,$4::numeric,$5::numeric,$6,$7) RETURNING id")
            .bind(order_id).bind(item.product_id).bind(product.0).bind(product.1).bind(item.quantity.to_string()).bind(item.special_instructions.as_deref().map(str::trim)).bind(user.id)
            .fetch_one(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        new_items.push((item_id,item.quantity));
    }
    let ticket: i64=sqlx::query_scalar("INSERT INTO kitchen_tickets(order_id,created_by,ticket_kind) VALUES($1,$2,'additional') RETURNING ticket_number")
        .bind(order_id).bind(user.id).fetch_one(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    for (item_id,quantity) in &new_items {
        sqlx::query("INSERT INTO kitchen_ticket_items(ticket_id,order_item_id,quantity) VALUES((SELECT id FROM kitchen_tickets WHERE ticket_number=$1),$2,$3::numeric)")
            .bind(ticket).bind(item_id).bind(quantity.to_string()).execute(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    }
    let subtotal:String=sqlx::query_scalar("SELECT COALESCE(SUM(quantity*unit_price_snapshot),0)::numeric(12,2)::text FROM order_items WHERE order_id=$1 AND is_voided=FALSE")
        .bind(order_id).fetch_one(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    sqlx::query("INSERT INTO audit_logs(actor_id,action,entity_type,entity_id,details) VALUES($1,'order.items_added','order',$2,$3)")
        .bind(user.id).bind(order_id).bind(serde_json::json!({"new_items":new_items.len(),"additional_ticket":ticket,"added_subtotal":format!("{added_total:.2}")}))
        .execute(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    tx.commit().await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok((StatusCode::CREATED,Json(CreatedOrderResponse{id:order_id,order_number:order.0,order_type:order.1,table_number:order.2,status:order.3,item_count:new_items.len(),subtotal,kitchen_ticket_number:ticket,message:"Additional items saved in a separate kitchen ticket."})))
}


#[derive(Serialize, FromRow)]
struct BillLineResponse {
    product_name: String,
    quantity: String,
    unit_price: String,
    line_total: String,
}

#[derive(Serialize)]
struct BillPreviewResponse {
    order_id: Uuid,
    order_number: i64,
    order_type: String,
    table_number: Option<String>,
    status: String,
    subtotal: String,
    items: Vec<BillLineResponse>,
}

#[derive(Deserialize)]
struct CashPaymentRequest {
    amount_received: String,
}

#[derive(Serialize)]
struct PaymentResponse {
    bill_id: Uuid,
    bill_number: i64,
    order_id: Uuid,
    order_number: i64,
    subtotal: String,
    total_amount: String,
    amount_received: String,
    change_given: String,
    payment_method: &'static str,
    restaurant_name: String,
    restaurant_address: String,
    restaurant_phone: String,
    restaurant_email: String,
    receipt_footer: String,
    items: Vec<BillLineResponse>,
    message: &'static str,
}


#[derive(Serialize, FromRow)]
struct BillHistoryResponse {
    id: Uuid,
    bill_number: i64,
    order_number: i64,
    order_type: String,
    table_number: Option<String>,
    subtotal: String,
    total_amount: String,
    amount_received: String,
    change_given: String,
    payment_method: String,
    cashier_name: String,
    paid_at: String,
}

#[derive(Serialize)]
struct BillReceiptResponse {
    id: Uuid,
    bill_number: i64,
    order_number: i64,
    order_type: String,
    table_number: Option<String>,
    subtotal: String,
    total_amount: String,
    amount_received: String,
    change_given: String,
    payment_method: String,
    cashier_name: String,
    paid_at: String,
    restaurant_name: String,
    restaurant_address: String,
    restaurant_phone: String,
    restaurant_email: String,
    receipt_footer: String,
    items: Vec<BillLineResponse>,
}

async fn list_bill_history(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<BillHistoryResponse>>, StatusCode> {
    let user = authenticated_user(&state, &headers).await?;
    if user.must_change_password || !matches!(user.role.as_str(), "owner"|"cashier") {
        return Err(StatusCode::FORBIDDEN);
    }
    let bills = sqlx::query_as::<_, BillHistoryResponse>(
        "SELECT b.id, b.bill_number, o.order_number, o.type::text AS order_type, t.table_number, \
         b.subtotal::numeric(12,2)::text AS subtotal, b.total_amount::numeric(12,2)::text AS total_amount, \
         p.amount_received::numeric(12,2)::text AS amount_received, p.change_given::numeric(12,2)::text AS change_given, \
         p.method::text AS payment_method, u.display_name AS cashier_name, p.paid_at::text AS paid_at \
         FROM bills b JOIN orders o ON o.id=b.order_id LEFT JOIN dining_tables t ON t.id=o.table_id \
         JOIN payments p ON p.bill_id=b.id AND p.status='paid' JOIN users u ON u.id=p.recorded_by \
         WHERE b.status='issued' ORDER BY p.paid_at DESC, b.bill_number DESC LIMIT 500",
    ).fetch_all(&state.db).await.map_err(|error| {
        tracing::error!(?error, "failed to load bill history");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    Ok(Json(bills))
}

async fn get_bill_receipt(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(bill_id): Path<Uuid>,
) -> Result<Json<BillReceiptResponse>, StatusCode> {
    let user = authenticated_user(&state, &headers).await?;
    if user.must_change_password || !matches!(user.role.as_str(), "owner"|"cashier") {
        return Err(StatusCode::FORBIDDEN);
    }
    let bill = sqlx::query_as::<_, BillHistoryResponse>(
        "SELECT b.id, b.bill_number, o.order_number, o.type::text AS order_type, t.table_number, \
         b.subtotal::numeric(12,2)::text AS subtotal, b.total_amount::numeric(12,2)::text AS total_amount, \
         p.amount_received::numeric(12,2)::text AS amount_received, p.change_given::numeric(12,2)::text AS change_given, \
         p.method::text AS payment_method, u.display_name AS cashier_name, p.paid_at::text AS paid_at \
         FROM bills b JOIN orders o ON o.id=b.order_id LEFT JOIN dining_tables t ON t.id=o.table_id \
         JOIN payments p ON p.bill_id=b.id AND p.status='paid' JOIN users u ON u.id=p.recorded_by \
         WHERE b.id=$1 AND b.status='issued'",
    ).bind(bill_id).fetch_optional(&state.db).await.map_err(|error| {
        tracing::error!(?error, "failed to load bill receipt");
        StatusCode::INTERNAL_SERVER_ERROR
    })?.ok_or(StatusCode::NOT_FOUND)?;
    let items = sqlx::query_as::<_, BillLineResponse>(
        "SELECT product_name_snapshot AS product_name, quantity::text AS quantity, \
         unit_price_snapshot::numeric(12,2)::text AS unit_price, \
         (quantity * unit_price_snapshot)::numeric(12,2)::text AS line_total \
         FROM order_items WHERE order_id=(SELECT order_id FROM bills WHERE id=$1) \
         AND is_voided=FALSE ORDER BY added_at, id",
    ).bind(bill_id).fetch_all(&state.db).await.map_err(|error| {
        tracing::error!(?error, "failed to load historical bill items");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    let profile=sqlx::query_as::<_,RestaurantSettings>(
        "SELECT restaurant_name,address,phone,email,receipt_footer,updated_at::text AS updated_at FROM restaurant_settings WHERE singleton_id=1"
    ).fetch_one(&state.db).await.map_err(|error|{
        tracing::error!(?error,"failed to load receipt branding");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    Ok(Json(BillReceiptResponse {
        id: bill.id, bill_number: bill.bill_number, order_number: bill.order_number,
        order_type: bill.order_type, table_number: bill.table_number, subtotal: bill.subtotal,
        total_amount: bill.total_amount, amount_received: bill.amount_received,
        change_given: bill.change_given, payment_method: bill.payment_method,
        cashier_name: bill.cashier_name, paid_at: bill.paid_at,
        restaurant_name:profile.restaurant_name,restaurant_address:profile.address,
        restaurant_phone:profile.phone,restaurant_email:profile.email,receipt_footer:profile.receipt_footer,
        items,
    }))
}


#[derive(Deserialize)]
struct ReportRange {
    from: Option<String>,
    to: Option<String>,
}

fn valid_report_date(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes.iter().enumerate().all(|(i, byte)| {
            matches!(i, 4 | 7) || byte.is_ascii_digit()
        })
}


async fn get_restaurant_settings(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<RestaurantSettings>, StatusCode> {
    require_owner(&state, &headers).await?;
    let settings = sqlx::query_as::<_, RestaurantSettings>(
        "SELECT restaurant_name, address, phone, email, receipt_footer, updated_at::text AS updated_at
         FROM restaurant_settings WHERE singleton_id = 1",
    )
    .fetch_one(&state.db).await.map_err(|error| {
        tracing::error!(?error, "failed to load restaurant settings");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    Ok(Json(settings))
}


#[derive(Serialize, FromRow)]
struct EmailDeliverySettings {
    enabled: bool,
    recipient_email: String,
    send_time: String,
    timezone_name: String,
    smtp_host: String,
    smtp_port: i32,
    smtp_username: String,
    sender_email: String,
    smtp_security: String,
    updated_at: String,
}

#[derive(Deserialize)]
struct UpdateEmailDeliverySettings {
    enabled: bool,
    recipient_email: String,
    send_time: String,
    smtp_host: String,
    smtp_port: i32,
    smtp_username: String,
    sender_email: String,
    smtp_security: String,
}

#[derive(Serialize, FromRow)]
struct EmailDeliveryJob {
    id: Uuid,
    business_date: String,
    recipient_email: String,
    status: String,
    attempt_count: i32,
    next_attempt_at: String,
    sent_at: Option<String>,
    last_error: Option<String>,
    created_at: String,
}

async fn get_email_delivery_settings(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<EmailDeliverySettings>, StatusCode> {
    require_owner(&state, &headers).await?;
    let settings = sqlx::query_as::<_, EmailDeliverySettings>(
        "SELECT enabled, recipient_email, to_char(send_time, 'HH24:MI') AS send_time,
                timezone_name, smtp_host, smtp_port, smtp_username, sender_email,
                smtp_security, updated_at::text AS updated_at
         FROM email_delivery_settings WHERE singleton_id = 1"
    ).fetch_one(&state.db).await.map_err(|error| {
        tracing::error!(?error, "failed to load email delivery settings");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    Ok(Json(settings))
}

async fn update_email_delivery_settings(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<UpdateEmailDeliverySettings>,
) -> Result<Json<EmailDeliverySettings>, StatusCode> {
    let owner = require_owner(&state, &headers).await?;
    let recipient = request.recipient_email.trim().to_lowercase();
    let time = request.send_time.trim();
    let valid_email = recipient.len() <= 254
        && recipient.contains('@')
        && !recipient.chars().any(char::is_whitespace)
        && recipient.rsplit_once('@').map(|(local, domain)| {
            !local.is_empty() && domain.contains('.') && !domain.starts_with('.') && !domain.ends_with('.')
        }).unwrap_or(false);
    let valid_time = time.len() == 5
        && time.as_bytes()[2] == b':'
        && time.as_bytes().iter().enumerate().all(|(i, b)| {
            matches!(i, 2) || b.is_ascii_digit()
        })
        && time[0..2].parse::<u8>().map(|h| h < 24).unwrap_or(false)
        && time[3..5].parse::<u8>().map(|m| m < 60).unwrap_or(false);
    let smtp_host = request.smtp_host.trim().to_lowercase();
    let smtp_username = request.smtp_username.trim();
    let sender_email = request.sender_email.trim().to_lowercase();
    let smtp_security = request.smtp_security.trim().to_lowercase();
    let smtp_configured = !smtp_host.is_empty() || !smtp_username.is_empty() || !sender_email.is_empty();
    let valid_sender = sender_email.len() <= 254 && sender_email.contains('@')
        && !sender_email.chars().any(char::is_whitespace)
        && sender_email.rsplit_once('@').map(|(local, domain)| !local.is_empty()
            && domain.contains('.') && !domain.starts_with('.') && !domain.ends_with('.')).unwrap_or(false);
    if request.enabled && (!valid_email || !valid_time) {
        return Err(StatusCode::BAD_REQUEST);
    }
    if !request.enabled && (!recipient.is_empty() && !valid_email || !valid_time) {
        return Err(StatusCode::BAD_REQUEST);
    }
    if smtp_configured && (smtp_host.len() > 253 || smtp_username.len() > 254
        || !valid_sender || !(1..=65535).contains(&request.smtp_port)
        || !matches!(smtp_security.as_str(), "starttls" | "tls")
        || smtp_host.contains('/') || smtp_host.contains('@') || smtp_host.chars().any(char::is_whitespace)) {
        return Err(StatusCode::BAD_REQUEST);
    }
    if request.enabled && !smtp_configured {
        return Err(StatusCode::PRECONDITION_FAILED);
    }
    let mut tx = state.db.begin().await.map_err(|error| {
        tracing::error!(?error, "failed to begin email settings update");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    let settings = sqlx::query_as::<_, EmailDeliverySettings>(
        "UPDATE email_delivery_settings
         SET enabled=$1, recipient_email=$2, send_time=$3::time,
             smtp_host=$4, smtp_port=$5, smtp_username=$6, sender_email=$7,
             smtp_security=$8, updated_by=$9, updated_at=NOW()
         WHERE singleton_id=1
         RETURNING enabled, recipient_email, to_char(send_time, 'HH24:MI') AS send_time,
                   timezone_name, smtp_host, smtp_port, smtp_username, sender_email,
                   smtp_security, updated_at::text AS updated_at"
    ).bind(request.enabled).bind(&recipient).bind(time)
      .bind(&smtp_host).bind(request.smtp_port).bind(&smtp_username)
      .bind(&sender_email).bind(&smtp_security).bind(owner.id)
      .fetch_one(&mut *tx).await.map_err(|error| {
        tracing::error!(?error, "failed to update email delivery settings");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    sqlx::query(
        "INSERT INTO audit_logs(actor_id, action, entity_type, details)
         VALUES($1, 'settings.email_delivery.updated', 'email_delivery_settings', $2)"
    ).bind(owner.id).bind(serde_json::json!({
        "enabled": request.enabled,
        "recipient_email": recipient,
        "send_time": time,
        "smtp_host": smtp_host,
        "smtp_port": request.smtp_port,
        "smtp_username": smtp_username,
        "sender_email": sender_email,
        "smtp_security": smtp_security,
        "timezone": "Asia/Colombo"
    })).execute(&mut *tx).await.map_err(|error| {
        tracing::error!(?error, "failed to audit email delivery settings");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    tx.commit().await.map_err(|error| {
        tracing::error!(?error, "failed to commit email delivery settings");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    Ok(Json(settings))
}

async fn list_email_delivery_jobs(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<EmailDeliveryJob>>, StatusCode> {
    require_owner(&state, &headers).await?;
    let jobs = sqlx::query_as::<_, EmailDeliveryJob>(
        "SELECT id, business_date::text AS business_date, recipient_email, status,
                attempt_count, next_attempt_at::text AS next_attempt_at,
                sent_at::text AS sent_at, last_error, created_at::text AS created_at
         FROM email_delivery_jobs ORDER BY created_at DESC LIMIT 50"
    ).fetch_all(&state.db).await.map_err(|error| {
        tracing::error!(?error, "failed to load email delivery history");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    Ok(Json(jobs))
}

async fn update_restaurant_settings(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<UpdateRestaurantSettings>,
) -> Result<Json<RestaurantSettings>, StatusCode> {
    let owner = require_owner(&state, &headers).await?;
    let restaurant_name=request.restaurant_name.trim();
    let address=request.address.trim();
    let phone=request.phone.trim();
    let email=request.email.trim().to_lowercase();
    let receipt_footer=request.receipt_footer.trim();
    if restaurant_name.is_empty() || restaurant_name.len()>120 || address.len()>500
        || phone.len()>40 || email.len()>254 || receipt_footer.len()>300
        || (!email.is_empty() && (!email.contains('@') || email.chars().any(char::is_whitespace))) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let mut tx=state.db.begin().await.map_err(|error|{
        tracing::error!(?error,"failed to begin restaurant settings update");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    let settings=sqlx::query_as::<_,RestaurantSettings>(
        "UPDATE restaurant_settings SET restaurant_name=$1,address=$2,phone=$3,email=$4,receipt_footer=$5,
         updated_by=$6,updated_at=NOW() WHERE singleton_id=1
         RETURNING restaurant_name,address,phone,email,receipt_footer,updated_at::text AS updated_at"
    ).bind(restaurant_name).bind(address).bind(phone).bind(&email).bind(receipt_footer).bind(owner.id)
      .fetch_one(&mut *tx).await.map_err(|error|{
        tracing::error!(?error,"failed to update restaurant settings");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    sqlx::query("INSERT INTO audit_logs(actor_id,action,entity_type,details) VALUES($1,'settings.restaurant.updated','settings',$2)")
        .bind(owner.id).bind(serde_json::json!({"restaurant_name":restaurant_name}))
        .execute(&mut *tx).await.map_err(|error|{
            tracing::error!(?error,"failed to audit settings update");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;
    tx.commit().await.map_err(|error|{
        tracing::error!(?error,"failed to commit restaurant settings");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    Ok(Json(settings))
}

fn database_connection_parts() -> Result<(String,String,String,String,String),StatusCode> {
    let url=env::var("DATABASE_URL").map_err(|_|StatusCode::SERVICE_UNAVAILABLE)?;
    let (_,rest)=url.split_once("://").ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let (credentials,host_and_db)=rest.split_once('@').ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let (username,password)=credentials.split_once(':').ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let (host_port,database)=host_and_db.split_once('/').ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let (host,port)=host_port.rsplit_once(':').ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    if [username,password,host,port,database].iter().any(|part|part.is_empty()) {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }
    Ok((username.to_string(),password.to_string(),host.to_string(),port.to_string(),database.split('?').next().unwrap_or(database).to_string()))
}

fn find_postgres_tool(name:&str)->Option<std::path::PathBuf>{
    if let Ok(path)=std::env::var("PATH") {
        for folder in std::env::split_paths(&path) {
            let candidate=folder.join(if cfg!(windows){format!("{name}.exe")}else{name.to_string()});
            if candidate.is_file(){return Some(candidate);}
        }
    }
    #[cfg(windows)]
    if let Ok(program_files)=env::var("ProgramFiles") {
        if let Ok(versions)=std::fs::read_dir(std::path::Path::new(&program_files).join("PostgreSQL")) {
            let mut folders=versions.filter_map(Result::ok).map(|entry|entry.path()).collect::<Vec<_>>();
            folders.sort();
            folders.reverse();
            for folder in folders {
                let candidate=folder.join("bin").join(format!("{name}.exe"));
                if candidate.is_file(){return Some(candidate);}
            }
        }
    }
    None
}

async fn system_diagnostics(
    State(state):State<AppState>,
    headers:HeaderMap,
)->Result<Json<SystemDiagnostics>,StatusCode>{
    require_owner(&state,&headers).await?;
    let (database_name,server_version,schema_version)=sqlx::query_as::<_,(String,String,i64)>(
        "SELECT current_database(),current_setting('server_version'),
         COALESCE((SELECT MAX(version) FROM _sqlx_migrations),0)::bigint"
    ).fetch_one(&state.db).await.map_err(|error|{
        tracing::error!(?error,"failed to collect database diagnostics");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    Ok(Json(SystemDiagnostics{
        database_name,server_version,schema_version,
        api_host:env::var("FDORA_API_HOST").unwrap_or_else(|_|"127.0.0.1".to_string()),
        pg_dump_available:find_postgres_tool("pg_dump").is_some(),
        pg_restore_available:find_postgres_tool("pg_restore").is_some(),
    }))
}

fn perform_database_backup() -> Result<BackupCreated,StatusCode>{
    let pg_dump=find_postgres_tool("pg_dump").ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let (username,password,host,port,database)=database_connection_parts()?;
    let profile=env::var("USERPROFILE").or_else(|_|env::var("HOME")).map_err(|_|StatusCode::INTERNAL_SERVER_ERROR)?;
    let backup_dir=std::path::PathBuf::from(profile).join("Documents").join("F DORA Backups");
    std::fs::create_dir_all(&backup_dir).map_err(|error|{
        tracing::error!(?error,"failed to create backup directory");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    let epoch=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|_|StatusCode::INTERNAL_SERVER_ERROR)?.as_secs();
    let filename=format!("fdora-backup-{epoch}-{}.dump",random_secret(6));
    let path=backup_dir.join(&filename);
    let result=std::process::Command::new(pg_dump)
        .arg("--format=custom").arg("--no-owner").arg("--no-acl")
        .arg("--host").arg(host).arg("--port").arg(port)
        .arg("--username").arg(username).arg("--dbname").arg(database)
        .arg("--file").arg(&path)
        .env("PGPASSWORD",password)
        .output().map_err(|error|{
            tracing::error!(?error,"could not start pg_dump");
            StatusCode::SERVICE_UNAVAILABLE
        })?;
    if !result.status.success(){
        let _=std::fs::remove_file(&path);
        tracing::error!(stderr=%String::from_utf8_lossy(&result.stderr),"pg_dump failed");
        return Err(StatusCode::INTERNAL_SERVER_ERROR);
    }
    let pg_restore=match find_postgres_tool("pg_restore"){Some(path)=>path,None=>{let _=std::fs::remove_file(&path);return Err(StatusCode::SERVICE_UNAVAILABLE);}};
    let verification=std::process::Command::new(pg_restore).arg("--list").arg(&path).output()
        .map_err(|error|{
            tracing::error!(?error,"could not verify PostgreSQL backup archive");
            StatusCode::SERVICE_UNAVAILABLE
        })?;
    if !verification.status.success() {
        let _=std::fs::remove_file(&path);
        tracing::error!(stderr=%String::from_utf8_lossy(&verification.stderr),"new PostgreSQL backup failed archive verification");
        return Err(StatusCode::INTERNAL_SERVER_ERROR);
    }
    let metadata=std::fs::metadata(&path).map_err(|_|StatusCode::INTERNAL_SERVER_ERROR)?;
    if metadata.len()==0 {let _=std::fs::remove_file(&path);return Err(StatusCode::INTERNAL_SERVER_ERROR);}

    // Hash the completed archive in bounded chunks so large restaurant databases
    // do not need to be loaded entirely into memory.
    let mut archive=std::fs::File::open(&path).map_err(|error|{
        tracing::error!(?error,"could not open completed backup for checksum");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    let mut hasher=Sha256::new();
    let mut buffer=[0_u8;64*1024];
    loop {
        let bytes=archive.read(&mut buffer).map_err(|error|{
            tracing::error!(?error,"could not read completed backup for checksum");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;
        if bytes==0 {break;}
        hasher.update(&buffer[..bytes]);
    }
    let sha256=format!("{:x}",hasher.finalize());
    let checksum_path=path.with_file_name(format!("{filename}.sha256"));
    let checksum_contents=format!("{sha256}  {filename}\n");
    if let Err(error)=std::fs::write(&checksum_path,checksum_contents) {
        let _=std::fs::remove_file(&path);
        tracing::error!(?error,"could not write backup checksum sidecar");
        return Err(StatusCode::INTERNAL_SERVER_ERROR);
    }
    Ok(BackupCreated{filename,path:path.to_string_lossy().into_owned(),size_bytes:metadata.len(),sha256,created_at_epoch:epoch})
}

async fn create_database_backup(
    State(state):State<AppState>,
    headers:HeaderMap,
)->Result<Json<BackupCreated>,StatusCode>{
    let owner=require_owner(&state,&headers).await?;
    let backup=tokio::task::spawn_blocking(perform_database_backup).await
        .map_err(|error|{
            tracing::error!(?error,"backup worker failed");
            StatusCode::INTERNAL_SERVER_ERROR
        })??;
    if let Err(error)=sqlx::query(
        "INSERT INTO audit_logs(actor_id,action,entity_type,details) VALUES($1,'database.backup.created','backup',$2)"
    ).bind(owner.id).bind(serde_json::json!({"filename":backup.filename.clone(),"size_bytes":backup.size_bytes,"sha256":backup.sha256.clone()}))
      .execute(&state.db).await {
        tracing::warn!(?error,"backup was created but its audit event could not be saved");
    }
    Ok(Json(backup))
}


async fn reports(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(range): Query<ReportRange>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let user = authenticated_user(&state, &headers).await?;
    if user.must_change_password || !matches!(user.role.as_str(), "owner" | "cashier") {
        return Err(StatusCode::FORBIDDEN);
    }

    let from = range.from.as_deref().unwrap_or("2000-01-01");
    let to = range.to.as_deref().unwrap_or("2999-12-31");
    if !valid_report_date(from) || !valid_report_date(to) || from > to {
        return Err(StatusCode::BAD_REQUEST);
    }
    let dates_are_valid: bool = sqlx::query_scalar("SELECT $1::date <= $2::date")
        .bind(from).bind(to).fetch_one(&state.db).await
        .map_err(|_| StatusCode::BAD_REQUEST)?;
    if !dates_are_valid { return Err(StatusCode::BAD_REQUEST); }

    let payload = report_payload(&state.db, from, to).await?;
    Ok(Json(payload))
}

/// Shared report builder: used by the /api/v1/reports endpoint and by the
/// scheduled daily-report email worker (services/api/src/email.rs).
pub(crate) async fn report_payload(
    db: &PgPool,
    from: &str,
    to: &str,
) -> Result<serde_json::Value, StatusCode> {

    let summary = sqlx::query_scalar::<_, serde_json::Value>(
        "WITH paid AS (
            SELECT b.id, b.total_amount, o.type::text AS order_type, p.method::text AS method
            FROM bills b
            JOIN orders o ON o.id = b.order_id
            JOIN payments p ON p.bill_id = b.id
            WHERE b.status = 'issued' AND p.status = 'paid'
              AND (p.paid_at AT TIME ZONE 'Asia/Colombo')::date BETWEEN $1::date AND $2::date
        ), expense_totals AS (
            SELECT COALESCE(SUM(amount), 0) AS total
            FROM expenses
            WHERE status = 'active'
              AND (recorded_at AT TIME ZONE 'Asia/Colombo')::date BETWEEN $1::date AND $2::date
        )
        SELECT jsonb_build_object(
            'sales', COALESCE((SELECT SUM(total_amount) FROM paid), 0)::numeric(14,2)::text,
            'bill_count', (SELECT COUNT(*) FROM paid),
            'average_bill', COALESCE((SELECT AVG(total_amount) FROM paid), 0)::numeric(14,2)::text,
            'expenses', (SELECT total FROM expense_totals)::numeric(14,2)::text,
            'sales_less_expenses',
                (COALESCE((SELECT SUM(total_amount) FROM paid), 0) - (SELECT total FROM expense_totals))::numeric(14,2)::text
        )",
    )
    .bind(from).bind(to).fetch_one(db).await.map_err(|error| {
        tracing::error!(?error, "failed to calculate report summary");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;

    let daily = sqlx::query_scalar::<_, serde_json::Value>(
        "SELECT COALESCE(jsonb_agg(jsonb_build_object(
            'date', day::text, 'sales', sales::numeric(14,2)::text, 'bills', bills
        ) ORDER BY day), '[]'::jsonb)
        FROM (
            SELECT (p.paid_at AT TIME ZONE 'Asia/Colombo')::date AS day,
                   SUM(b.total_amount) AS sales, COUNT(DISTINCT b.id)::bigint AS bills
            FROM bills b JOIN payments p ON p.bill_id=b.id
            WHERE b.status='issued' AND p.status='paid'
              AND (p.paid_at AT TIME ZONE 'Asia/Colombo')::date BETWEEN $1::date AND $2::date
            GROUP BY day
        ) daily_sales",
    ).bind(from).bind(to).fetch_one(db).await.map_err(|error| {
        tracing::error!(?error, "failed to calculate daily sales report");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;

    let payment_breakdown = sqlx::query_scalar::<_, serde_json::Value>(
        "SELECT COALESCE(jsonb_agg(jsonb_build_object(
            'method', method, 'amount', amount::numeric(14,2)::text, 'transactions', transactions
        ) ORDER BY method), '[]'::jsonb)
        FROM (
            SELECT p.method::text AS method, SUM(p.amount) AS amount, COUNT(*)::bigint AS transactions
            FROM payments p JOIN bills b ON b.id=p.bill_id
            WHERE b.status='issued' AND p.status='paid'
              AND (p.paid_at AT TIME ZONE 'Asia/Colombo')::date BETWEEN $1::date AND $2::date
            GROUP BY p.method
        ) methods",
    ).bind(from).bind(to).fetch_one(db).await.map_err(|error| {
        tracing::error!(?error, "failed to calculate payment breakdown");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;

    let service_breakdown = sqlx::query_scalar::<_, serde_json::Value>(
        "SELECT COALESCE(jsonb_agg(jsonb_build_object(
            'service', service, 'amount', amount::numeric(14,2)::text, 'bills', bills
        ) ORDER BY service), '[]'::jsonb)
        FROM (
            SELECT o.type::text AS service, SUM(b.total_amount) AS amount, COUNT(*)::bigint AS bills
            FROM bills b JOIN orders o ON o.id=b.order_id JOIN payments p ON p.bill_id=b.id
            WHERE b.status='issued' AND p.status='paid'
              AND (p.paid_at AT TIME ZONE 'Asia/Colombo')::date BETWEEN $1::date AND $2::date
            GROUP BY o.type
        ) services",
    ).bind(from).bind(to).fetch_one(db).await.map_err(|error| {
        tracing::error!(?error, "failed to calculate service breakdown");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;

    let expense_breakdown = sqlx::query_scalar::<_, serde_json::Value>(
        "SELECT COALESCE(jsonb_agg(jsonb_build_object(
            'category', category, 'amount', amount::numeric(14,2)::text, 'records', records
        ) ORDER BY amount DESC), '[]'::jsonb)
        FROM (
            SELECT category, SUM(amount) AS amount, COUNT(*)::bigint AS records
            FROM expenses
            WHERE status='active'
              AND (recorded_at AT TIME ZONE 'Asia/Colombo')::date BETWEEN $1::date AND $2::date
            GROUP BY category
        ) categories",
    ).bind(from).bind(to).fetch_one(db).await.map_err(|error| {
        tracing::error!(?error, "failed to calculate expense breakdown");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;

    let cash_sessions = sqlx::query_scalar::<_, serde_json::Value>(
        "SELECT COALESCE(jsonb_agg(jsonb_build_object(
            'business_date', cs.business_date::text,
            'opening_cash', cs.opening_cash::numeric(14,2)::text,
            'cash_sales', COALESCE((
                SELECT SUM(p.amount) FROM payments p
                WHERE p.cash_session_id=cs.id AND p.method='cash' AND p.status='paid'
            ),0)::numeric(14,2)::text,
            'cash_expenses', COALESCE((
                SELECT SUM(e.amount) FROM expenses e
                WHERE e.cash_session_id=cs.id AND e.method='cash' AND e.status='active'
            ),0)::numeric(14,2)::text,
            'expected_closing_cash', COALESCE(
                cs.expected_closing_cash,
                cs.opening_cash
                  + COALESCE((SELECT SUM(p.amount) FROM payments p WHERE p.cash_session_id=cs.id AND p.method='cash' AND p.status='paid'),0)
                  - COALESCE((SELECT SUM(e.amount) FROM expenses e WHERE e.cash_session_id=cs.id AND e.method='cash' AND e.status='active'),0)
            )::numeric(14,2)::text,
            'actual_closing_cash', cs.actual_closing_cash::numeric(14,2)::text,
            'variance', cs.variance::numeric(14,2)::text,
            'closed_at', cs.closed_at::text
        ) ORDER BY cs.business_date DESC), '[]'::jsonb)
        FROM cash_sessions cs
        WHERE cs.business_date BETWEEN $1::date AND $2::date",
    ).bind(from).bind(to).fetch_one(db).await.map_err(|error| {
        tracing::error!(?error, "failed to load cash closing history");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;

    Ok(serde_json::json!({
        "from": from,
        "to": to,
        "timezone": "Asia/Colombo",
        "summary": summary,
        "daily": daily,
        "payment_breakdown": payment_breakdown,
        "service_breakdown": service_breakdown,
        "expense_breakdown": expense_breakdown,
        "cash_sessions": cash_sessions,
        "profit_note": "Sales less recorded expenses is an operating estimate, not net profit. Ingredient costs, payroll and other unrecorded costs are not included."
    }))
}

fn valid_cash_amount(value: &str) -> bool {
    let value = value.trim();
    if value.is_empty() || value.len() > 13 { return false; }
    let mut parts = value.split('.');
    let whole = parts.next().unwrap_or_default();
    let fraction = parts.next();
    if parts.next().is_some() || whole.is_empty() || !whole.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    if whole.len() > 10 { return false; }
    match fraction {
        Some(part) => !part.is_empty() && part.len() <= 2 && part.chars().all(|c| c.is_ascii_digit()),
        None => true,
    }
}

async fn preview_order_bill(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(order_id): Path<Uuid>,
) -> Result<Json<BillPreviewResponse>, StatusCode> {
    let user = authenticated_user(&state, &headers).await?;
    if user.must_change_password { return Err(StatusCode::FORBIDDEN); }
    let order = sqlx::query_as::<_, (i64, String, Option<String>, String, String)>(
        "SELECT o.order_number, o.type::text, t.table_number, o.status::text,          COALESCE(SUM(oi.quantity * oi.unit_price_snapshot) FILTER (WHERE oi.is_voided = FALSE), 0)::numeric(12,2)::text          FROM orders o LEFT JOIN dining_tables t ON t.id=o.table_id          LEFT JOIN order_items oi ON oi.order_id=o.id WHERE o.id=$1          GROUP BY o.id,t.table_number",
    ).bind(order_id).fetch_optional(&state.db).await
      .map_err(|error| { tracing::error!(?error, "bill preview lookup failed"); StatusCode::INTERNAL_SERVER_ERROR })?
      .ok_or(StatusCode::NOT_FOUND)?;
    if !matches!(order.3.as_str(), "open"|"submitted"|"preparing"|"ready"|"served") {
        return Err(StatusCode::CONFLICT);
    }
    let items = sqlx::query_as::<_, BillLineResponse>(
        "SELECT product_name_snapshot AS product_name, quantity::text AS quantity,          unit_price_snapshot::numeric(12,2)::text AS unit_price,          (quantity * unit_price_snapshot)::numeric(12,2)::text AS line_total          FROM order_items WHERE order_id=$1 AND is_voided=FALSE ORDER BY added_at, id",
    ).bind(order_id).fetch_all(&state.db).await
      .map_err(|error| { tracing::error!(?error, "bill items lookup failed"); StatusCode::INTERNAL_SERVER_ERROR })?;
    if items.is_empty() { return Err(StatusCode::BAD_REQUEST); }
    Ok(Json(BillPreviewResponse {
        order_id, order_number: order.0, order_type: order.1, table_number: order.2,
        status: order.3, subtotal: order.4, items,
    }))
}

async fn pay_order_cash(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(order_id): Path<Uuid>,
    Json(request): Json<CashPaymentRequest>,
) -> Result<(StatusCode, Json<PaymentResponse>), StatusCode> {
    let user = authenticated_user(&state, &headers).await?;
    if user.must_change_password || !matches!(user.role.as_str(), "owner"|"cashier") {
        return Err(StatusCode::FORBIDDEN);
    }
    let received = request.amount_received.trim();
    if !valid_cash_amount(received) { return Err(StatusCode::BAD_REQUEST); }

    let mut tx = state.db.begin().await.map_err(|error| {
        tracing::error!(?error, "failed to begin payment transaction");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    let order = sqlx::query_as::<_, (i64, String, Option<String>, String)>(
        "SELECT o.order_number, o.type::text, t.table_number, o.status::text          FROM orders o LEFT JOIN dining_tables t ON t.id=o.table_id WHERE o.id=$1 FOR UPDATE OF o",
    ).bind(order_id).fetch_optional(&mut *tx).await
      .map_err(|error| { tracing::error!(?error, "failed to lock order for payment"); StatusCode::INTERNAL_SERVER_ERROR })?
      .ok_or(StatusCode::NOT_FOUND)?;
    if !matches!(order.3.as_str(), "open"|"submitted"|"preparing"|"ready"|"served") {
        return Err(StatusCode::CONFLICT);
    }
    let totals = sqlx::query_as::<_, (String, i64)>(
        "SELECT COALESCE(SUM(quantity * unit_price_snapshot) FILTER (WHERE is_voided=FALSE),0)::numeric(12,2)::text,          COUNT(*) FILTER (WHERE is_voided=FALSE) FROM order_items WHERE order_id=$1",
    ).bind(order_id).fetch_one(&mut *tx).await
      .map_err(|error| { tracing::error!(?error, "failed to calculate order total"); StatusCode::INTERNAL_SERVER_ERROR })?;
    if totals.1 == 0 { return Err(StatusCode::BAD_REQUEST); }
    let cash_session_id: Uuid = sqlx::query_scalar(
        "SELECT id FROM cash_sessions WHERE closed_at IS NULL FOR UPDATE",
    ).fetch_optional(&mut *tx).await.map_err(|error| {
        tracing::error!(?error, "failed to lock active cash register for payment");
        StatusCode::INTERNAL_SERVER_ERROR
    })?.ok_or(StatusCode::CONFLICT)?;
    let receipt_items = sqlx::query_as::<_, BillLineResponse>(
        "SELECT product_name_snapshot AS product_name, quantity::text AS quantity, unit_price_snapshot::numeric(12,2)::text AS unit_price, (quantity * unit_price_snapshot)::numeric(12,2)::text AS line_total FROM order_items WHERE order_id=$1 AND is_voided=FALSE ORDER BY added_at, id",
    ).bind(order_id).fetch_all(&mut *tx).await
      .map_err(|error| { tracing::error!(?error, "failed to load receipt items"); StatusCode::INTERNAL_SERVER_ERROR })?;
    let enough: bool = sqlx::query_scalar("SELECT $1::numeric >= $2::numeric")
        .bind(received).bind(&totals.0).fetch_one(&mut *tx).await
        .map_err(|error| { tracing::error!(?error, "cash amount comparison failed"); StatusCode::BAD_REQUEST })?;
    if !enough { return Err(StatusCode::PAYMENT_REQUIRED); }

    let (bill_id, bill_number): (Uuid, i64) = sqlx::query_as(
        "INSERT INTO bills(order_id,subtotal,discount_amount,total_amount,created_by)          VALUES($1,$2::numeric,0,$2::numeric,$3) RETURNING id,bill_number",
    ).bind(order_id).bind(&totals.0).bind(user.id)
      .fetch_one(&mut *tx).await
      .map_err(|error| { tracing::error!(?error, "failed to create bill"); StatusCode::INTERNAL_SERVER_ERROR })?;
    let change: String = sqlx::query_scalar(
        "SELECT ($1::numeric - $2::numeric)::numeric(12,2)::text",
    ).bind(received).bind(&totals.0).fetch_one(&mut *tx).await
      .map_err(|error| { tracing::error!(?error, "failed to calculate cash change"); StatusCode::INTERNAL_SERVER_ERROR })?;
    sqlx::query(
        "INSERT INTO payments(bill_id,method,amount,amount_received,change_given,recorded_by,cash_session_id)          VALUES($1,'cash',$2::numeric,$3::numeric,$4::numeric,$5,$6)",
    ).bind(bill_id).bind(&totals.0).bind(received).bind(&change).bind(user.id).bind(cash_session_id)
      .execute(&mut *tx).await
      .map_err(|error| { tracing::error!(?error, "failed to record cash payment"); StatusCode::INTERNAL_SERVER_ERROR })?;
    sqlx::query("UPDATE orders SET status='completed', closed_at=NOW() WHERE id=$1")
        .bind(order_id).execute(&mut *tx).await
        .map_err(|error| { tracing::error!(?error, "failed to close paid order"); StatusCode::INTERNAL_SERVER_ERROR })?;
    sqlx::query("INSERT INTO audit_logs(actor_id,action,entity_type,entity_id,details) VALUES($1,'payment.cash_received','bill',$2,$3)")
        .bind(user.id).bind(bill_id).bind(serde_json::json!({
            "bill_number": bill_number, "order_number": order.0, "total": totals.0,
            "amount_received": received, "change_given": change, "method": "cash"
        })).execute(&mut *tx).await
        .map_err(|error| { tracing::error!(?error, "failed to audit payment"); StatusCode::INTERNAL_SERVER_ERROR })?;
    let receipt_profile=sqlx::query_as::<_,RestaurantSettings>(
        "SELECT restaurant_name,address,phone,email,receipt_footer,updated_at::text AS updated_at FROM restaurant_settings WHERE singleton_id=1"
    ).fetch_one(&mut *tx).await.map_err(|error|{
        tracing::error!(?error,"failed to load receipt branding before payment commit");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    tx.commit().await.map_err(|error| {
        tracing::error!(?error, "failed to commit payment");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    Ok((StatusCode::CREATED, Json(PaymentResponse {
        bill_id, bill_number, order_id, order_number: order.0, subtotal: totals.0.clone(),
        total_amount: totals.0, amount_received: received.to_string(), change_given: change,
        payment_method: "cash", restaurant_name:receipt_profile.restaurant_name,
        restaurant_address:receipt_profile.address,restaurant_phone:receipt_profile.phone,
        restaurant_email:receipt_profile.email,receipt_footer:receipt_profile.receipt_footer,
        items: receipt_items, message: "Payment recorded and order closed. The dining table is now available.",
    })))
}


async fn get_cash_session(
    State(state): State<AppState>, headers: HeaderMap,
) -> Result<Json<Option<CashSessionResponse>>, StatusCode> {
    let user = authenticated_user(&state, &headers).await?;
    if user.must_change_password || !matches!(user.role.as_str(), "owner"|"cashier") {
        return Err(StatusCode::FORBIDDEN);
    }
    let row = sqlx::query_as::<_, CashSessionResponse>(
        "SELECT cs.id,cs.business_date::text AS business_date, \
         cs.opening_cash::numeric(12,2)::text AS opening_cash, \
         COALESCE((SELECT SUM(p.amount) FROM payments p WHERE p.cash_session_id=cs.id AND p.method='cash' AND p.status='paid'),0)::numeric(12,2)::text AS cash_sales, \
         COALESCE((SELECT SUM(e.amount) FROM expenses e WHERE e.cash_session_id=cs.id AND e.method='cash' AND e.status='active'),0)::numeric(12,2)::text AS cash_expenses, \
         COALESCE(cs.expected_closing_cash, cs.opening_cash \
           + COALESCE((SELECT SUM(p.amount) FROM payments p WHERE p.cash_session_id=cs.id AND p.method='cash' AND p.status='paid'),0) \
           - COALESCE((SELECT SUM(e.amount) FROM expenses e WHERE e.cash_session_id=cs.id AND e.method='cash' AND e.status='active'),0))::numeric(12,2)::text AS expected_closing_cash, \
         u.display_name AS opened_by,cs.opened_at::text AS opened_at, \
         cu.display_name AS closed_by,cs.actual_closing_cash::numeric(12,2)::text AS actual_closing_cash, \
         cs.variance::numeric(12,2)::text AS variance,cs.closed_at::text AS closed_at \
         FROM cash_sessions cs JOIN users u ON u.id=cs.opened_by LEFT JOIN users cu ON cu.id=cs.closed_by \
         ORDER BY cs.business_date DESC,cs.opened_at DESC LIMIT 1",
    ).fetch_optional(&state.db).await.map_err(|error| {
        tracing::error!(?error, "failed to load cash register session");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    Ok(Json(row))
}

async fn open_cash_session(
    State(state): State<AppState>, headers: HeaderMap,
    Json(request): Json<OpenCashSessionRequest>,
) -> Result<(StatusCode, Json<CashSessionResponse>), StatusCode> {
    let user = authenticated_user(&state, &headers).await?;
    if user.must_change_password || !matches!(user.role.as_str(), "owner"|"cashier") {
        return Err(StatusCode::FORBIDDEN);
    }
    if !valid_cash_amount(&request.opening_cash) { return Err(StatusCode::BAD_REQUEST); }
    let mut tx = state.db.begin().await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let open_exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM cash_sessions WHERE closed_at IS NULL)",
    ).fetch_one(&mut *tx).await.map_err(|error| {
        tracing::error!(?error, "failed to check open cash register");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    if open_exists { return Err(StatusCode::CONFLICT); }
    let session_id: Uuid = sqlx::query_scalar(
        "INSERT INTO cash_sessions(opened_by,opening_cash,business_date) \
         VALUES($1,$2::numeric,(NOW() AT TIME ZONE 'Asia/Colombo')::date) RETURNING id",
    ).bind(user.id).bind(request.opening_cash.trim()).fetch_one(&mut *tx).await.map_err(|error| {
        if error.to_string().to_lowercase().contains("unique") { StatusCode::CONFLICT }
        else { tracing::error!(?error, "failed to open cash register"); StatusCode::INTERNAL_SERVER_ERROR }
    })?;
    sqlx::query("INSERT INTO audit_logs(actor_id,action,entity_type,entity_id,details) VALUES($1,'cash_session.opened','cash_session',$2,$3)")
        .bind(user.id).bind(session_id).bind(serde_json::json!({"opening_cash":request.opening_cash.trim()}))
        .execute(&mut *tx).await.map_err(|error| {
            tracing::error!(?error, "failed to audit cash register opening");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;
    tx.commit().await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let row = sqlx::query_as::<_, CashSessionResponse>(
        "SELECT cs.id,cs.business_date::text AS business_date,cs.opening_cash::numeric(12,2)::text AS opening_cash, \
         '0.00'::text AS cash_sales,'0.00'::text AS cash_expenses,cs.opening_cash::numeric(12,2)::text AS expected_closing_cash, \
         u.display_name AS opened_by,cs.opened_at::text AS opened_at,NULL::text AS closed_by,NULL::text AS actual_closing_cash, \
         NULL::text AS variance,NULL::text AS closed_at FROM cash_sessions cs JOIN users u ON u.id=cs.opened_by WHERE cs.id=$1",
    ).bind(session_id).fetch_one(&state.db).await.map_err(|error| {
        tracing::error!(?error, "failed to load newly opened cash register");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    Ok((StatusCode::CREATED, Json(row)))
}

async fn close_cash_session(
    State(state): State<AppState>, headers: HeaderMap, Path(session_id): Path<Uuid>,
    Json(request): Json<CloseCashSessionRequest>,
) -> Result<Json<CashSessionResponse>, StatusCode> {
    let user = authenticated_user(&state, &headers).await?;
    if user.must_change_password || !matches!(user.role.as_str(), "owner"|"cashier") {
        return Err(StatusCode::FORBIDDEN);
    }
    if !valid_cash_amount(&request.actual_closing_cash) { return Err(StatusCode::BAD_REQUEST); }
    let mut tx = state.db.begin().await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let session = sqlx::query_as::<_, (String, String, Option<String>)>(
        "SELECT opening_cash::numeric(12,2)::text,business_date::text,closed_at::text \
         FROM cash_sessions WHERE id=$1 FOR UPDATE",
    ).bind(session_id).fetch_optional(&mut *tx).await.map_err(|error| {
        tracing::error!(?error, "failed to lock cash session for closing");
        StatusCode::INTERNAL_SERVER_ERROR
    })?.ok_or(StatusCode::NOT_FOUND)?;
    if session.2.is_some() { return Err(StatusCode::CONFLICT); }
    let cash_sales: String = sqlx::query_scalar(
        "SELECT COALESCE(SUM(amount),0)::numeric(12,2)::text FROM payments \
         WHERE cash_session_id=$1 AND method='cash' AND status='paid'",
    ).bind(session_id).fetch_one(&mut *tx).await.map_err(|error| {
        tracing::error!(?error, "failed to total cash sales");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    let cash_expenses: String = sqlx::query_scalar(
        "SELECT COALESCE(SUM(amount),0)::numeric(12,2)::text FROM expenses \
         WHERE cash_session_id=$1 AND method='cash' AND status='active'",
    ).bind(session_id).fetch_one(&mut *tx).await.map_err(|error| {
        tracing::error!(?error, "failed to total cash expenses");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    let expected: String = sqlx::query_scalar(
        "SELECT ($1::numeric + $2::numeric - $3::numeric)::numeric(12,2)::text",
    ).bind(&session.0).bind(&cash_sales).bind(&cash_expenses).fetch_one(&mut *tx).await
      .map_err(|error| { tracing::error!(?error, "failed to calculate expected cash"); StatusCode::INTERNAL_SERVER_ERROR })?;
    let variance: String = sqlx::query_scalar(
        "SELECT ($1::numeric - $2::numeric)::numeric(12,2)::text",
    ).bind(request.actual_closing_cash.trim()).bind(&expected).fetch_one(&mut *tx).await
      .map_err(|error| { tracing::error!(?error, "failed to calculate cash variance"); StatusCode::INTERNAL_SERVER_ERROR })?;
    sqlx::query("UPDATE cash_sessions SET closed_by=$1,actual_closing_cash=$2::numeric,expected_closing_cash=$3::numeric,variance=$4::numeric,closed_at=NOW() WHERE id=$5")
        .bind(user.id).bind(request.actual_closing_cash.trim()).bind(&expected).bind(&variance).bind(session_id)
        .execute(&mut *tx).await.map_err(|error| {
            tracing::error!(?error, "failed to close cash session");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;
    sqlx::query("INSERT INTO audit_logs(actor_id,action,entity_type,entity_id,details) VALUES($1,'cash_session.closed','cash_session',$2,$3)")
        .bind(user.id).bind(session_id).bind(serde_json::json!({
            "business_date":session.1,"opening_cash":session.0,"cash_sales":cash_sales,
            "cash_expenses":cash_expenses,"expected_closing_cash":expected,
            "actual_closing_cash":request.actual_closing_cash.trim(),"variance":variance
        })).execute(&mut *tx).await.map_err(|error| {
            tracing::error!(?error, "failed to audit cash register closing");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;
    tx.commit().await.map_err(|error| {
        tracing::error!(?error, "failed to commit cash register closing");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    let row = sqlx::query_as::<_, CashSessionResponse>(
        "SELECT cs.id,cs.business_date::text AS business_date,cs.opening_cash::numeric(12,2)::text AS opening_cash, \
         $2::text AS cash_sales,$3::text AS cash_expenses,cs.expected_closing_cash::numeric(12,2)::text AS expected_closing_cash, \
         u.display_name AS opened_by,cs.opened_at::text AS opened_at,cu.display_name AS closed_by, \
         cs.actual_closing_cash::numeric(12,2)::text AS actual_closing_cash,cs.variance::numeric(12,2)::text AS variance, \
         cs.closed_at::text AS closed_at FROM cash_sessions cs JOIN users u ON u.id=cs.opened_by \
         LEFT JOIN users cu ON cu.id=cs.closed_by WHERE cs.id=$1",
    ).bind(session_id).bind(cash_sales).bind(cash_expenses).fetch_one(&state.db).await.map_err(|error| {
        tracing::error!(?error, "failed to load closed cash session");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    Ok(Json(row))
}

async fn list_tables(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<DiningTableResponse>>, StatusCode> {
    let user = authenticated_user(&state, &headers).await?;
    if user.must_change_password { return Err(StatusCode::FORBIDDEN); }
    let rows = sqlx::query_as::<_, DiningTableResponse>(
        "SELECT t.id, t.table_number, t.capacity, EXISTS (\
         SELECT 1 FROM orders o WHERE o.table_id = t.id \
         AND o.status IN ('open', 'submitted', 'preparing', 'ready', 'served')\
         ) AS is_occupied FROM dining_tables t \
         WHERE t.is_active = TRUE ORDER BY t.table_number",
    )
    .fetch_all(&state.db)
    .await
    .map_err(|error| {
        tracing::error!(?error, "failed to list dining tables");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    Ok(Json(rows))
}


#[derive(Serialize, FromRow)]
struct ExpenseCategoryResponse { id: Uuid, name: String }

#[derive(Deserialize)]
struct CreateExpenseCategoryRequest { name: String }

#[derive(Deserialize)]
struct CreateExpenseRequest {
    category_id: Uuid,
    description: String,
    amount: String,
    method: Option<String>,
    receipt_reference: Option<String>,
}

#[derive(Deserialize)]
struct CancelExpenseRequest { reason: String }

#[derive(Serialize, FromRow)]
struct ExpenseResponse {
    id: Uuid,
    expense_number: i64,
    category: String,
    description: String,
    amount: String,
    method: String,
    status: String,
    receipt_reference: Option<String>,
    recorded_by: String,
    recorded_at: String,
    cancelled_by: Option<String>,
    cancelled_at: Option<String>,
    cancellation_reason: Option<String>,
}

async fn list_expense_categories(
    State(state): State<AppState>, headers: HeaderMap,
) -> Result<Json<Vec<ExpenseCategoryResponse>>, StatusCode> {
    let user = authenticated_user(&state, &headers).await?;
    if user.must_change_password { return Err(StatusCode::FORBIDDEN); }
    let rows = sqlx::query_as::<_, ExpenseCategoryResponse>(
        "SELECT id, name FROM expense_categories WHERE is_active=TRUE ORDER BY name",
    ).fetch_all(&state.db).await.map_err(|error| {
        tracing::error!(?error, "failed to list expense categories");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    Ok(Json(rows))
}

async fn create_expense_category(
    State(state): State<AppState>, headers: HeaderMap,
    Json(request): Json<CreateExpenseCategoryRequest>,
) -> Result<(StatusCode, Json<ExpenseCategoryResponse>), StatusCode> {
    let owner = require_owner(&state, &headers).await?;
    let name = request.name.trim();
    if name.is_empty() || name.len() > 80 { return Err(StatusCode::BAD_REQUEST); }
    let mut tx = state.db.begin().await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let row = sqlx::query_as::<_, ExpenseCategoryResponse>(
        "INSERT INTO expense_categories(name) VALUES($1) RETURNING id,name",
    ).bind(name).fetch_one(&mut *tx).await.map_err(|error| {
        if error.to_string().to_lowercase().contains("unique") { StatusCode::CONFLICT }
        else { tracing::error!(?error, "failed to create expense category"); StatusCode::INTERNAL_SERVER_ERROR }
    })?;
    sqlx::query("INSERT INTO audit_logs(actor_id,action,entity_type,entity_id,details) VALUES($1,'expense_category.created','expense_category',$2,$3)")
        .bind(owner.id).bind(row.id).bind(serde_json::json!({"name":row.name}))
        .execute(&mut *tx).await.map_err(|error| {
            tracing::error!(?error, "failed to audit expense category");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;
    tx.commit().await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok((StatusCode::CREATED, Json(row)))
}

async fn list_expenses(
    State(state): State<AppState>, headers: HeaderMap,
) -> Result<Json<Vec<ExpenseResponse>>, StatusCode> {
    let user = authenticated_user(&state, &headers).await?;
    if user.must_change_password || !matches!(user.role.as_str(), "owner"|"cashier") {
        return Err(StatusCode::FORBIDDEN);
    }
    let rows = sqlx::query_as::<_, ExpenseResponse>(
        "SELECT e.id,e.expense_number,e.category,e.description,e.amount::numeric(12,2)::text AS amount,          e.method::text AS method,e.status::text AS status,e.receipt_reference,          u.display_name AS recorded_by,e.recorded_at::text AS recorded_at,          cu.display_name AS cancelled_by,e.cancelled_at::text AS cancelled_at,e.cancellation_reason          FROM expenses e JOIN users u ON u.id=e.recorded_by LEFT JOIN users cu ON cu.id=e.cancelled_by          ORDER BY e.recorded_at DESC,e.expense_number DESC LIMIT 1000",
    ).fetch_all(&state.db).await.map_err(|error| {
        tracing::error!(?error, "failed to list expenses");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    Ok(Json(rows))
}

async fn create_expense(
    State(state): State<AppState>, headers: HeaderMap,
    Json(request): Json<CreateExpenseRequest>,
) -> Result<(StatusCode, Json<ExpenseResponse>), StatusCode> {
    let user = authenticated_user(&state, &headers).await?;
    if user.must_change_password || !matches!(user.role.as_str(), "owner"|"cashier") {
        return Err(StatusCode::FORBIDDEN);
    }
    let description = request.description.trim();
    if description.is_empty() || description.len() > 1000 || !valid_cash_amount(&request.amount) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let amount = request.amount.trim().parse::<f64>().map_err(|_| StatusCode::BAD_REQUEST)?;
    if !amount.is_finite() || amount <= 0.0 { return Err(StatusCode::BAD_REQUEST); }
    let method = request.method.as_deref().unwrap_or("cash").trim().to_lowercase();
    if !matches!(method.as_str(), "cash"|"card"|"bank_transfer"|"other") { return Err(StatusCode::BAD_REQUEST); }
    let receipt = request.receipt_reference.as_deref().map(str::trim).filter(|v| !v.is_empty());
    if receipt.is_some_and(|v| v.len() > 160) { return Err(StatusCode::BAD_REQUEST); }
    let category: Option<String> = sqlx::query_scalar(
        "SELECT name FROM expense_categories WHERE id=$1 AND is_active=TRUE",
    ).bind(request.category_id).fetch_optional(&state.db).await.map_err(|error| {
        tracing::error!(?error, "expense category lookup failed");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    let category = category.ok_or(StatusCode::BAD_REQUEST)?;
    let mut tx = state.db.begin().await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let cash_session_id: Option<Uuid> = if method == "cash" {
        Some(sqlx::query_scalar(
            "SELECT id FROM cash_sessions WHERE closed_at IS NULL FOR UPDATE",
        ).fetch_optional(&mut *tx).await.map_err(|error| {
            tracing::error!(?error, "failed to lock active cash register for expense");
            StatusCode::INTERNAL_SERVER_ERROR
        })?.ok_or(StatusCode::CONFLICT)?)
    } else { None };
    let row = sqlx::query_as::<_, ExpenseResponse>(
        "INSERT INTO expenses(category,description,amount,method,receipt_reference,recorded_by,cash_session_id)          VALUES($1,$2,$3::numeric,$4::payment_method,$5,$6,$8)          RETURNING id,expense_number,category,description,amount::numeric(12,2)::text AS amount,          method::text AS method,status::text AS status,receipt_reference,$7::text AS recorded_by,          recorded_at::text AS recorded_at,NULL::text AS cancelled_by,NULL::text AS cancelled_at,NULL::text AS cancellation_reason",
    ).bind(&category).bind(description).bind(request.amount.trim()).bind(&method).bind(receipt).bind(user.id)
      .bind(&user.display_name).bind(cash_session_id).fetch_one(&mut *tx).await.map_err(|error| {
        tracing::error!(?error, "failed to record expense");
        StatusCode::INTERNAL_SERVER_ERROR
      })?;
    sqlx::query("INSERT INTO audit_logs(actor_id,action,entity_type,entity_id,details) VALUES($1,'expense.recorded','expense',$2,$3)")
        .bind(user.id).bind(row.id).bind(serde_json::json!({
            "expense_number":row.expense_number,"category":row.category,"amount":row.amount,
            "method":row.method,"receipt_reference":row.receipt_reference
        })).execute(&mut *tx).await.map_err(|error| {
            tracing::error!(?error, "failed to audit expense");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;
    tx.commit().await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok((StatusCode::CREATED, Json(row)))
}

async fn cancel_expense(
    State(state): State<AppState>, headers: HeaderMap, Path(expense_id): Path<Uuid>,
    Json(request): Json<CancelExpenseRequest>,
) -> Result<Json<MessageResponse>, StatusCode> {
    let owner = require_owner(&state, &headers).await?;
    let reason = request.reason.trim();
    if reason.len() < 5 || reason.len() > 500 { return Err(StatusCode::BAD_REQUEST); }
    let mut tx = state.db.begin().await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let expense: Option<(String, Option<Uuid>)> = sqlx::query_as(
        "SELECT status::text,cash_session_id FROM expenses WHERE id=$1 FOR UPDATE",
    ).bind(expense_id).fetch_optional(&mut *tx).await.map_err(|error| {
        tracing::error!(?error, "failed to lock expense for cancellation");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    let (status, cash_session_id) = expense.ok_or(StatusCode::NOT_FOUND)?;
    if status != "active" { return Err(StatusCode::CONFLICT); }
    if let Some(session_id) = cash_session_id {
        let session_closed: bool = sqlx::query_scalar(
            "SELECT closed_at IS NOT NULL FROM cash_sessions WHERE id=$1 FOR UPDATE",
        ).bind(session_id).fetch_one(&mut *tx).await.map_err(|error| {
            tracing::error!(?error, "failed to check cash session before expense cancellation");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;
        if session_closed { return Err(StatusCode::CONFLICT); }
    }
    sqlx::query("UPDATE expenses SET status='cancelled',cancelled_by=$1,cancelled_at=NOW(),cancellation_reason=$2 WHERE id=$3")
        .bind(owner.id).bind(reason).bind(expense_id).execute(&mut *tx).await.map_err(|error| {
            tracing::error!(?error, "failed to cancel expense");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;
    sqlx::query("INSERT INTO audit_logs(actor_id,action,entity_type,entity_id,details) VALUES($1,'expense.cancelled','expense',$2,$3)")
        .bind(owner.id).bind(expense_id).bind(serde_json::json!({"reason":reason}))
        .execute(&mut *tx).await.map_err(|error| {
            tracing::error!(?error, "failed to audit expense cancellation");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;
    tx.commit().await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(MessageResponse { message: "Expense cancelled and audit record saved." }))
}


#[derive(Deserialize)]
struct OpenCashSessionRequest { opening_cash: String }

#[derive(Deserialize)]
struct CloseCashSessionRequest { actual_closing_cash: String }

#[derive(Serialize, FromRow)]
struct CashSessionResponse {
    id: Uuid,
    business_date: String,
    opening_cash: String,
    cash_sales: String,
    cash_expenses: String,
    expected_closing_cash: String,
    opened_by: String,
    opened_at: String,
    closed_by: Option<String>,
    actual_closing_cash: Option<String>,
    variance: Option<String>,
    closed_at: Option<String>,
}

async fn connect_database() -> anyhow::Result<PgPool> {
    let database_url = env::var("DATABASE_URL")
        .expect("DATABASE_URL must be configured before starting F DORA API");
    let db = PgPoolOptions::new()
        .max_connections(10)
        .min_connections(1)
        .acquire_timeout(Duration::from_secs(5))
        .connect(&database_url)
        .await?;
    Ok(db)
}

fn print_json(value: &impl serde::Serialize) {
    println!("{}", serde_json::to_string(value).unwrap_or_else(|_| "{}".into()));
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();

    let first_argument = env::args().nth(1);
    match first_argument.as_deref() {
        // Single-pass delivery mode used by the Windows scheduled task, so
        // daily reports still go out while the desktop window is closed.
        Some("--email-worker") => {
            let db = connect_database().await?;
            sqlx::migrate!("./migrations").run(&db).await?;
            match email::run_pass(&db).await {
                Ok(summary) => { print_json(&summary); return Ok(()); }
                Err(error) => { print_json(&serde_json::json!({"error": format!("{error:#}")})); return Err(error); }
            }
        }
        // Verifies the saved SMTP configuration by sending a short test
        // message, then exits. Used by the settings screen.
        Some("--test-smtp") => {
            let db = connect_database().await?;
            match email::test_smtp(&db).await {
                Ok(message) => { print_json(&serde_json::json!({"ok": true, "message": message})); return Ok(()); }
                Err(error) => { print_json(&serde_json::json!({"ok": false, "error": format!("{error:#}")})); std::process::exit(1); }
            }
        }
        _ => {}
    }

    tracing_subscriber::registry()
        .with(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "fdora_api=info,tower_http=info".into()))
        .with(tracing_subscriber::fmt::layer())
        .init();

    let database_url = env::var("DATABASE_URL")
        .expect("DATABASE_URL must be configured before starting F DORA API");
    let db = PgPoolOptions::new()
        .max_connections(10)
        .min_connections(1)
        .acquire_timeout(Duration::from_secs(5))
        .connect(&database_url)
        .await?;
    sqlx::migrate!("./migrations").run(&db).await?;

    // Deliver due daily-report emails while the desktop app is open. The
    // Windows scheduled task uses `fdora-api.exe --email-worker` for
    // delivery while the app is closed; both paths share the same
    // lease-protected queue.
    tokio::spawn(email::run_scheduler(db.clone()));

    let state = AppState { db };
    let app = Router::new()
        .route("/health/live", get(live))
        .route("/health/ready", get(ready))
        .route("/api/v1/auth/setup-status", get(setup_status))
        .route("/api/v1/auth/initialize", post(initialize))
        .route("/api/v1/auth/login", post(login))
        .route("/api/v1/auth/change-password", post(change_password))
        .route("/api/v1/auth/recover", post(recover_password))
        .route("/api/v1/auth/me", get(me))
        .route("/api/v1/categories", get(list_categories).post(create_category))
        .route("/api/v1/products", get(list_products).post(create_product))
        .route("/api/v1/products/:product_id", patch(update_product))
        .route("/api/v1/tables", get(list_tables).post(create_dining_table))
        .route("/api/v1/tables/manage", get(list_managed_tables))
        .route("/api/v1/tables/:table_id", patch(update_dining_table))
        .route("/api/v1/orders", get(list_orders).post(create_order))
        .route("/api/v1/orders/:order_id/items", post(add_order_items))
        .route("/api/v1/orders/:order_id/bill", get(preview_order_bill))
        .route("/api/v1/orders/:order_id/pay", post(pay_order_cash))
        .route("/api/v1/bills", get(list_bill_history))
        .route("/api/v1/bills/:bill_id", get(get_bill_receipt))
        .route("/api/v1/expense-categories", get(list_expense_categories).post(create_expense_category))
        .route("/api/v1/expenses", get(list_expenses).post(create_expense))
        .route("/api/v1/expenses/:expense_id/cancel", post(cancel_expense))
        .route("/api/v1/cash-session", get(get_cash_session))
        .route("/api/v1/cash-sessions", post(open_cash_session))
        .route("/api/v1/cash-sessions/:session_id/close", post(close_cash_session))
        .route("/api/v1/settings/restaurant", get(get_restaurant_settings).patch(update_restaurant_settings))
        .route("/api/v1/settings/email-delivery", get(get_email_delivery_settings).patch(update_email_delivery_settings))
        .route("/api/v1/admin/email-delivery/jobs", get(list_email_delivery_jobs))
        .route("/api/v1/admin/backups", post(create_database_backup))
        .route("/api/v1/admin/diagnostics", get(system_diagnostics))
        .route("/api/v1/reports", get(reports))
        .route("/api/v1/admin/overview", get(admin_overview))
        .route("/api/v1/admin/users", get(admin_list_users).post(create_staff_user))
        .route("/api/v1/admin/users/:user_id", patch(update_staff_user))
        .route("/api/v1/admin/users/:user_id/reset-password", post(reset_staff_password))
        .route("/api/v1/admin/audit-logs", get(admin_list_audit_logs))
        .with_state(state)
        .layer(TraceLayer::new_for_http());

    let host = env::var("FDORA_API_HOST").unwrap_or_else(|_| "127.0.0.1".to_string());
    let port = env::var("FDORA_API_PORT").unwrap_or_else(|_| "8787".to_string()).parse::<u16>()?;
    let address = SocketAddr::new(host.parse()?, port);
    let listener = tokio::net::TcpListener::bind(address).await?;
    tracing::info!(%address, "F DORA API is listening");
    axum::serve(listener, app).await?;
    Ok(())
}

#[cfg(test)]
mod billing_input_tests {
    use super::valid_cash_amount;

    #[test]
    fn accepts_valid_lkr_amounts() {
        for value in ["0", "10", "10.5", "10.50", "9999999999.99"] {
            assert!(valid_cash_amount(value), "expected {value} to be valid");
        }
    }

    #[test]
    fn rejects_invalid_or_unsupported_amounts() {
        for value in ["", ".50", "10.", "-10", "1,000", "10.555", "10000000000", "abc", "1.00.00"] {
            assert!(!valid_cash_amount(value), "expected {value} to be invalid");
        }
    }
}
