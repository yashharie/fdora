use argon2::{
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use axum::{
    extract::{Path, Query, State},
    http::{
        header::{AUTHORIZATION, CONTENT_TYPE},
        HeaderMap, Method, StatusCode,
    },
    routing::{get, patch, post},
    Json, Router,
};
use rand::{distributions::Alphanumeric, Rng};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::{sqlite::SqlitePoolOptions, FromRow, SqlitePool};
use std::{env, io::Read, net::SocketAddr};
use tower_http::{cors::CorsLayer, trace::TraceLayer};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};
use uuid::Uuid;

mod email;

#[derive(Clone)]
struct AppState {
    db: SqlitePool,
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
    backup_available: bool,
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
    id: String,
    name: String,
    sort_order: i32,
}

#[derive(Serialize, FromRow)]
struct ProductResponse {
    id: String,
    category_id: Option<String>,
    category_name: Option<String>,
    name: String,
    description: Option<String>,
    current_price: String,
    is_available: bool,
    image_data: Option<String>,
}

#[derive(Serialize, FromRow)]
struct TableResponse {
    id: String,
    table_number: String,
    capacity: i32,
    is_active: bool,
}

#[derive(Serialize, FromRow)]
struct ManagedTableResponse {
    id: String,
    table_number: String,
    capacity: i32,
    is_active: bool,
    is_occupied: bool,
}

#[derive(Serialize, FromRow)]
struct OrderListResponse {
    id: String,
    order_number: i64,
    order_type: String,
    table_number: Option<String>,
    status: String,
    item_count: i64,
    subtotal: String,
    items_summary: Option<String>,
    opened_at: String,
    opened_by: String,
    latest_ticket_number: Option<i64>,
}

#[derive(Serialize)]
struct CreatedOrderResponse {
    id: String,
    order_number: i64,
    order_type: String,
    table_number: Option<String>,
    status: String,
    item_count: usize,
    subtotal: String,
    kitchen_ticket_number: i64,
    message: &'static str,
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
    order_id: String,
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
    bill_id: String,
    bill_number: i64,
    order_id: String,
    order_number: i64,
    order_type: String,
    customer_name: Option<String>,
    paid_at: String,
    cashier_name: String,
    subtotal: String,
    total_amount: String,
    amount_received: String,
    change_given: String,
    payment_method: String,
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
    id: String,
    bill_number: i64,
    order_number: i64,
    order_type: String,
    table_number: Option<String>,
    customer_name: Option<String>,
    total_amount: String,
    payment_method: String,
    paid_at: String,
    cashier_name: String,
}

#[derive(Serialize)]
struct BillReceiptResponse {
    id: String,
    bill_number: i64,
    order_number: i64,
    order_type: String,
    table_number: Option<String>,
    customer_name: Option<String>,
    subtotal: String,
    total_amount: String,
    amount_received: String,
    change_given: String,
    payment_method: String,
    paid_at: String,
    cashier_name: String,
    restaurant_name: String,
    restaurant_address: String,
    restaurant_phone: String,
    restaurant_email: String,
    receipt_footer: String,
    items: Vec<BillLineResponse>,
}

#[derive(Serialize, FromRow)]
struct ExpenseResponse {
    id: String,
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

#[derive(Serialize, FromRow)]
struct ExpenseCategoryResponse {
    id: String,
    name: String,
    is_active: bool,
}

#[derive(Serialize, FromRow)]
struct CashSessionResponse {
    id: String,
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

#[derive(Serialize, FromRow)]
struct AdminOverviewResponse {
    total_users: i64,
    active_users: i64,
    disabled_users: i64,
    owner_count: i64,
    cashier_count: i64,
    waiter_count: i64,
    installation_id: String,
    registry_enabled: bool,
    registered_at: Option<String>,
}

#[derive(Serialize, FromRow)]
struct AdminUserResponse {
    id: String,
    display_name: String,
    username: String,
    role: String,
    is_active: bool,
    created_at: String,
    last_login_at: Option<String>,
}

#[derive(Serialize, FromRow)]
struct AdminAuditLogResponse {
    id: i64,
    actor_name: Option<String>,
    action: String,
    entity_type: String,
    entity_id: Option<String>,
    details: String,
    created_at: String,
}

#[derive(Serialize, FromRow)]
struct LoginUser {
    id: String,
    display_name: String,
    username: String,
    role: String,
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
struct MessageResponse {
    message: &'static str,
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

#[derive(Serialize)]
struct CreatedStaffResponse {
    id: String,
    display_name: String,
    username: String,
    role: String,
    temporary_password: String,
    must_change_password: bool,
    message: &'static str,
}

#[derive(Serialize, FromRow)]
struct CreatedCategoryResponse {
    id: String,
    name: String,
    sort_order: i32,
}

#[derive(Serialize)]
struct MutationMessage {
    message: &'static str,
}

#[derive(Deserialize)]
struct LoginRequest {
    username: String,
    password: String,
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

#[derive(Deserialize)]
struct InitializeRequest {
    recovery_email: String,
    send_time: Option<String>,
}

#[derive(Deserialize)]
struct CreateStaffRequest {
    display_name: String,
    username: String,
    role: String,
}

#[derive(Deserialize)]
struct UpdateStaffRequest {
    display_name: Option<String>,
    role: Option<String>,
    is_active: Option<bool>,
}

#[derive(Deserialize)]
struct CreateCategoryRequest {
    name: String,
    sort_order: Option<i32>,
}

#[derive(Deserialize)]
struct CreateProductRequest {
    category_id: Option<String>,
    name: String,
    description: Option<String>,
    current_price: String,
    is_available: Option<bool>,
    image_data: Option<String>,
}

#[derive(Deserialize)]
struct UpdateProductRequest {
    category_id: Option<String>,
    name: Option<String>,
    description: Option<String>,
    current_price: Option<String>,
    is_available: Option<bool>,
    image_data: Option<String>,
}

#[derive(Deserialize)]
struct CreateTableRequest {
    table_number: String,
    capacity: i32,
}

#[derive(Deserialize)]
struct UpdateDiningTableRequest {
    table_number: Option<String>,
    capacity: Option<i32>,
    is_active: Option<bool>,
}

#[derive(Deserialize)]
struct CreateOrderRequest {
    order_type: String,
    table_id: Option<String>,
    customer_name: Option<String>,
    customer_phone: Option<String>,
    notes: Option<String>,
    items: Vec<CreateOrderItemRequest>,
}

#[derive(Deserialize)]
struct CreateOrderItemRequest {
    product_id: String,
    quantity: f64,
    special_instructions: Option<String>,
}

#[derive(Deserialize)]
struct AddOrderItemsRequest {
    items: Vec<CreateOrderItemRequest>,
}

#[derive(Deserialize)]
struct PosCheckoutRequest {
    order_type: String,
    customer_name: Option<String>,
    customer_phone: Option<String>,
    notes: Option<String>,
    payment_method: Option<String>,
    amount_received: Option<String>,
    items: Vec<CreateOrderItemRequest>,
}

#[derive(Deserialize)]
struct CreateExpenseCategoryRequest {
    name: String,
}

#[derive(Deserialize)]
struct CreateExpenseRequest {
    category: Option<String>,
    category_id: Option<String>,
    description: String,
    amount: String,
    method: String,
    receipt_reference: Option<String>,
}

#[derive(Deserialize)]
struct CancelExpenseRequest {
    reason: String,
}

#[derive(Deserialize)]
struct OpenCashSessionRequest {
    opening_cash: String,
}

#[derive(Deserialize)]
struct CloseCashSessionRequest {
    actual_closing_cash: String,
}

#[derive(Deserialize)]
struct ReportRange {
    from: Option<String>,
    to: Option<String>,
    order_type: Option<String>,
    payment_method: Option<String>,
    expense_category: Option<String>,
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
    smtp_host: Option<String>,
    smtp_port: Option<i32>,
    smtp_username: Option<String>,
    sender_email: Option<String>,
    smtp_security: Option<String>,
}

#[derive(Serialize, FromRow)]
struct EmailDeliveryJob {
    id: String,
    business_date: String,
    recipient_email: String,
    status: String,
    attempt_count: i32,
    next_attempt_at: String,
    sent_at: Option<String>,
    last_error: Option<String>,
    created_at: String,
}

struct AuthUser {
    id: String,
    display_name: String,
    username: String,
    role: String,
    password_hash: String,
    must_change_password: bool,
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn hash_secret(value: &str) -> String {
    let digest = Sha256::digest(value.as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

fn hash_password(password: &str) -> Result<String, StatusCode> {
    let salt = SaltString::generate(&mut rand::thread_rng());
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

fn verify_password(password: &str, encoded_hash: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(encoded_hash) else { return false };
    Argon2::default().verify_password(password.as_bytes(), &parsed).is_ok()
}

fn random_secret(length: usize) -> String {
    rand::thread_rng()
        .sample_iter(&Alphanumeric)
        .take(length)
        .map(char::from)
        .collect()
}

fn new_id() -> String {
    Uuid::new_v4().to_string()
}

fn fmt2(v: f64) -> String { format!("{v:.2}") }

fn valid_price(value: &str) -> bool {
    let Ok(p) = value.trim().parse::<f64>() else { return false };
    p.is_finite() && p >= 0.0 && p <= 9_999_999_999.99
}

fn valid_cash_amount(value: &str) -> bool {
    let value = value.trim();
    if value.is_empty() || value.len() > 13 { return false; }
    let mut parts = value.split('.');
    let whole = parts.next().unwrap_or_default();
    let fraction = parts.next();
    if parts.next().is_some() || whole.is_empty() || !whole.chars().all(|c| c.is_ascii_digit()) { return false; }
    if whole.len() > 10 { return false; }
    match fraction {
        Some(p) => !p.is_empty() && p.len() <= 2 && p.chars().all(|c| c.is_ascii_digit()),
        None => true,
    }
}

fn valid_report_date(s: &str) -> bool {
    s.len() == 10 && s.as_bytes()[4] == b'-' && s.as_bytes()[7] == b'-'
        && s[..4].parse::<u16>().is_ok()
        && s[5..7].parse::<u8>().map(|m| (1..=12).contains(&m)).unwrap_or(false)
        && s[8..10].parse::<u8>().map(|d| (1..=31).contains(&d)).unwrap_or(false)
}

/// UTC+5:30 date and timestamp helpers (Asia/Colombo).
fn colombo_parts() -> (i64, u32, u32, u32, u32, u32) {
    let now_utc = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    let colombo_secs = now_utc + 5 * 3600 + 30 * 60;
    let days = colombo_secs / 86400;
    let sod = (colombo_secs % 86400) as u32;
    let hh = sod / 3600;
    let mm = (sod % 3600) / 60;
    let ss = sod % 60;
    let jd = days + 2440588;
    let p = jd + 68569;
    let q = 4 * p / 146097;
    let r = p - (146097 * q + 3) / 4;
    let s = 4000 * (r + 1) / 1461001;
    let t = r - 1461 * s / 4 + 31;
    let month = 80 * t / 2447;
    let day = t - 2447 * month / 80;
    let month2 = month + 2 - 12 * (month / 11);
    let year = 100 * (q - 49) + s + month / 11;
    (year, month2 as u32, day as u32, hh, mm, ss)
}

fn colombo_today() -> String {
    let (year, month, day, _, _, _) = colombo_parts();
    format!("{year:04}-{month:02}-{day:02}")
}

fn colombo_now_timestamp() -> String {
    let (year, month, day, hh, mm, ss) = colombo_parts();
    format!("{year:04}-{month:02}-{day:02} {hh:02}:{mm:02}:{ss:02}")
}

// ---------------------------------------------------------------------------
// Health
// ---------------------------------------------------------------------------

async fn live() -> Json<HealthResponse> {
    Json(HealthResponse { status: "ok", service: "fdora-api" })
}

async fn ready(State(state): State<AppState>) -> Result<Json<ReadinessResponse>, StatusCode> {
    sqlx::query("SELECT 1").execute(&state.db).await
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    Ok(Json(ReadinessResponse { status: "ready", database: "connected" }))
}

// ---------------------------------------------------------------------------
// Auth helpers
// ---------------------------------------------------------------------------

async fn record_failed_login(db: &SqlitePool, username: &str) -> Result<(), StatusCode> {
    sqlx::query(
        "INSERT INTO auth_login_attempts(username, failed_attempts, locked_until, updated_at) \
         VALUES(?1, 1, NULL, datetime('now')) \
         ON CONFLICT(username) DO UPDATE SET \
           failed_attempts = CASE WHEN updated_at < datetime('now','-15 minutes') THEN 1 ELSE failed_attempts + 1 END, \
           locked_until = CASE WHEN (CASE WHEN updated_at < datetime('now','-15 minutes') THEN 1 ELSE failed_attempts + 1 END) >= 5 \
               THEN datetime('now','+15 minutes') ELSE NULL END, \
           updated_at = datetime('now')",
    )
    .bind(username).execute(db).await
    .map_err(|e| { tracing::error!(?e, "failed to record login attempt"); StatusCode::INTERNAL_SERVER_ERROR })?;
    Ok(())
}

async fn authenticated_user(state: &AppState, headers: &HeaderMap) -> Result<AuthUser, StatusCode> {
    let header = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok()).ok_or(StatusCode::UNAUTHORIZED)?;
    let token = header.strip_prefix("Bearer ").ok_or(StatusCode::UNAUTHORIZED)?;
    if token.is_empty() { return Err(StatusCode::UNAUTHORIZED); }
    let token_hash = hash_secret(token);
    let row = sqlx::query_as::<_, (String, String, String, String, String, bool)>(
        "SELECT u.id, u.display_name, u.username, u.role, u.password_hash, u.must_change_password \
         FROM auth_sessions s JOIN users u ON u.id = s.user_id \
         WHERE s.token_hash = ?1 AND s.revoked_at IS NULL AND s.expires_at > datetime('now') AND u.is_active = 1",
    )
    .bind(token_hash).fetch_optional(&state.db).await
    .map_err(|e| { tracing::error!(?e, "session validation failed"); StatusCode::INTERNAL_SERVER_ERROR })?
    .ok_or(StatusCode::UNAUTHORIZED)?;
    Ok(AuthUser { id: row.0, display_name: row.1, username: row.2, role: row.3, password_hash: row.4, must_change_password: row.5 })
}

async fn require_owner(state: &AppState, headers: &HeaderMap) -> Result<AuthUser, StatusCode> {
    let user = authenticated_user(state, headers).await?;
    if user.must_change_password || user.role != "owner" { return Err(StatusCode::FORBIDDEN); }
    Ok(user)
}

// ---------------------------------------------------------------------------
// Auth endpoints
// ---------------------------------------------------------------------------

async fn setup_status(State(state): State<AppState>) -> Result<Json<SetupStatus>, StatusCode> {
    let initialized: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM users WHERE role='owner')")
        .fetch_one(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(SetupStatus { initialized }))
}

async fn initialize(State(state): State<AppState>, Json(request): Json<InitializeRequest>)
    -> Result<(StatusCode, Json<InitialCredentials>), StatusCode> {
    let email = request.recovery_email.trim().to_lowercase();
    if email.len() > 254 || !email.contains('@') || email.chars().any(char::is_whitespace) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let send_time = request.send_time.as_deref().map(str::trim).filter(|s| !s.is_empty()).unwrap_or("20:00");
    let valid_time = send_time.len() == 5 && send_time.as_bytes()[2] == b':'
        && send_time[..2].parse::<u8>().map(|h| h < 24).unwrap_or(false)
        && send_time[3..5].parse::<u8>().map(|m| m < 60).unwrap_or(false);
    if !valid_time { return Err(StatusCode::BAD_REQUEST); }
    let owner_exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM users WHERE role='owner')")
        .fetch_one(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    if owner_exists { return Err(StatusCode::CONFLICT); }
    let username = "owner".to_string();
    let temporary_password = random_secret(20);
    let recovery_key = format!("FDORA-{}", random_secret(40));
    let password_hash = hash_password(&temporary_password)?;
    let recovery_key_hash = hash_secret(&recovery_key);
    let id = new_id();
    sqlx::query(
        "INSERT INTO users(id,display_name,username,password_hash,role,recovery_email,recovery_key_hash,must_change_password) \
         VALUES(?1,'Restaurant Owner',?2,?3,'owner',?4,?5,1)",
    ).bind(&id).bind(&username).bind(&password_hash).bind(&email).bind(&recovery_key_hash)
     .execute(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    sqlx::query(
        "UPDATE email_delivery_settings SET recipient_email=?1,send_time=?2,enabled=1,updated_by=?3,updated_at=datetime('now') WHERE singleton_id=1",
    ).bind(&email).bind(send_time).bind(&id).execute(&state.db).await.ok();
    Ok((StatusCode::CREATED, Json(InitialCredentials {
        message: "Save these credentials securely. The temporary password and recovery key are shown only once.",
        username, temporary_password, recovery_key, recovery_email: email,
        warning: "Change the temporary password immediately after your first login. Store the recovery key offline.",
    })))
}

async fn login(State(state): State<AppState>, Json(request): Json<LoginRequest>)
    -> Result<Json<LoginResponse>, StatusCode> {
    let username = request.username.trim().to_lowercase();
    if username.is_empty() || request.password.is_empty() { return Err(StatusCode::BAD_REQUEST); }
    let locked: bool = sqlx::query_scalar(
        "SELECT COALESCE((SELECT locked_until > datetime('now') FROM auth_login_attempts WHERE username=?1),0)",
    ).bind(&username).fetch_one(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    if locked { return Err(StatusCode::TOO_MANY_REQUESTS); }
    let row = sqlx::query_as::<_, (String, String, String, String, String, bool)>(
        "SELECT id,display_name,username,role,password_hash,must_change_password FROM users WHERE username=?1 AND is_active=1",
    ).bind(&username).fetch_optional(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let Some(row) = row else {
        record_failed_login(&state.db, &username).await?;
        return Err(StatusCode::UNAUTHORIZED);
    };
    if !verify_password(&request.password, &row.4) {
        record_failed_login(&state.db, &username).await?;
        return Err(StatusCode::UNAUTHORIZED);
    }
    sqlx::query("DELETE FROM auth_login_attempts WHERE username=?1").bind(&username).execute(&state.db).await.ok();
    sqlx::query("UPDATE users SET last_login_at=datetime('now'),updated_at=datetime('now') WHERE id=?1").bind(&row.0).execute(&state.db).await.ok();
    let token = Uuid::new_v4().to_string() + &random_secret(48);
    let token_hash = hash_secret(&token);
    let expires_in_seconds: i64 = 12 * 3600;
    let session_id = new_id();
    sqlx::query(
        "INSERT INTO auth_sessions(id,user_id,token_hash,expires_at) VALUES(?1,?2,?3,datetime('now','+'||?4||' seconds'))",
    ).bind(&session_id).bind(&row.0).bind(&token_hash).bind(expires_in_seconds)
     .execute(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(LoginResponse {
        access_token: token, token_type: "Bearer", expires_in_seconds, must_change_password: row.5,
        user: LoginUser { id: row.0, display_name: row.1, username: row.2, role: row.3 },
    }))
}

async fn me(State(state): State<AppState>, headers: HeaderMap) -> Result<Json<LoginUser>, StatusCode> {
    let user = authenticated_user(&state, &headers).await?;
    if user.must_change_password { return Err(StatusCode::FORBIDDEN); }
    Ok(Json(LoginUser { id: user.id, display_name: user.display_name, username: user.username, role: user.role }))
}

async fn change_password(State(state): State<AppState>, headers: HeaderMap, Json(request): Json<ChangePasswordRequest>)
    -> Result<Json<MessageResponse>, StatusCode> {
    if request.new_password.len() < 12 || request.new_password.len() > 128 { return Err(StatusCode::BAD_REQUEST); }
    let user = authenticated_user(&state, &headers).await?;
    if !verify_password(&request.current_password, &user.password_hash) { return Err(StatusCode::UNAUTHORIZED); }
    let new_hash = hash_password(&request.new_password)?;
    sqlx::query("UPDATE users SET password_hash=?1,must_change_password=0,updated_at=datetime('now') WHERE id=?2")
        .bind(new_hash).bind(&user.id).execute(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    sqlx::query("UPDATE auth_sessions SET revoked_at=datetime('now') WHERE user_id=?1 AND revoked_at IS NULL")
        .bind(&user.id).execute(&state.db).await.ok();
    Ok(Json(MessageResponse { message: "Password changed. Please log in again." }))
}

async fn recover_password(State(state): State<AppState>, Json(request): Json<RecoveryRequest>)
    -> Result<Json<MessageResponse>, StatusCode> {
    if request.new_password.len() < 12 || request.new_password.len() > 128 { return Err(StatusCode::BAD_REQUEST); }
    let username = request.username.trim().to_lowercase();
    let recovery_hash = hash_secret(request.recovery_key.trim());
    let user_id: Option<String> = sqlx::query_scalar(
        "SELECT id FROM users WHERE username=?1 AND recovery_key_hash=?2 AND is_active=1",
    ).bind(username).bind(recovery_hash).fetch_optional(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let Some(user_id) = user_id else { return Err(StatusCode::UNAUTHORIZED); };
    let new_hash = hash_password(&request.new_password)?;
    sqlx::query("UPDATE users SET password_hash=?1,must_change_password=0,recovery_key_hash=NULL,updated_at=datetime('now') WHERE id=?2")
        .bind(new_hash).bind(&user_id).execute(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    sqlx::query("UPDATE auth_sessions SET revoked_at=datetime('now') WHERE user_id=?1 AND revoked_at IS NULL")
        .bind(&user_id).execute(&state.db).await.ok();
    Ok(Json(MessageResponse { message: "Password reset. Please log in with your new password." }))
}

// ---------------------------------------------------------------------------
// Admin / staff
// ---------------------------------------------------------------------------

async fn admin_overview(State(state): State<AppState>, headers: HeaderMap)
    -> Result<Json<AdminOverviewResponse>, StatusCode> {
    require_owner(&state, &headers).await?;
    let row = sqlx::query_as::<_, AdminOverviewResponse>(
        "SELECT COUNT(*) AS total_users, \
         SUM(CASE WHEN is_active=1 THEN 1 ELSE 0 END) AS active_users, \
         SUM(CASE WHEN is_active=0 THEN 1 ELSE 0 END) AS disabled_users, \
         SUM(CASE WHEN role='owner' THEN 1 ELSE 0 END) AS owner_count, \
         SUM(CASE WHEN role='cashier' THEN 1 ELSE 0 END) AS cashier_count, \
         SUM(CASE WHEN role='waiter' THEN 1 ELSE 0 END) AS waiter_count, \
         (SELECT installation_id FROM app_installation WHERE singleton_id=1) AS installation_id, \
         (SELECT registry_enabled FROM app_installation WHERE singleton_id=1) AS registry_enabled, \
         (SELECT registered_at FROM app_installation WHERE singleton_id=1) AS registered_at \
         FROM users",
    ).fetch_one(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(row))
}

async fn admin_list_users(State(state): State<AppState>, headers: HeaderMap)
    -> Result<Json<Vec<AdminUserResponse>>, StatusCode> {
    require_owner(&state, &headers).await?;
    let users = sqlx::query_as::<_, AdminUserResponse>(
        "SELECT id,display_name,username,role,is_active,created_at,last_login_at FROM users ORDER BY created_at DESC,display_name",
    ).fetch_all(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(users))
}

async fn create_staff_user(State(state): State<AppState>, headers: HeaderMap, Json(request): Json<CreateStaffRequest>)
    -> Result<(StatusCode, Json<CreatedStaffResponse>), StatusCode> {
    let owner = require_owner(&state, &headers).await?;
    let display_name = request.display_name.trim();
    let username = request.username.trim().to_lowercase();
    let role = request.role.trim().to_lowercase();
    if display_name.is_empty() || display_name.len() > 120
        || username.len() < 3 || username.len() > 80
        || !username.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        || !matches!(role.as_str(), "cashier" | "waiter") {
        return Err(StatusCode::BAD_REQUEST);
    }
    let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM users WHERE username=?1)")
        .bind(&username).fetch_one(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    if exists { return Err(StatusCode::CONFLICT); }
    let temporary_password = random_secret(24);
    let password_hash = hash_password(&temporary_password)?;
    let id = new_id();
    sqlx::query(
        "INSERT INTO users(id,display_name,username,password_hash,role,is_active,must_change_password,created_by) VALUES(?1,?2,?3,?4,?5,1,1,?6)",
    ).bind(&id).bind(display_name).bind(&username).bind(password_hash).bind(&role).bind(&owner.id)
     .execute(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    sqlx::query("INSERT INTO audit_logs(actor_id,action,entity_type,entity_id,details) VALUES(?1,'staff.created','user',?2,?3)")
        .bind(&owner.id).bind(&id).bind(serde_json::json!({"username":username,"role":role}).to_string())
        .execute(&state.db).await.ok();
    Ok((StatusCode::CREATED, Json(CreatedStaffResponse { id, display_name: display_name.to_string(), username, role, temporary_password, must_change_password: true, message: "Staff account created." })))
}

async fn update_staff_user(State(state): State<AppState>, headers: HeaderMap, Path(user_id): Path<String>, Json(request): Json<UpdateStaffRequest>)
    -> Result<Json<MessageResponse>, StatusCode> {
    let owner = require_owner(&state, &headers).await?;
    let display_name = request.display_name.as_deref().map(str::trim);
    let role = request.role.as_deref().map(|r| r.trim().to_lowercase());
    if display_name.is_some_and(|n| n.is_empty() || n.len() > 120) { return Err(StatusCode::BAD_REQUEST); }
    if role.as_deref().is_some_and(|r| !matches!(r, "cashier" | "waiter")) { return Err(StatusCode::BAD_REQUEST); }
    let target_role: Option<String> = sqlx::query_scalar("SELECT role FROM users WHERE id=?1")
        .bind(&user_id).fetch_optional(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let Some(tr) = target_role else { return Err(StatusCode::NOT_FOUND); };
    if tr == "owner" { return Err(StatusCode::FORBIDDEN); }
    sqlx::query("UPDATE users SET display_name=COALESCE(?1,display_name),role=COALESCE(?2,role),is_active=COALESCE(?3,is_active),updated_at=datetime('now') WHERE id=?4")
        .bind(display_name).bind(role.as_deref()).bind(request.is_active).bind(&user_id)
        .execute(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    if request.is_active == Some(false) {
        sqlx::query("UPDATE auth_sessions SET revoked_at=datetime('now') WHERE user_id=?1 AND revoked_at IS NULL")
            .bind(&user_id).execute(&state.db).await.ok();
    }
    sqlx::query("INSERT INTO audit_logs(actor_id,action,entity_type,entity_id,details) VALUES(?1,'staff.updated','user',?2,?3)")
        .bind(&owner.id).bind(&user_id).bind(serde_json::json!({"is_active":request.is_active}).to_string())
        .execute(&state.db).await.ok();
    Ok(Json(MessageResponse { message: "Staff account updated." }))
}

async fn reset_staff_password(State(state): State<AppState>, headers: HeaderMap, Path(user_id): Path<String>)
    -> Result<Json<CreatedStaffResponse>, StatusCode> {
    let owner = require_owner(&state, &headers).await?;
    let row: Option<(String, String, String)> = sqlx::query_as(
        "SELECT display_name,username,role FROM users WHERE id=?1 AND is_active=1",
    ).bind(&user_id).fetch_optional(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let Some((display_name, username, role)) = row else { return Err(StatusCode::NOT_FOUND); };
    if role == "owner" { return Err(StatusCode::FORBIDDEN); }
    let temporary_password = random_secret(24);
    let password_hash = hash_password(&temporary_password)?;
    sqlx::query("UPDATE users SET password_hash=?1,must_change_password=1,updated_at=datetime('now') WHERE id=?2")
        .bind(password_hash).bind(&user_id).execute(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    sqlx::query("UPDATE auth_sessions SET revoked_at=datetime('now') WHERE user_id=?1 AND revoked_at IS NULL")
        .bind(&user_id).execute(&state.db).await.ok();
    sqlx::query("INSERT INTO audit_logs(actor_id,action,entity_type,entity_id,details) VALUES(?1,'staff.password_reset','user',?2,?3)")
        .bind(&owner.id).bind(&user_id).bind(serde_json::json!({"username":username}).to_string())
        .execute(&state.db).await.ok();
    Ok(Json(CreatedStaffResponse { id: user_id, display_name, username, role, temporary_password, must_change_password: true, message: "Password reset." }))
}

async fn admin_list_audit_logs(State(state): State<AppState>, headers: HeaderMap)
    -> Result<Json<Vec<AdminAuditLogResponse>>, StatusCode> {
    require_owner(&state, &headers).await?;
    let logs = sqlx::query_as::<_, AdminAuditLogResponse>(
        "SELECT a.id,u.display_name AS actor_name,a.action,a.entity_type,a.entity_id,a.details,a.created_at \
         FROM audit_logs a LEFT JOIN users u ON u.id=a.actor_id ORDER BY a.created_at DESC LIMIT 100",
    ).fetch_all(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(logs))
}

// ---------------------------------------------------------------------------
// Catalog
// ---------------------------------------------------------------------------

async fn list_categories(State(state): State<AppState>, headers: HeaderMap)
    -> Result<Json<Vec<CategoryResponse>>, StatusCode> {
    authenticated_user(&state, &headers).await?;
    let rows = sqlx::query_as::<_, CategoryResponse>(
        "SELECT id,name,sort_order FROM product_categories WHERE is_active=1 ORDER BY sort_order,name",
    ).fetch_all(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(rows))
}

async fn create_category(State(state): State<AppState>, headers: HeaderMap, Json(request): Json<CreateCategoryRequest>)
    -> Result<(StatusCode, Json<CreatedCategoryResponse>), StatusCode> {
    let owner = require_owner(&state, &headers).await?;
    let name = request.name.trim();
    if name.is_empty() || name.len() > 80 { return Err(StatusCode::BAD_REQUEST); }
    let sort_order = request.sort_order.unwrap_or(0);
    let id = new_id();
    sqlx::query("INSERT INTO product_categories(id,name,sort_order) VALUES(?1,?2,?3)")
        .bind(&id).bind(name).bind(sort_order)
        .execute(&state.db).await.map_err(|e| if e.to_string().contains("UNIQUE") { StatusCode::CONFLICT } else { StatusCode::INTERNAL_SERVER_ERROR })?;
    sqlx::query("INSERT INTO audit_logs(actor_id,action,entity_type,entity_id,details) VALUES(?1,'product_category.created','product_category',?2,?3)")
        .bind(&owner.id).bind(&id).bind(serde_json::json!({"name":name}).to_string()).execute(&state.db).await.ok();
    Ok((StatusCode::CREATED, Json(CreatedCategoryResponse { id, name: name.to_string(), sort_order })))
}

async fn list_products(State(state): State<AppState>, headers: HeaderMap)
    -> Result<Json<Vec<ProductResponse>>, StatusCode> {
    authenticated_user(&state, &headers).await?;
    let rows = sqlx::query_as::<_, ProductResponse>(
        "SELECT p.id,p.category_id,c.name AS category_name,p.name, \
         p.description,ROUND(p.current_price,2)||'' AS current_price,p.is_available,p.image_data \
         FROM products p LEFT JOIN product_categories c ON c.id=p.category_id \
         WHERE p.is_active=1 ORDER BY c.sort_order NULLS LAST,c.name,p.name",
    ).fetch_all(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(rows))
}

fn valid_image_data(img: &str) -> bool {
    let trimmed = img.trim();
    trimmed.is_empty() || (trimmed.starts_with("data:image/") && trimmed.len() <= 2_000_000)
}

async fn create_product(State(state): State<AppState>, headers: HeaderMap, Json(request): Json<CreateProductRequest>)
    -> Result<(StatusCode, Json<ProductResponse>), StatusCode> {
    let owner = require_owner(&state, &headers).await?;
    let name = request.name.trim();
    if name.is_empty() || name.len() > 140 || !valid_price(&request.current_price) { return Err(StatusCode::BAD_REQUEST); }
    if request.image_data.as_deref().is_some_and(|img| !valid_image_data(img)) { return Err(StatusCode::BAD_REQUEST); }
    if let Some(ref cat_id) = request.category_id {
        let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM product_categories WHERE id=?1 AND is_active=1)")
            .bind(cat_id).fetch_one(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        if !exists { return Err(StatusCode::BAD_REQUEST); }
    }
    let id = new_id();
    let price: f64 = request.current_price.trim().parse().unwrap_or(0.0);
    let is_available = request.is_available.unwrap_or(true);
    let image_data = request.image_data.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    sqlx::query("INSERT INTO products(id,category_id,name,description,current_price,is_available,image_data) VALUES(?1,?2,?3,?4,?5,?6,?7)")
        .bind(&id).bind(&request.category_id).bind(name)
        .bind(request.description.as_deref().map(str::trim)).bind(price).bind(is_available).bind(&image_data)
        .execute(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let category_name: Option<String> = if let Some(ref cat_id) = request.category_id {
        sqlx::query_scalar("SELECT name FROM product_categories WHERE id=?1").bind(cat_id).fetch_optional(&state.db).await.ok().flatten()
    } else { None };
    sqlx::query("INSERT INTO audit_logs(actor_id,action,entity_type,entity_id,details) VALUES(?1,'product.created','product',?2,?3)")
        .bind(&owner.id).bind(&id).bind(serde_json::json!({"name":name,"price":fmt2(price)}).to_string()).execute(&state.db).await.ok();
    Ok((StatusCode::CREATED, Json(ProductResponse { id, category_id: request.category_id, category_name, name: name.to_string(), description: request.description.map(|d| d.trim().to_string()), current_price: fmt2(price), is_available, image_data })))
}

async fn update_product(State(state): State<AppState>, headers: HeaderMap, Path(product_id): Path<String>, Json(request): Json<UpdateProductRequest>)
    -> Result<Json<MutationMessage>, StatusCode> {
    let owner = require_owner(&state, &headers).await?;
    if request.name.is_none() && request.category_id.is_none() && request.description.is_none() && request.current_price.is_none() && request.is_available.is_none() && request.image_data.is_none() {
        return Err(StatusCode::BAD_REQUEST);
    }
    if request.name.as_deref().is_some_and(|n| n.trim().is_empty() || n.trim().len() > 140) { return Err(StatusCode::BAD_REQUEST); }
    if request.current_price.as_deref().is_some_and(|p| !valid_price(p)) { return Err(StatusCode::BAD_REQUEST); }
    if request.image_data.as_deref().is_some_and(|img| !valid_image_data(img)) { return Err(StatusCode::BAD_REQUEST); }
    let price: Option<f64> = request.current_price.as_deref().and_then(|p| p.trim().parse().ok());
    let result = sqlx::query(
        "UPDATE products SET category_id=COALESCE(?1,category_id),name=COALESCE(?2,name), \
         description=COALESCE(?3,description),current_price=COALESCE(?4,current_price), \
         is_available=COALESCE(?5,is_available),image_data=COALESCE(?6,image_data),updated_at=datetime('now') WHERE id=?7 AND is_active=1",
    ).bind(&request.category_id).bind(request.name.as_deref().map(str::trim)).bind(request.description.as_deref().map(str::trim))
     .bind(price).bind(request.is_available).bind(request.image_data.as_deref().map(str::trim)).bind(&product_id)
     .execute(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    if result.rows_affected() == 0 { return Err(StatusCode::NOT_FOUND); }
    sqlx::query("INSERT INTO audit_logs(actor_id,action,entity_type,entity_id,details) VALUES(?1,'product.updated','product',?2,?3)")
        .bind(&owner.id).bind(&product_id).bind(serde_json::json!({"price_changed":request.current_price.is_some()}).to_string()).execute(&state.db).await.ok();
    Ok(Json(MutationMessage { message: "Product updated." }))
}

// ---------------------------------------------------------------------------
// Tables
// ---------------------------------------------------------------------------

async fn list_tables(State(state): State<AppState>, headers: HeaderMap)
    -> Result<Json<Vec<TableResponse>>, StatusCode> {
    authenticated_user(&state, &headers).await?;
    let rows = sqlx::query_as::<_, TableResponse>(
        "SELECT id,table_number,capacity,is_active FROM dining_tables ORDER BY table_number",
    ).fetch_all(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(rows))
}

async fn list_managed_tables(State(state): State<AppState>, headers: HeaderMap)
    -> Result<Json<Vec<ManagedTableResponse>>, StatusCode> {
    require_owner(&state, &headers).await?;
    let rows = sqlx::query_as::<_, ManagedTableResponse>(
        "SELECT t.id,t.table_number,t.capacity,t.is_active, \
         EXISTS(SELECT 1 FROM orders o WHERE o.table_id=t.id AND o.status IN ('open','submitted','preparing','ready','served')) AS is_occupied \
         FROM dining_tables t ORDER BY t.table_number",
    ).fetch_all(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(rows))
}

async fn create_dining_table(State(state): State<AppState>, headers: HeaderMap, Json(request): Json<CreateTableRequest>)
    -> Result<(StatusCode, Json<ManagedTableResponse>), StatusCode> {
    let owner = require_owner(&state, &headers).await?;
    let number = request.table_number.trim();
    if number.is_empty() || number.len() > 20 || !(1..=100).contains(&request.capacity) { return Err(StatusCode::BAD_REQUEST); }
    let id = new_id();
    sqlx::query("INSERT INTO dining_tables(id,table_number,capacity) VALUES(?1,?2,?3)")
        .bind(&id).bind(number).bind(request.capacity)
        .execute(&state.db).await.map_err(|e| if e.to_string().contains("UNIQUE") { StatusCode::CONFLICT } else { StatusCode::INTERNAL_SERVER_ERROR })?;
    sqlx::query("INSERT INTO audit_logs(actor_id,action,entity_type,entity_id,details) VALUES(?1,'table.created','dining_table',?2,?3)")
        .bind(&owner.id).bind(&id).bind(serde_json::json!({"table_number":number}).to_string()).execute(&state.db).await.ok();
    Ok((StatusCode::CREATED, Json(ManagedTableResponse { id, table_number: number.to_string(), capacity: request.capacity, is_active: true, is_occupied: false })))
}

async fn update_dining_table(State(state): State<AppState>, headers: HeaderMap, Path(table_id): Path<String>, Json(request): Json<UpdateDiningTableRequest>)
    -> Result<Json<ManagedTableResponse>, StatusCode> {
    let owner = require_owner(&state, &headers).await?;
    if request.table_number.as_deref().is_some_and(|n| n.trim().is_empty() || n.trim().len() > 20)
        || request.capacity.is_some_and(|n| !(1..=100).contains(&n)) { return Err(StatusCode::BAD_REQUEST); }
    let occupied: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM orders WHERE table_id=?1 AND status IN ('open','submitted','preparing','ready','served'))",
    ).bind(&table_id).fetch_one(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    if occupied && request.is_active == Some(false) { return Err(StatusCode::CONFLICT); }
    let result = sqlx::query(
        "UPDATE dining_tables SET table_number=COALESCE(?1,table_number),capacity=COALESCE(?2,capacity),is_active=COALESCE(?3,is_active) WHERE id=?4",
    ).bind(request.table_number.as_deref().map(str::trim)).bind(request.capacity).bind(request.is_active).bind(&table_id)
     .execute(&state.db).await.map_err(|e| if e.to_string().contains("UNIQUE") { StatusCode::CONFLICT } else { StatusCode::INTERNAL_SERVER_ERROR })?;
    if result.rows_affected() == 0 { return Err(StatusCode::NOT_FOUND); }
    let row = sqlx::query_as::<_, ManagedTableResponse>(
        "SELECT t.id,t.table_number,t.capacity,t.is_active, \
         EXISTS(SELECT 1 FROM orders o WHERE o.table_id=t.id AND o.status IN ('open','submitted','preparing','ready','served')) AS is_occupied \
         FROM dining_tables t WHERE t.id=?1",
    ).bind(&table_id).fetch_one(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    sqlx::query("INSERT INTO audit_logs(actor_id,action,entity_type,entity_id,details) VALUES(?1,'table.updated','dining_table',?2,?3)")
        .bind(&owner.id).bind(&table_id).bind(serde_json::json!({"is_active":row.is_active}).to_string()).execute(&state.db).await.ok();
    Ok(Json(row))
}

// ---------------------------------------------------------------------------
// Orders
// ---------------------------------------------------------------------------

async fn list_orders(State(state): State<AppState>, headers: HeaderMap)
    -> Result<Json<Vec<OrderListResponse>>, StatusCode> {
    let user = authenticated_user(&state, &headers).await?;
    if user.must_change_password { return Err(StatusCode::FORBIDDEN); }
    let rows = sqlx::query_as::<_, OrderListResponse>(
        "SELECT o.id, o.order_number, o.type AS order_type, t.table_number, o.status, \
         COALESCE(SUM(CASE WHEN oi.is_voided=0 THEN 1 ELSE 0 END),0) AS item_count, \
         ROUND(COALESCE(SUM(CASE WHEN oi.is_voided=0 THEN oi.quantity*oi.unit_price_snapshot ELSE 0 END),0),2)||'' AS subtotal, \
         GROUP_CONCAT(CASE WHEN oi.is_voided=0 THEN oi.product_name_snapshot||' x '||CAST(CAST(oi.quantity AS INTEGER) AS TEXT) ELSE NULL END,', ') AS items_summary, \
         o.opened_at, u.display_name AS opened_by, \
         (SELECT kt.ticket_number FROM kitchen_tickets kt WHERE kt.order_id=o.id ORDER BY kt.created_at DESC LIMIT 1) AS latest_ticket_number \
         FROM orders o LEFT JOIN dining_tables t ON t.id=o.table_id JOIN users u ON u.id=o.opened_by \
         LEFT JOIN order_items oi ON oi.order_id=o.id \
         WHERE o.status NOT IN ('completed','cancelled') \
         GROUP BY o.id ORDER BY o.opened_at DESC LIMIT 150",
    ).fetch_all(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(rows))
}

async fn create_order(State(state): State<AppState>, headers: HeaderMap, Json(request): Json<CreateOrderRequest>)
    -> Result<(StatusCode, Json<CreatedOrderResponse>), StatusCode> {
    let user = authenticated_user(&state, &headers).await?;
    if user.must_change_password { return Err(StatusCode::FORBIDDEN); }
    if !matches!(user.role.as_str(), "owner"|"cashier"|"waiter") { return Err(StatusCode::FORBIDDEN); }
    if !matches!(request.order_type.as_str(), "dine_in"|"takeaway") || request.items.is_empty() || request.items.len() > 100 { return Err(StatusCode::BAD_REQUEST); }
    if request.order_type == "takeaway" && request.table_id.is_some() { return Err(StatusCode::BAD_REQUEST); }

    let mut tx = state.db.begin().await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let open_session: Option<String> = sqlx::query_scalar("SELECT id FROM cash_sessions WHERE closed_at IS NULL")
        .fetch_optional(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    if open_session.is_none() { return Err(StatusCode::CONFLICT); }

    let table_number: Option<String> = if let Some(ref tid) = request.table_id {
        let table: Option<(String, bool)> = sqlx::query_as("SELECT table_number,is_active FROM dining_tables WHERE id=?1")
            .bind(tid).fetch_optional(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        let Some((tn, active)) = table else { return Err(StatusCode::BAD_REQUEST); };
        if !active { return Err(StatusCode::BAD_REQUEST); }
        let occ: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM orders WHERE table_id=?1 AND status IN ('open','submitted','preparing','ready','served'))")
            .bind(tid).fetch_one(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        if occ { return Err(StatusCode::CONFLICT); }
        Some(tn)
    } else { None };

    // Get order number from sequence table
    sqlx::query("INSERT INTO order_number_seq DEFAULT VALUES").execute(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let order_number: i64 = sqlx::query_scalar("SELECT last_insert_rowid()").fetch_one(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let order_id = new_id();
    sqlx::query("INSERT INTO orders(id,order_number,type,table_id,customer_name,customer_phone,notes,opened_by) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)")
        .bind(&order_id).bind(order_number).bind(&request.order_type).bind(&request.table_id)
        .bind(request.customer_name.as_deref().map(str::trim)).bind(request.customer_phone.as_deref().map(str::trim))
        .bind(request.notes.as_deref().map(str::trim)).bind(&user.id)
        .execute(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let mut subtotal = 0.0_f64;
    let mut created_items: Vec<(String, f64)> = Vec::new();
    for item in &request.items {
        if !item.quantity.is_finite() || item.quantity <= 0.0 || item.quantity > 9999.0 { return Err(StatusCode::BAD_REQUEST); }
        let product: Option<(String, f64, bool)> = sqlx::query_as("SELECT name,current_price,is_available FROM products WHERE id=?1 AND is_active=1")
            .bind(&item.product_id).fetch_optional(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        let Some((pname, price, avail)) = product else { return Err(StatusCode::BAD_REQUEST); };
        if !avail { return Err(StatusCode::CONFLICT); }
        subtotal += price * item.quantity;
        if !subtotal.is_finite() || subtotal > 99_999_999_999.0 { return Err(StatusCode::BAD_REQUEST); }
        let item_id = new_id();
        sqlx::query("INSERT INTO order_items(id,order_id,product_id,product_name_snapshot,unit_price_snapshot,quantity,special_instructions,added_by) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)")
            .bind(&item_id).bind(&order_id).bind(&item.product_id).bind(&pname).bind(price).bind(item.quantity)
            .bind(item.special_instructions.as_deref().map(str::trim)).bind(&user.id)
            .execute(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        created_items.push((item_id, item.quantity));
    }

    sqlx::query("INSERT INTO kitchen_ticket_seq DEFAULT VALUES").execute(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let ticket_number: i64 = sqlx::query_scalar("SELECT last_insert_rowid()").fetch_one(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let ticket_id = new_id();
    sqlx::query("INSERT INTO kitchen_tickets(id,ticket_number,order_id,created_by,ticket_kind) VALUES(?1,?2,?3,?4,'initial')")
        .bind(&ticket_id).bind(ticket_number).bind(&order_id).bind(&user.id)
        .execute(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    for (item_id, qty) in &created_items {
        sqlx::query("INSERT INTO kitchen_ticket_items(ticket_id,order_item_id,quantity) VALUES(?1,?2,?3)")
            .bind(&ticket_id).bind(item_id).bind(qty)
            .execute(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    }
    sqlx::query("INSERT INTO audit_logs(actor_id,action,entity_type,entity_id,details) VALUES(?1,'order.created','order',?2,?3)")
        .bind(&user.id).bind(&order_id).bind(serde_json::json!({"order_number":order_number,"type":request.order_type}).to_string())
        .execute(&mut *tx).await.ok();
    tx.commit().await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok((StatusCode::CREATED, Json(CreatedOrderResponse { id: order_id, order_number, order_type: request.order_type, table_number, status: "open".to_string(), item_count: created_items.len(), subtotal: fmt2(subtotal), kitchen_ticket_number: ticket_number, message: "Order saved and initial kitchen ticket created." })))
}

async fn add_order_items(State(state): State<AppState>, headers: HeaderMap, Path(order_id): Path<String>, Json(request): Json<AddOrderItemsRequest>)
    -> Result<(StatusCode, Json<CreatedOrderResponse>), StatusCode> {
    let user = authenticated_user(&state, &headers).await?;
    if user.must_change_password || !matches!(user.role.as_str(), "owner"|"cashier"|"waiter") { return Err(StatusCode::FORBIDDEN); }
    if request.items.is_empty() || request.items.len() > 100 { return Err(StatusCode::BAD_REQUEST); }
    let mut tx = state.db.begin().await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let order: Option<(i64, String, Option<String>, String)> = sqlx::query_as(
        "SELECT order_number,type,table_id,status FROM orders WHERE id=?1",
    ).bind(&order_id).fetch_optional(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let Some((order_number, order_type, table_id, status)) = order else { return Err(StatusCode::NOT_FOUND); };
    if !matches!(status.as_str(), "open"|"submitted"|"preparing"|"ready"|"served") { return Err(StatusCode::CONFLICT); }
    let table_number: Option<String> = if let Some(ref tid) = table_id {
        sqlx::query_scalar("SELECT table_number FROM dining_tables WHERE id=?1").bind(tid).fetch_optional(&mut *tx).await.ok().flatten()
    } else { None };
    let mut new_items: Vec<(String, f64)> = Vec::new();
    for item in &request.items {
        if !item.quantity.is_finite() || item.quantity <= 0.0 { return Err(StatusCode::BAD_REQUEST); }
        let product: Option<(String, f64, bool)> = sqlx::query_as("SELECT name,current_price,is_available FROM products WHERE id=?1 AND is_active=1")
            .bind(&item.product_id).fetch_optional(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        let Some((pname, price, avail)) = product else { return Err(StatusCode::BAD_REQUEST); };
        if !avail { return Err(StatusCode::CONFLICT); }
        let item_id = new_id();
        sqlx::query("INSERT INTO order_items(id,order_id,product_id,product_name_snapshot,unit_price_snapshot,quantity,special_instructions,added_by) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)")
            .bind(&item_id).bind(&order_id).bind(&item.product_id).bind(&pname).bind(price).bind(item.quantity)
            .bind(item.special_instructions.as_deref().map(str::trim)).bind(&user.id)
            .execute(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        new_items.push((item_id, item.quantity));
    }
    sqlx::query("INSERT INTO kitchen_ticket_seq DEFAULT VALUES").execute(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let ticket_number: i64 = sqlx::query_scalar("SELECT last_insert_rowid()").fetch_one(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let ticket_id = new_id();
    sqlx::query("INSERT INTO kitchen_tickets(id,ticket_number,order_id,created_by,ticket_kind) VALUES(?1,?2,?3,?4,'additional')")
        .bind(&ticket_id).bind(ticket_number).bind(&order_id).bind(&user.id)
        .execute(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    for (item_id, qty) in &new_items {
        sqlx::query("INSERT INTO kitchen_ticket_items(ticket_id,order_item_id,quantity) VALUES(?1,?2,?3)")
            .bind(&ticket_id).bind(item_id).bind(qty).execute(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    }
    let subtotal: f64 = sqlx::query_scalar("SELECT COALESCE(SUM(quantity*unit_price_snapshot),0) FROM order_items WHERE order_id=?1 AND is_voided=0")
        .bind(&order_id).fetch_one(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    tx.commit().await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok((StatusCode::CREATED, Json(CreatedOrderResponse { id: order_id.clone(), order_number, order_type, table_number, status, item_count: new_items.len(), subtotal: fmt2(subtotal), kitchen_ticket_number: ticket_number, message: "Additional items saved in a separate kitchen ticket." })))
}

// ---------------------------------------------------------------------------
// Billing
// ---------------------------------------------------------------------------

async fn preview_order_bill(State(state): State<AppState>, headers: HeaderMap, Path(order_id): Path<String>)
    -> Result<Json<BillPreviewResponse>, StatusCode> {
    let user = authenticated_user(&state, &headers).await?;
    if user.must_change_password { return Err(StatusCode::FORBIDDEN); }
    let order: Option<(i64, String, Option<String>, String, f64)> = sqlx::query_as(
        "SELECT o.order_number,o.type,t.table_number,o.status, \
         COALESCE(SUM(CASE WHEN oi.is_voided=0 THEN oi.quantity*oi.unit_price_snapshot ELSE 0 END),0) \
         FROM orders o LEFT JOIN dining_tables t ON t.id=o.table_id \
         LEFT JOIN order_items oi ON oi.order_id=o.id WHERE o.id=?1 GROUP BY o.id,t.table_number",
    ).bind(&order_id).fetch_optional(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let Some((order_number, order_type, table_number, status, subtotal)) = order else { return Err(StatusCode::NOT_FOUND); };
    if !matches!(status.as_str(), "open"|"submitted"|"preparing"|"ready"|"served") { return Err(StatusCode::CONFLICT); }
    let items = sqlx::query_as::<_, BillLineResponse>(
        "SELECT product_name_snapshot AS product_name, \
         CAST(quantity AS TEXT) AS quantity, \
         ROUND(unit_price_snapshot,2)||'' AS unit_price, \
         ROUND(quantity*unit_price_snapshot,2)||'' AS line_total \
         FROM order_items WHERE order_id=?1 AND is_voided=0 ORDER BY added_at,id",
    ).bind(&order_id).fetch_all(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    if items.is_empty() { return Err(StatusCode::BAD_REQUEST); }
    Ok(Json(BillPreviewResponse { order_id, order_number, order_type, table_number, status, subtotal: fmt2(subtotal), items }))
}

async fn pos_checkout(State(state): State<AppState>, headers: HeaderMap, Json(request): Json<PosCheckoutRequest>)
    -> Result<(StatusCode, Json<PaymentResponse>), StatusCode> {
    let user = authenticated_user(&state, &headers).await?;
    if user.must_change_password || !matches!(user.role.as_str(), "owner"|"cashier") { return Err(StatusCode::FORBIDDEN); }
    if !matches!(request.order_type.as_str(), "dine_in"|"takeaway") || request.items.is_empty() || request.items.len() > 100 {
        return Err(StatusCode::BAD_REQUEST);
    }
    let method = request.payment_method.as_deref().unwrap_or("cash").trim().to_lowercase();
    if !matches!(method.as_str(), "cash"|"card"|"bank_transfer"|"other") { return Err(StatusCode::BAD_REQUEST); }

    let mut tx = state.db.begin().await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let cash_session_id: Option<String> = sqlx::query_scalar("SELECT id FROM cash_sessions WHERE closed_at IS NULL")
        .fetch_optional(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let cash_session_id = cash_session_id.ok_or(StatusCode::CONFLICT)?;

    sqlx::query("INSERT INTO order_number_seq DEFAULT VALUES").execute(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let order_number: i64 = sqlx::query_scalar("SELECT last_insert_rowid()").fetch_one(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let customer_name = request.customer_name.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    let order_id = new_id();
    sqlx::query("INSERT INTO orders(id,order_number,type,table_id,customer_name,customer_phone,status,notes,opened_by,closed_at) VALUES(?1,?2,?3,NULL,?4,?5,'completed',?6,?7,datetime('now'))")
        .bind(&order_id).bind(order_number).bind(&request.order_type)
        .bind(&customer_name)
        .bind(request.customer_phone.as_deref().map(str::trim))
        .bind(request.notes.as_deref().map(str::trim)).bind(&user.id)
        .execute(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let mut subtotal = 0.0_f64;
    let mut receipt_items: Vec<BillLineResponse> = Vec::with_capacity(request.items.len());
    for item in &request.items {
        if !item.quantity.is_finite() || item.quantity <= 0.0 || item.quantity > 9999.0 { return Err(StatusCode::BAD_REQUEST); }
        let product: Option<(String, f64, bool)> = sqlx::query_as("SELECT name,current_price,is_available FROM products WHERE id=?1 AND is_active=1")
            .bind(&item.product_id).fetch_optional(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        let Some((pname, price, avail)) = product else { return Err(StatusCode::BAD_REQUEST); };
        if !avail { return Err(StatusCode::CONFLICT); }
        let line_total = price * item.quantity;
        subtotal += line_total;
        if !subtotal.is_finite() || subtotal > 99_999_999_999.0 { return Err(StatusCode::BAD_REQUEST); }
        let item_id = new_id();
        sqlx::query("INSERT INTO order_items(id,order_id,product_id,product_name_snapshot,unit_price_snapshot,quantity,special_instructions,added_by) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)")
            .bind(&item_id).bind(&order_id).bind(&item.product_id).bind(&pname).bind(price).bind(item.quantity)
            .bind(item.special_instructions.as_deref().map(str::trim)).bind(&user.id)
            .execute(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        let qty_str = if (item.quantity - item.quantity.round()).abs() < 1e-6 {
            format!("{}", item.quantity.round() as i64)
        } else {
            format!("{}", item.quantity)
        };
        receipt_items.push(BillLineResponse {
            product_name: pname,
            quantity: qty_str,
            unit_price: fmt2(price),
            line_total: fmt2(line_total),
        });
    }

    let (received_f, change) = if method == "cash" {
        let received = request.amount_received.as_deref().map(str::trim).unwrap_or("");
        if !valid_cash_amount(received) { return Err(StatusCode::BAD_REQUEST); }
        let r: f64 = received.parse().map_err(|_| StatusCode::BAD_REQUEST)?;
        if r + 1e-6 < subtotal { return Err(StatusCode::PAYMENT_REQUIRED); }
        (r, (r - subtotal).max(0.0))
    } else {
        (subtotal, 0.0)
    };

    sqlx::query("INSERT INTO bill_number_seq DEFAULT VALUES").execute(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let bill_number: i64 = sqlx::query_scalar("SELECT last_insert_rowid()").fetch_one(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let bill_id = new_id();
    sqlx::query("INSERT INTO bills(id,bill_number,order_id,subtotal,discount_amount,total_amount,created_by) VALUES(?1,?2,?3,?4,0,?4,?5)")
        .bind(&bill_id).bind(bill_number).bind(&order_id).bind(subtotal).bind(&user.id)
        .execute(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let payment_id = new_id();
    sqlx::query("INSERT INTO payments(id,bill_id,method,amount,amount_received,change_given,recorded_by,cash_session_id) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)")
        .bind(&payment_id).bind(&bill_id).bind(&method).bind(subtotal).bind(received_f).bind(change).bind(&user.id).bind(&cash_session_id)
        .execute(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let paid_at: String = sqlx::query_scalar("SELECT paid_at FROM payments WHERE id=?1")
        .bind(&payment_id).fetch_one(&mut *tx).await.unwrap_or_else(|_| colombo_now_timestamp());
    let profile = sqlx::query_as::<_, (String, String, String, String, String)>(
        "SELECT restaurant_name,address,phone,email,receipt_footer FROM restaurant_settings WHERE singleton_id=1",
    ).fetch_one(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    sqlx::query("INSERT INTO audit_logs(actor_id,action,entity_type,entity_id,details) VALUES(?1,'pos.checkout','bill',?2,?3)")
        .bind(&user.id).bind(&bill_id).bind(serde_json::json!({"bill_number":bill_number,"order_number":order_number,"total":fmt2(subtotal),"method":method}).to_string())
        .execute(&mut *tx).await.ok();
    tx.commit().await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok((StatusCode::CREATED, Json(PaymentResponse {
        bill_id, bill_number, order_id, order_number,
        order_type: request.order_type, customer_name, paid_at, cashier_name: user.display_name,
        subtotal: fmt2(subtotal), total_amount: fmt2(subtotal),
        amount_received: fmt2(received_f), change_given: fmt2(change), payment_method: method,
        restaurant_name: profile.0, restaurant_address: profile.1, restaurant_phone: profile.2, restaurant_email: profile.3, receipt_footer: profile.4,
        items: receipt_items, message: "Order completed and payment recorded.",
    })))
}

async fn pay_order_cash(State(state): State<AppState>, headers: HeaderMap, Path(order_id): Path<String>, Json(request): Json<CashPaymentRequest>)
    -> Result<(StatusCode, Json<PaymentResponse>), StatusCode> {
    let user = authenticated_user(&state, &headers).await?;
    if user.must_change_password || !matches!(user.role.as_str(), "owner"|"cashier") { return Err(StatusCode::FORBIDDEN); }
    let received = request.amount_received.trim();
    if !valid_cash_amount(received) { return Err(StatusCode::BAD_REQUEST); }
    let mut tx = state.db.begin().await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let order: Option<(i64, String, Option<String>, String)> = sqlx::query_as("SELECT order_number,type,customer_name,status FROM orders WHERE id=?1")
        .bind(&order_id).fetch_optional(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let Some((order_number, order_type, customer_name, status)) = order else { return Err(StatusCode::NOT_FOUND); };
    if !matches!(status.as_str(), "open"|"submitted"|"preparing"|"ready"|"served") { return Err(StatusCode::CONFLICT); }
    let (subtotal, item_count): (f64, i64) = sqlx::query_as(
        "SELECT COALESCE(SUM(CASE WHEN is_voided=0 THEN quantity*unit_price_snapshot ELSE 0 END),0), \
         SUM(CASE WHEN is_voided=0 THEN 1 ELSE 0 END) FROM order_items WHERE order_id=?1",
    ).bind(&order_id).fetch_one(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    if item_count == 0 { return Err(StatusCode::BAD_REQUEST); }
    let cash_session_id: Option<String> = sqlx::query_scalar("SELECT id FROM cash_sessions WHERE closed_at IS NULL")
        .fetch_optional(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let cash_session_id = cash_session_id.ok_or(StatusCode::CONFLICT)?;
    let receipt_items = sqlx::query_as::<_, BillLineResponse>(
        "SELECT product_name_snapshot AS product_name,CAST(quantity AS TEXT) AS quantity, \
         ROUND(unit_price_snapshot,2)||'' AS unit_price,ROUND(quantity*unit_price_snapshot,2)||'' AS line_total \
         FROM order_items WHERE order_id=?1 AND is_voided=0 ORDER BY added_at,id",
    ).bind(&order_id).fetch_all(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let received_f: f64 = received.parse().map_err(|_| StatusCode::BAD_REQUEST)?;
    if received_f < subtotal { return Err(StatusCode::PAYMENT_REQUIRED); }
    let change = received_f - subtotal;

    sqlx::query("INSERT INTO bill_number_seq DEFAULT VALUES").execute(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let bill_number: i64 = sqlx::query_scalar("SELECT last_insert_rowid()").fetch_one(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let bill_id = new_id();
    sqlx::query("INSERT INTO bills(id,bill_number,order_id,subtotal,discount_amount,total_amount,created_by) VALUES(?1,?2,?3,?4,0,?4,?5)")
        .bind(&bill_id).bind(bill_number).bind(&order_id).bind(subtotal).bind(&user.id)
        .execute(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let payment_id = new_id();
    sqlx::query("INSERT INTO payments(id,bill_id,method,amount,amount_received,change_given,recorded_by,cash_session_id) VALUES(?1,?2,'cash',?3,?4,?5,?6,?7)")
        .bind(&payment_id).bind(&bill_id).bind(subtotal).bind(received_f).bind(change).bind(&user.id).bind(&cash_session_id)
        .execute(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let paid_at: String = sqlx::query_scalar("SELECT paid_at FROM payments WHERE id=?1")
        .bind(&payment_id).fetch_one(&mut *tx).await.unwrap_or_else(|_| colombo_now_timestamp());
    sqlx::query("UPDATE orders SET status='completed',closed_at=datetime('now') WHERE id=?1")
        .bind(&order_id).execute(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let profile = sqlx::query_as::<_, (String, String, String, String, String)>(
        "SELECT restaurant_name,address,phone,email,receipt_footer FROM restaurant_settings WHERE singleton_id=1",
    ).fetch_one(&mut *tx).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    sqlx::query("INSERT INTO audit_logs(actor_id,action,entity_type,entity_id,details) VALUES(?1,'payment.cash_received','bill',?2,?3)")
        .bind(&user.id).bind(&bill_id).bind(serde_json::json!({"bill_number":bill_number,"total":fmt2(subtotal),"method":"cash"}).to_string())
        .execute(&mut *tx).await.ok();
    tx.commit().await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok((StatusCode::CREATED, Json(PaymentResponse {
        bill_id, bill_number, order_id, order_number, order_type, customer_name, paid_at, cashier_name: user.display_name,
        subtotal: fmt2(subtotal), total_amount: fmt2(subtotal),
        amount_received: fmt2(received_f), change_given: fmt2(change), payment_method: "cash".to_string(),
        restaurant_name: profile.0, restaurant_address: profile.1, restaurant_phone: profile.2, restaurant_email: profile.3, receipt_footer: profile.4,
        items: receipt_items, message: "Payment recorded and order closed.",
    })))
}

async fn list_bill_history(State(state): State<AppState>, headers: HeaderMap)
    -> Result<Json<Vec<BillHistoryResponse>>, StatusCode> {
    let user = authenticated_user(&state, &headers).await?;
    if user.must_change_password || !matches!(user.role.as_str(), "owner"|"cashier") { return Err(StatusCode::FORBIDDEN); }
    let rows = sqlx::query_as::<_, BillHistoryResponse>(
        "SELECT b.id,b.bill_number,o.order_number,o.type AS order_type,t.table_number,o.customer_name, \
         ROUND(b.total_amount,2)||'' AS total_amount,p.method AS payment_method, \
         p.paid_at,u.display_name AS cashier_name \
         FROM bills b JOIN orders o ON o.id=b.order_id LEFT JOIN dining_tables t ON t.id=o.table_id \
         JOIN payments p ON p.bill_id=b.id JOIN users u ON u.id=b.created_by \
         WHERE b.status='issued' AND p.status='paid' ORDER BY p.paid_at DESC LIMIT 500",
    ).fetch_all(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(rows))
}

async fn get_bill_receipt(State(state): State<AppState>, headers: HeaderMap, Path(bill_id): Path<String>)
    -> Result<Json<BillReceiptResponse>, StatusCode> {
    let user = authenticated_user(&state, &headers).await?;
    if user.must_change_password || !matches!(user.role.as_str(), "owner"|"cashier") { return Err(StatusCode::FORBIDDEN); }
    let row: Option<(String,i64,i64,String,Option<String>,Option<String>,f64,f64,Option<f64>,Option<f64>,String,String,String)> = sqlx::query_as(
        "SELECT b.id,b.bill_number,o.order_number,o.type,t.table_number,o.customer_name,b.subtotal,b.total_amount,p.amount_received,p.change_given,p.method,p.paid_at,u.display_name \
         FROM bills b JOIN orders o ON o.id=b.order_id LEFT JOIN dining_tables t ON t.id=o.table_id \
         JOIN payments p ON p.bill_id=b.id JOIN users u ON u.id=b.created_by WHERE b.id=?1 AND p.status='paid'",
    ).bind(&bill_id).fetch_optional(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let Some(r) = row else { return Err(StatusCode::NOT_FOUND); };
    let items = sqlx::query_as::<_, BillLineResponse>(
        "SELECT product_name_snapshot AS product_name,CAST(quantity AS TEXT) AS quantity, \
         ROUND(unit_price_snapshot,2)||'' AS unit_price,ROUND(quantity*unit_price_snapshot,2)||'' AS line_total \
         FROM order_items WHERE order_id=(SELECT order_id FROM bills WHERE id=?1) AND is_voided=0 ORDER BY added_at,id",
    ).bind(&bill_id).fetch_all(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let profile: (String,String,String,String,String) = sqlx::query_as(
        "SELECT restaurant_name,address,phone,email,receipt_footer FROM restaurant_settings WHERE singleton_id=1",
    ).fetch_one(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(BillReceiptResponse { id: r.0, bill_number: r.1, order_number: r.2, order_type: r.3, table_number: r.4, customer_name: r.5, subtotal: fmt2(r.6), total_amount: fmt2(r.7), amount_received: fmt2(r.8.unwrap_or(0.0)), change_given: fmt2(r.9.unwrap_or(0.0)), payment_method: r.10, paid_at: r.11, cashier_name: r.12, restaurant_name: profile.0, restaurant_address: profile.1, restaurant_phone: profile.2, restaurant_email: profile.3, receipt_footer: profile.4, items }))
}

// ---------------------------------------------------------------------------
// Expenses
// ---------------------------------------------------------------------------

async fn list_expense_categories(State(state): State<AppState>, headers: HeaderMap)
    -> Result<Json<Vec<ExpenseCategoryResponse>>, StatusCode> {
    let user = authenticated_user(&state, &headers).await?;
    if user.must_change_password { return Err(StatusCode::FORBIDDEN); }
    let rows = sqlx::query_as::<_, ExpenseCategoryResponse>(
        "SELECT id,name,is_active FROM expense_categories ORDER BY name",
    ).fetch_all(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(rows))
}

async fn create_expense_category(State(state): State<AppState>, headers: HeaderMap, Json(request): Json<CreateExpenseCategoryRequest>)
    -> Result<(StatusCode, Json<ExpenseCategoryResponse>), StatusCode> {
    let owner = require_owner(&state, &headers).await?;
    let name = request.name.trim();
    if name.is_empty() || name.len() > 80 { return Err(StatusCode::BAD_REQUEST); }
    let id = new_id();
    sqlx::query("INSERT INTO expense_categories(id,name) VALUES(?1,?2)")
        .bind(&id).bind(name)
        .execute(&state.db).await.map_err(|e| if e.to_string().contains("UNIQUE") { StatusCode::CONFLICT } else { StatusCode::INTERNAL_SERVER_ERROR })?;
    sqlx::query("INSERT INTO audit_logs(actor_id,action,entity_type,entity_id,details) VALUES(?1,'expense_category.created','expense_category',?2,?3)")
        .bind(&owner.id).bind(&id).bind(serde_json::json!({"name":name}).to_string()).execute(&state.db).await.ok();
    Ok((StatusCode::CREATED, Json(ExpenseCategoryResponse { id, name: name.to_string(), is_active: true })))
}

async fn list_expenses(State(state): State<AppState>, headers: HeaderMap)
    -> Result<Json<Vec<ExpenseResponse>>, StatusCode> {
    let user = authenticated_user(&state, &headers).await?;
    if user.must_change_password || !matches!(user.role.as_str(), "owner"|"cashier") { return Err(StatusCode::FORBIDDEN); }
    let rows = sqlx::query_as::<_, ExpenseResponse>(
        "SELECT e.id,e.expense_number,e.category,e.description,ROUND(e.amount,2)||'' AS amount, \
         e.method,e.status,e.receipt_reference,u.display_name AS recorded_by, \
         e.recorded_at,cu.display_name AS cancelled_by,e.cancelled_at,e.cancellation_reason \
         FROM expenses e JOIN users u ON u.id=e.recorded_by LEFT JOIN users cu ON cu.id=e.cancelled_by \
         ORDER BY e.recorded_at DESC LIMIT 200",
    ).fetch_all(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(rows))
}

async fn create_expense(State(state): State<AppState>, headers: HeaderMap, Json(request): Json<CreateExpenseRequest>)
    -> Result<(StatusCode, Json<ExpenseResponse>), StatusCode> {
    let user = authenticated_user(&state, &headers).await?;
    if user.must_change_password || !matches!(user.role.as_str(), "owner"|"cashier") { return Err(StatusCode::FORBIDDEN); }
    let resolved_category = if let Some(ref cat) = request.category {
        cat.trim().to_string()
    } else if let Some(ref cat_id) = request.category_id {
        sqlx::query_scalar::<_, String>("SELECT name FROM expense_categories WHERE id=?1")
            .bind(cat_id.trim())
            .fetch_optional(&state.db)
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
            .unwrap_or_default()
    } else {
        String::new()
    };
    let category = resolved_category.as_str();
    let description = request.description.trim();
    let method = request.method.trim().to_lowercase();
    if category.is_empty() || category.len() > 80 || description.is_empty() || description.len() > 500 { return Err(StatusCode::BAD_REQUEST); }
    if !valid_cash_amount(request.amount.trim()) { return Err(StatusCode::BAD_REQUEST); }
    if !matches!(method.as_str(), "cash"|"card"|"bank_transfer"|"other") { return Err(StatusCode::BAD_REQUEST); }
    let receipt = request.receipt_reference.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let amount: f64 = request.amount.trim().parse().map_err(|_| StatusCode::BAD_REQUEST)?;
    let cash_session_id: Option<String> = if method == "cash" {
        let sess: Option<String> = sqlx::query_scalar("SELECT id FROM cash_sessions WHERE closed_at IS NULL")
            .fetch_optional(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        Some(sess.ok_or(StatusCode::CONFLICT)?)
    } else { None };
    sqlx::query("INSERT INTO expense_number_seq DEFAULT VALUES").execute(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let expense_number: i64 = sqlx::query_scalar("SELECT last_insert_rowid()").fetch_one(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let id = new_id();
    sqlx::query("INSERT INTO expenses(id,expense_number,category,description,amount,method,receipt_reference,recorded_by,cash_session_id) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)")
        .bind(&id).bind(expense_number).bind(category).bind(description).bind(amount).bind(&method).bind(receipt).bind(&user.id).bind(&cash_session_id)
        .execute(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    sqlx::query("INSERT INTO audit_logs(actor_id,action,entity_type,entity_id,details) VALUES(?1,'expense.recorded','expense',?2,?3)")
        .bind(&user.id).bind(&id).bind(serde_json::json!({"category":category,"amount":fmt2(amount),"method":method}).to_string()).execute(&state.db).await.ok();
    Ok((StatusCode::CREATED, Json(ExpenseResponse { id, expense_number, category: category.to_string(), description: description.to_string(), amount: fmt2(amount), method, status: "active".to_string(), receipt_reference: receipt.map(str::to_string), recorded_by: user.display_name, recorded_at: "now".to_string(), cancelled_by: None, cancelled_at: None, cancellation_reason: None })))
}

async fn cancel_expense(State(state): State<AppState>, headers: HeaderMap, Path(expense_id): Path<String>, Json(request): Json<CancelExpenseRequest>)
    -> Result<Json<MessageResponse>, StatusCode> {
    let owner = require_owner(&state, &headers).await?;
    let reason = request.reason.trim();
    if reason.len() < 5 || reason.len() > 500 { return Err(StatusCode::BAD_REQUEST); }
    let expense: Option<(String, Option<String>)> = sqlx::query_as("SELECT status,cash_session_id FROM expenses WHERE id=?1")
        .bind(&expense_id).fetch_optional(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let (status, cash_session_id) = expense.ok_or(StatusCode::NOT_FOUND)?;
    if status != "active" { return Err(StatusCode::CONFLICT); }
    if let Some(ref sess_id) = cash_session_id {
        let closed: bool = sqlx::query_scalar("SELECT closed_at IS NOT NULL FROM cash_sessions WHERE id=?1")
            .bind(sess_id).fetch_one(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        if closed { return Err(StatusCode::CONFLICT); }
    }
    sqlx::query("UPDATE expenses SET status='cancelled',cancelled_by=?1,cancelled_at=datetime('now'),cancellation_reason=?2 WHERE id=?3")
        .bind(&owner.id).bind(reason).bind(&expense_id).execute(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    sqlx::query("INSERT INTO audit_logs(actor_id,action,entity_type,entity_id,details) VALUES(?1,'expense.cancelled','expense',?2,?3)")
        .bind(&owner.id).bind(&expense_id).bind(serde_json::json!({"reason":reason}).to_string()).execute(&state.db).await.ok();
    Ok(Json(MessageResponse { message: "Expense cancelled and audit record saved." }))
}

// ---------------------------------------------------------------------------
// Cash sessions
// ---------------------------------------------------------------------------

async fn get_cash_session(State(state): State<AppState>, headers: HeaderMap)
    -> Result<Json<Option<CashSessionResponse>>, StatusCode> {
    let user = authenticated_user(&state, &headers).await?;
    if user.must_change_password { return Err(StatusCode::FORBIDDEN); }
    let session: Option<(String,String,f64,String,Option<String>,Option<f64>,Option<f64>,Option<f64>,Option<String>)> = sqlx::query_as(
        "SELECT cs.id,cs.business_date,cs.opening_cash,u.display_name, \
         cu.display_name,cs.actual_closing_cash,cs.expected_closing_cash,cs.variance,cs.closed_at,cs.opened_at \
         FROM cash_sessions cs JOIN users u ON u.id=cs.opened_by LEFT JOIN users cu ON cu.id=cs.closed_by \
         WHERE cs.business_date=(SELECT MAX(business_date) FROM cash_sessions)",
    ).fetch_optional(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    if session.is_none() { return Ok(Json(None)); }
    let s = session.unwrap();
    let cash_sales: f64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(CASE WHEN method='cash' AND status='paid' THEN amount ELSE 0 END),0) FROM payments WHERE cash_session_id=?1",
    ).bind(&s.0).fetch_one(&state.db).await.unwrap_or(0.0);
    let cash_expenses: f64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(CASE WHEN method='cash' AND status='active' THEN amount ELSE 0 END),0) FROM expenses WHERE cash_session_id=?1",
    ).bind(&s.0).fetch_one(&state.db).await.unwrap_or(0.0);
    let expected = s.5.unwrap_or(s.2 + cash_sales - cash_expenses);
    let opened_at: String = sqlx::query_scalar("SELECT opened_at FROM cash_sessions WHERE id=?1").bind(&s.0).fetch_one(&state.db).await.unwrap_or_default();
    Ok(Json(Some(CashSessionResponse {
        id: s.0, business_date: s.1, opening_cash: fmt2(s.2), cash_sales: fmt2(cash_sales), cash_expenses: fmt2(cash_expenses),
        expected_closing_cash: fmt2(expected), opened_by: s.3, opened_at,
        closed_by: s.4, actual_closing_cash: s.5.map(fmt2), variance: s.7.map(fmt2), closed_at: s.8,
    })))
}

async fn open_cash_session(State(state): State<AppState>, headers: HeaderMap, Json(request): Json<OpenCashSessionRequest>)
    -> Result<(StatusCode, Json<CashSessionResponse>), StatusCode> {
    let user = authenticated_user(&state, &headers).await?;
    if user.must_change_password || !matches!(user.role.as_str(), "owner"|"cashier") { return Err(StatusCode::FORBIDDEN); }
    if !valid_cash_amount(&request.opening_cash) { return Err(StatusCode::BAD_REQUEST); }
    let opening_cash: f64 = request.opening_cash.trim().parse().map_err(|_| StatusCode::BAD_REQUEST)?;
    let business_date = colombo_today();
    let open_exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM cash_sessions WHERE closed_at IS NULL)")
        .fetch_one(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    if open_exists { return Err(StatusCode::CONFLICT); }
    let id = new_id();
    sqlx::query("INSERT INTO cash_sessions(id,opened_by,opening_cash,business_date) VALUES(?1,?2,?3,?4)")
        .bind(&id).bind(&user.id).bind(opening_cash).bind(&business_date)
        .execute(&state.db).await.map_err(|e| {
            if e.to_string().contains("UNIQUE") { StatusCode::CONFLICT }
            else { tracing::error!(?e, "open cash session"); StatusCode::INTERNAL_SERVER_ERROR }
        })?;
    sqlx::query("INSERT INTO audit_logs(actor_id,action,entity_type,entity_id,details) VALUES(?1,'cash_session.opened','cash_session',?2,?3)")
        .bind(&user.id).bind(&id).bind(serde_json::json!({"opening_cash":fmt2(opening_cash)}).to_string()).execute(&state.db).await.ok();
    Ok((StatusCode::CREATED, Json(CashSessionResponse {
        id, business_date, opening_cash: fmt2(opening_cash), cash_sales: "0.00".to_string(), cash_expenses: "0.00".to_string(),
        expected_closing_cash: fmt2(opening_cash), opened_by: user.display_name,
        opened_at: "now".to_string(), closed_by: None, actual_closing_cash: None, variance: None, closed_at: None,
    })))
}

async fn close_cash_session(State(state): State<AppState>, headers: HeaderMap, Path(session_id): Path<String>, Json(request): Json<CloseCashSessionRequest>)
    -> Result<Json<CashSessionResponse>, StatusCode> {
    let user = authenticated_user(&state, &headers).await?;
    if user.must_change_password || !matches!(user.role.as_str(), "owner"|"cashier") { return Err(StatusCode::FORBIDDEN); }
    if !valid_cash_amount(&request.actual_closing_cash) { return Err(StatusCode::BAD_REQUEST); }
    let session: Option<(f64, String, Option<String>)> = sqlx::query_as("SELECT opening_cash,business_date,closed_at FROM cash_sessions WHERE id=?1")
        .bind(&session_id).fetch_optional(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let (opening_cash, business_date, closed_at) = session.ok_or(StatusCode::NOT_FOUND)?;
    if closed_at.is_some() { return Err(StatusCode::CONFLICT); }
    let cash_sales: f64 = sqlx::query_scalar("SELECT COALESCE(SUM(CASE WHEN method='cash' AND status='paid' THEN amount ELSE 0 END),0) FROM payments WHERE cash_session_id=?1")
        .bind(&session_id).fetch_one(&state.db).await.unwrap_or(0.0);
    let cash_expenses: f64 = sqlx::query_scalar("SELECT COALESCE(SUM(CASE WHEN method='cash' AND status='active' THEN amount ELSE 0 END),0) FROM expenses WHERE cash_session_id=?1")
        .bind(&session_id).fetch_one(&state.db).await.unwrap_or(0.0);
    let expected = opening_cash + cash_sales - cash_expenses;
    let actual: f64 = request.actual_closing_cash.trim().parse().map_err(|_| StatusCode::BAD_REQUEST)?;
    let variance = actual - expected;
    sqlx::query("UPDATE cash_sessions SET closed_by=?1,actual_closing_cash=?2,expected_closing_cash=?3,variance=?4,closed_at=datetime('now') WHERE id=?5")
        .bind(&user.id).bind(actual).bind(expected).bind(variance).bind(&session_id)
        .execute(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    sqlx::query("INSERT INTO audit_logs(actor_id,action,entity_type,entity_id,details) VALUES(?1,'cash_session.closed','cash_session',?2,?3)")
        .bind(&user.id).bind(&session_id).bind(serde_json::json!({"business_date":business_date,"variance":fmt2(variance)}).to_string()).execute(&state.db).await.ok();
    if let Ok(Some((enabled, recipient_email, send_time))) = sqlx::query_as::<_, (i64, String, String)>(
        "SELECT enabled, recipient_email, send_time FROM email_delivery_settings WHERE singleton_id=1",
    )
    .fetch_optional(&state.db)
    .await
    {
        if enabled != 0 && send_time == "on_close" && !recipient_email.trim().is_empty() {
            let job_id = Uuid::new_v4().to_string();
            sqlx::query(
                "INSERT OR IGNORE INTO email_delivery_jobs(id,job_type,business_date,recipient_email,next_attempt_at) VALUES(?1,'daily_report',?2,?3,datetime('now'))",
            )
            .bind(&job_id)
            .bind(&business_date)
            .bind(&recipient_email)
            .execute(&state.db)
            .await
            .ok();
        }
    }
    Ok(Json(CashSessionResponse {
        id: session_id, business_date, opening_cash: fmt2(opening_cash), cash_sales: fmt2(cash_sales), cash_expenses: fmt2(cash_expenses),
        expected_closing_cash: fmt2(expected), opened_by: "".to_string(), opened_at: "".to_string(),
        closed_by: Some(user.display_name), actual_closing_cash: Some(fmt2(actual)), variance: Some(fmt2(variance)), closed_at: Some("now".to_string()),
    }))
}

async fn list_cash_sessions(State(state): State<AppState>, headers: HeaderMap)
    -> Result<Json<Vec<CashSessionResponse>>, StatusCode> {
    let user = authenticated_user(&state, &headers).await?;
    if user.must_change_password || !matches!(user.role.as_str(), "owner"|"cashier") { return Err(StatusCode::FORBIDDEN); }
    let rows: Vec<(String,String,f64,String,String,Option<String>,Option<f64>,Option<f64>,Option<f64>,Option<String>,f64,f64)> = sqlx::query_as(
        "SELECT cs.id,cs.business_date,cs.opening_cash,u.display_name,cs.opened_at, \
         cu.display_name,cs.actual_closing_cash,cs.expected_closing_cash,cs.variance,cs.closed_at, \
         COALESCE((SELECT SUM(p.amount) FROM payments p WHERE p.cash_session_id=cs.id AND p.method='cash' AND p.status='paid'),0.0), \
         COALESCE((SELECT SUM(e.amount) FROM expenses e WHERE e.cash_session_id=cs.id AND e.method='cash' AND e.status='active'),0.0) \
         FROM cash_sessions cs JOIN users u ON u.id=cs.opened_by LEFT JOIN users cu ON cu.id=cs.closed_by \
         ORDER BY cs.business_date DESC LIMIT 120",
    ).fetch_all(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(rows.into_iter().map(|r| {
        let expected = r.7.unwrap_or(r.2 + r.10 - r.11);
        CashSessionResponse {
            id: r.0, business_date: r.1, opening_cash: fmt2(r.2),
            cash_sales: fmt2(r.10), cash_expenses: fmt2(r.11),
            expected_closing_cash: fmt2(expected), opened_by: r.3, opened_at: r.4,
            closed_by: r.5, actual_closing_cash: r.6.map(fmt2), variance: r.8.map(fmt2), closed_at: r.9,
        }
    }).collect()))
}

// ---------------------------------------------------------------------------
// Reports
// ---------------------------------------------------------------------------

pub(crate) async fn report_payload(db: &SqlitePool, from: &str, to: &str) -> Result<serde_json::Value, StatusCode> {
    report_payload_filtered(db, from, to, None, None, None).await
}

pub(crate) async fn report_payload_filtered(
    db: &SqlitePool,
    from: &str,
    to: &str,
    order_type: Option<&str>,
    payment_method: Option<&str>,
    expense_category: Option<&str>,
) -> Result<serde_json::Value, StatusCode> {
    let restaurant_name: String = sqlx::query_scalar("SELECT restaurant_name FROM restaurant_settings WHERE singleton_id=1")
        .fetch_one(db).await.unwrap_or_else(|_| "Foodora Restaurant".to_string());
    let generated_at = colombo_now_timestamp();

    let (sales, bill_count, avg_bill): (f64, i64, f64) = sqlx::query_as(
        "SELECT COALESCE(SUM(b.total_amount),0.0), COUNT(DISTINCT b.id), COALESCE(AVG(b.total_amount),0.0) \
         FROM bills b JOIN orders o ON o.id=b.order_id JOIN payments p ON p.bill_id=b.id \
         WHERE b.status='issued' AND p.status='paid' \
         AND date(datetime(p.paid_at,'+5 hours','+30 minutes')) BETWEEN ?1 AND ?2 \
         AND (?3 IS NULL OR o.type=?3) AND (?4 IS NULL OR p.method=?4)",
    ).bind(from).bind(to).bind(order_type).bind(payment_method)
     .fetch_one(db).await.map_err(|e| { tracing::error!(?e, "report summary"); StatusCode::INTERNAL_SERVER_ERROR })?;

    let expenses_total: f64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(amount),0.0) FROM expenses WHERE status='active' \
         AND date(datetime(recorded_at,'+5 hours','+30 minutes')) BETWEEN ?1 AND ?2 \
         AND (?3 IS NULL OR category=?3) AND (?4 IS NULL OR method=?4)",
    ).bind(from).bind(to).bind(expense_category).bind(payment_method)
     .fetch_one(db).await.map_err(|e| { tracing::error!(?e, "report expenses_total"); StatusCode::INTERNAL_SERVER_ERROR })?;

    let cash_in_opening: f64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(opening_cash),0.0) FROM cash_sessions WHERE business_date BETWEEN ?1 AND ?2",
    ).bind(from).bind(to).fetch_one(db).await.unwrap_or(0.0);

    let daily_sales_rows: Vec<(String, f64, i64)> = sqlx::query_as(
        "SELECT date(datetime(p.paid_at,'+5 hours','+30 minutes')) AS day, \
         SUM(b.total_amount) AS sales, COUNT(DISTINCT b.id) AS bills \
         FROM bills b JOIN orders o ON o.id=b.order_id JOIN payments p ON p.bill_id=b.id \
         WHERE b.status='issued' AND p.status='paid' \
         AND date(datetime(p.paid_at,'+5 hours','+30 minutes')) BETWEEN ?1 AND ?2 \
         AND (?3 IS NULL OR o.type=?3) AND (?4 IS NULL OR p.method=?4) \
         GROUP BY day ORDER BY day",
    ).bind(from).bind(to).bind(order_type).bind(payment_method)
     .fetch_all(db).await.map_err(|e| { tracing::error!(?e, "report daily_rows"); StatusCode::INTERNAL_SERVER_ERROR })?;

    let daily_expense_rows: Vec<(String, f64)> = sqlx::query_as(
        "SELECT date(datetime(recorded_at,'+5 hours','+30 minutes')) AS day, COALESCE(SUM(amount),0.0) \
         FROM expenses WHERE status='active' \
         AND date(datetime(recorded_at,'+5 hours','+30 minutes')) BETWEEN ?1 AND ?2 \
         AND (?3 IS NULL OR category=?3) AND (?4 IS NULL OR method=?4) \
         GROUP BY day ORDER BY day",
    ).bind(from).bind(to).bind(expense_category).bind(payment_method)
     .fetch_all(db).await.unwrap_or_default();

    let mut daily_map: std::collections::BTreeMap<String, (f64, i64, f64)> = std::collections::BTreeMap::new();
    for (d, s, b) in daily_sales_rows {
        daily_map.insert(d, (s, b, 0.0));
    }
    for (d, ex) in daily_expense_rows {
        daily_map.entry(d).and_modify(|e| e.2 = ex).or_insert((0.0, 0, ex));
    }

    let payment_rows: Vec<(String, f64, i64)> = sqlx::query_as(
        "SELECT p.method, SUM(p.amount), COUNT(*) \
         FROM payments p JOIN bills b ON b.id=p.bill_id JOIN orders o ON o.id=b.order_id \
         WHERE b.status='issued' AND p.status='paid' \
         AND date(datetime(p.paid_at,'+5 hours','+30 minutes')) BETWEEN ?1 AND ?2 \
         AND (?3 IS NULL OR o.type=?3) AND (?4 IS NULL OR p.method=?4) \
         GROUP BY p.method ORDER BY p.method",
    ).bind(from).bind(to).bind(order_type).bind(payment_method)
     .fetch_all(db).await.map_err(|e| { tracing::error!(?e, "report payment_rows"); StatusCode::INTERNAL_SERVER_ERROR })?;

    let service_rows: Vec<(String, f64, i64)> = sqlx::query_as(
        "SELECT o.type, SUM(b.total_amount), COUNT(DISTINCT b.id) \
         FROM bills b JOIN orders o ON o.id=b.order_id JOIN payments p ON p.bill_id=b.id \
         WHERE b.status='issued' AND p.status='paid' \
         AND date(datetime(p.paid_at,'+5 hours','+30 minutes')) BETWEEN ?1 AND ?2 \
         AND (?3 IS NULL OR o.type=?3) AND (?4 IS NULL OR p.method=?4) \
         GROUP BY o.type ORDER BY o.type",
    ).bind(from).bind(to).bind(order_type).bind(payment_method)
     .fetch_all(db).await.map_err(|e| { tracing::error!(?e, "report service_rows"); StatusCode::INTERNAL_SERVER_ERROR })?;

    let expense_rows: Vec<(String, f64, i64)> = sqlx::query_as(
        "SELECT category, SUM(amount), COUNT(*) FROM expenses WHERE status='active' \
         AND date(datetime(recorded_at,'+5 hours','+30 minutes')) BETWEEN ?1 AND ?2 \
         AND (?3 IS NULL OR category=?3) AND (?4 IS NULL OR method=?4) \
         GROUP BY category ORDER BY SUM(amount) DESC",
    ).bind(from).bind(to).bind(expense_category).bind(payment_method)
     .fetch_all(db).await.map_err(|e| { tracing::error!(?e, "report expense_rows"); StatusCode::INTERNAL_SERVER_ERROR })?;

    let session_rows: Vec<(String, f64, f64, f64, Option<f64>, Option<f64>, Option<f64>, Option<String>, String, String, Option<String>)> = sqlx::query_as(
        "SELECT cs.business_date,cs.opening_cash, \
         COALESCE((SELECT SUM(p.amount) FROM payments p WHERE p.cash_session_id=cs.id AND p.method='cash' AND p.status='paid'),0.0), \
         COALESCE((SELECT SUM(e.amount) FROM expenses e WHERE e.cash_session_id=cs.id AND e.method='cash' AND e.status='active'),0.0), \
         cs.expected_closing_cash, cs.actual_closing_cash, cs.variance, cs.closed_at, \
         u.display_name, datetime(cs.opened_at,'+5 hours','+30 minutes'), cu.display_name \
         FROM cash_sessions cs JOIN users u ON u.id=cs.opened_by LEFT JOIN users cu ON cu.id=cs.closed_by \
         WHERE cs.business_date BETWEEN ?1 AND ?2 ORDER BY cs.business_date DESC",
    ).bind(from).bind(to).fetch_all(db).await.map_err(|e| { tracing::error!(?e, "report session_rows"); StatusCode::INTERNAL_SERVER_ERROR })?;

    let order_payment_rows: Vec<(i64, i64, String, String, Option<String>, Option<String>, f64, f64, Option<f64>, Option<f64>, String, String)> = sqlx::query_as(
        "SELECT b.bill_number, o.order_number, datetime(p.paid_at,'+5 hours','+30 minutes'), o.type, o.customer_name, \
         (SELECT GROUP_CONCAT(oi.product_name_snapshot||' x'||CAST(CAST(oi.quantity AS INTEGER) AS TEXT), ', ') FROM order_items oi WHERE oi.order_id=o.id AND oi.is_voided=0), \
         b.subtotal, b.total_amount, p.amount_received, p.change_given, p.method, u.display_name \
         FROM bills b JOIN orders o ON o.id=b.order_id JOIN payments p ON p.bill_id=b.id JOIN users u ON u.id=b.created_by \
         WHERE b.status='issued' AND p.status='paid' \
         AND date(datetime(p.paid_at,'+5 hours','+30 minutes')) BETWEEN ?1 AND ?2 \
         AND (?3 IS NULL OR o.type=?3) AND (?4 IS NULL OR p.method=?4) \
         ORDER BY p.paid_at DESC LIMIT 2000",
    ).bind(from).bind(to).bind(order_type).bind(payment_method)
     .fetch_all(db).await.map_err(|e| { tracing::error!(?e, "report order_payment_rows"); StatusCode::INTERNAL_SERVER_ERROR })?;

    let expense_detail_rows: Vec<(i64, String, String, String, String, f64, String, Option<String>, String, Option<String>)> = sqlx::query_as(
        "SELECT e.expense_number, datetime(e.recorded_at,'+5 hours','+30 minutes'), e.category, e.description, \
         e.method, e.amount, e.status, e.receipt_reference, u.display_name, e.cancellation_reason \
         FROM expenses e JOIN users u ON u.id=e.recorded_by \
         WHERE date(datetime(e.recorded_at,'+5 hours','+30 minutes')) BETWEEN ?1 AND ?2 \
         AND (?3 IS NULL OR e.category=?3) AND (?4 IS NULL OR e.method=?4) \
         ORDER BY e.recorded_at DESC LIMIT 2000",
    ).bind(from).bind(to).bind(expense_category).bind(payment_method)
     .fetch_all(db).await.map_err(|e| { tracing::error!(?e, "report expense_detail_rows"); StatusCode::INTERNAL_SERVER_ERROR })?;

    let daily = serde_json::Value::Array(daily_map.iter().map(|(d, (s, b, ex))| serde_json::json!({"date":d,"sales":fmt2(*s),"bills":b,"expenses":fmt2(*ex)})).collect());
    let payment_breakdown = serde_json::Value::Array(payment_rows.iter().map(|(m, a, t)| serde_json::json!({"method":m,"amount":fmt2(*a),"transactions":t})).collect());
    let service_breakdown = serde_json::Value::Array(service_rows.iter().map(|(s, a, b)| serde_json::json!({"service":s,"amount":fmt2(*a),"bills":b})).collect());
    let expense_breakdown = serde_json::Value::Array(expense_rows.iter().map(|(c, a, r)| serde_json::json!({"category":c,"amount":fmt2(*a),"records":r})).collect());
    let cash_sessions = serde_json::Value::Array(session_rows.iter().map(|(bd, op, cs, ce, exp, act, var, ca, ob, oa, cb)| serde_json::json!({
        "business_date":bd,"opening_cash":fmt2(*op),"cash_sales":fmt2(*cs),"cash_expenses":fmt2(*ce),
        "expected_closing_cash":exp.map(fmt2),"actual_closing_cash":act.map(fmt2),"variance":var.map(fmt2),
        "closed_at":ca,"opened_by":ob,"opened_at":oa,"closed_by":cb
    })).collect());
    let order_payments = serde_json::Value::Array(order_payment_rows.iter().map(|(bn, on, pa, ot, cn, items, sub, tot, rec, chg, pm, cash)| serde_json::json!({
        "bill_number":bn,"order_number":on,"paid_at":pa,"order_type":ot,"customer_name":cn,
        "items_summary":items.as_deref().unwrap_or(""),"subtotal":fmt2(*sub),"total_amount":fmt2(*tot),
        "amount_received":fmt2(rec.unwrap_or(*tot)),"change_given":fmt2(chg.unwrap_or(0.0)),
        "payment_method":pm,"cashier_name":cash
    })).collect());
    let expenses_detail = serde_json::Value::Array(expense_detail_rows.iter().map(|(en, ra, cat, desc, m, amt, st, rref, rb, creason)| serde_json::json!({
        "expense_number":en,"recorded_at":ra,"category":cat,"description":desc,"method":m,
        "amount":fmt2(*amt),"status":st,"receipt_reference":rref,"recorded_by":rb,"cancellation_reason":creason
    })).collect());

    Ok(serde_json::json!({
        "restaurant_name": restaurant_name, "generated_at": generated_at,
        "from": from, "to": to, "timezone": "Asia/Colombo",
        "filters": {
            "order_type": order_type.unwrap_or("all"),
            "payment_method": payment_method.unwrap_or("all"),
            "expense_category": expense_category.unwrap_or("all")
        },
        "summary": {"sales":fmt2(sales),"bill_count":bill_count,"average_bill":fmt2(avg_bill),"expenses":fmt2(expenses_total),"sales_less_expenses":fmt2(sales-expenses_total),"cash_in_opening":fmt2(cash_in_opening)},
        "daily": daily, "payment_breakdown": payment_breakdown, "service_breakdown": service_breakdown,
        "expense_breakdown": expense_breakdown, "cash_sessions": cash_sessions,
        "order_payments": order_payments, "expenses_detail": expenses_detail,
        "profit_note": "Sales less recorded expenses is an operating estimate, not net profit."
    }))
}

async fn reports(State(state): State<AppState>, headers: HeaderMap, Query(range): Query<ReportRange>)
    -> Result<Json<serde_json::Value>, StatusCode> {
    let user = authenticated_user(&state, &headers).await?;
    if user.must_change_password || !matches!(user.role.as_str(), "owner"|"cashier") { return Err(StatusCode::FORBIDDEN); }
    let from = range.from.as_deref().unwrap_or("2000-01-01");
    let to = range.to.as_deref().unwrap_or("2999-12-31");
    if !valid_report_date(from) || !valid_report_date(to) || from > to { return Err(StatusCode::BAD_REQUEST); }
    let order_type = range.order_type.as_deref().map(str::trim).filter(|s| !s.is_empty() && *s != "all");
    let payment_method = range.payment_method.as_deref().map(str::trim).filter(|s| !s.is_empty() && *s != "all");
    let expense_category = range.expense_category.as_deref().map(str::trim).filter(|s| !s.is_empty() && *s != "all");
    let payload = report_payload_filtered(&state.db, from, to, order_type, payment_method, expense_category).await?;
    Ok(Json(payload))
}

// ---------------------------------------------------------------------------
// Settings, backup, diagnostics
// ---------------------------------------------------------------------------

async fn get_restaurant_settings(State(state): State<AppState>, headers: HeaderMap)
    -> Result<Json<RestaurantSettings>, StatusCode> {
    require_owner(&state, &headers).await?;
    let s = sqlx::query_as::<_, RestaurantSettings>(
        "SELECT restaurant_name,address,phone,email,receipt_footer,updated_at FROM restaurant_settings WHERE singleton_id=1",
    ).fetch_one(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(s))
}

async fn update_restaurant_settings(State(state): State<AppState>, headers: HeaderMap, Json(request): Json<UpdateRestaurantSettings>)
    -> Result<Json<RestaurantSettings>, StatusCode> {
    let owner = require_owner(&state, &headers).await?;
    let name = request.restaurant_name.trim();
    let address = request.address.trim();
    let phone = request.phone.trim();
    let email = request.email.trim().to_lowercase();
    let footer = request.receipt_footer.trim();
    if name.is_empty() || name.len()>120 || address.len()>500 || phone.len()>40 || email.len()>254 || footer.len()>300 { return Err(StatusCode::BAD_REQUEST); }
    sqlx::query("UPDATE restaurant_settings SET restaurant_name=?1,address=?2,phone=?3,email=?4,receipt_footer=?5,updated_by=?6,updated_at=datetime('now') WHERE singleton_id=1")
        .bind(name).bind(address).bind(phone).bind(&email).bind(footer).bind(&owner.id)
        .execute(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    sqlx::query("INSERT INTO audit_logs(actor_id,action,entity_type,details) VALUES(?1,'settings.restaurant.updated','settings',?2)")
        .bind(&owner.id).bind(serde_json::json!({"restaurant_name":name}).to_string()).execute(&state.db).await.ok();
    let s = sqlx::query_as::<_, RestaurantSettings>(
        "SELECT restaurant_name,address,phone,email,receipt_footer,updated_at FROM restaurant_settings WHERE singleton_id=1",
    ).fetch_one(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(s))
}

async fn get_email_delivery_settings(State(state): State<AppState>, headers: HeaderMap)
    -> Result<Json<EmailDeliverySettings>, StatusCode> {
    require_owner(&state, &headers).await?;
    let s = sqlx::query_as::<_, EmailDeliverySettings>(
        "SELECT enabled,recipient_email,send_time,timezone_name,smtp_host,smtp_port,smtp_username,sender_email,smtp_security,updated_at FROM email_delivery_settings WHERE singleton_id=1",
    ).fetch_one(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(s))
}

async fn update_email_delivery_settings(State(state): State<AppState>, headers: HeaderMap, Json(request): Json<UpdateEmailDeliverySettings>)
    -> Result<Json<EmailDeliverySettings>, StatusCode> {
    let owner = require_owner(&state, &headers).await?;
    let recipient = request.recipient_email.trim().to_lowercase();
    let time = request.send_time.trim();
    let valid_email = |e: &str| e.len() <= 254 && e.contains('@') && !e.chars().any(char::is_whitespace) && e.rsplit_once('@').map(|(l,d)| !l.is_empty() && d.contains('.') && !d.starts_with('.') && !d.ends_with('.')).unwrap_or(false);
    let valid_time = time.len() == 5 && time.as_bytes()[2] == b':' && time[..2].parse::<u8>().map(|h| h<24).unwrap_or(false) && time[3..5].parse::<u8>().map(|m| m<60).unwrap_or(false);
    if !valid_email(&recipient) || !valid_time { return Err(StatusCode::BAD_REQUEST); }
    let smtp_host = request.smtp_host.as_deref().map(|s| s.trim().to_lowercase());
    let smtp_username = request.smtp_username.as_deref().map(str::trim);
    let sender_email = request.sender_email.as_deref().map(|s| s.trim().to_lowercase());
    let smtp_security = request.smtp_security.as_deref().map(|s| s.trim().to_lowercase());
    sqlx::query("UPDATE email_delivery_settings SET enabled=?1,recipient_email=?2,send_time=?3,smtp_host=COALESCE(?4,smtp_host),smtp_port=COALESCE(?5,smtp_port),smtp_username=COALESCE(?6,smtp_username),sender_email=COALESCE(?7,sender_email),smtp_security=COALESCE(?8,smtp_security),updated_by=?9,updated_at=datetime('now') WHERE singleton_id=1")
        .bind(request.enabled).bind(&recipient).bind(time).bind(smtp_host).bind(request.smtp_port).bind(smtp_username).bind(sender_email).bind(smtp_security).bind(&owner.id)
        .execute(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let s = sqlx::query_as::<_, EmailDeliverySettings>(
        "SELECT enabled,recipient_email,send_time,timezone_name,smtp_host,smtp_port,smtp_username,sender_email,smtp_security,updated_at FROM email_delivery_settings WHERE singleton_id=1",
    ).fetch_one(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(s))
}

async fn list_email_delivery_jobs(State(state): State<AppState>, headers: HeaderMap)
    -> Result<Json<Vec<EmailDeliveryJob>>, StatusCode> {
    require_owner(&state, &headers).await?;
    let jobs = sqlx::query_as::<_, EmailDeliveryJob>(
        "SELECT id,business_date,recipient_email,status,attempt_count,next_attempt_at,sent_at,last_error,created_at FROM email_delivery_jobs ORDER BY created_at DESC LIMIT 50",
    ).fetch_all(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(jobs))
}

async fn system_diagnostics(State(state): State<AppState>, headers: HeaderMap)
    -> Result<Json<SystemDiagnostics>, StatusCode> {
    require_owner(&state, &headers).await?;
    let (sqlite_version, schema_version): (String, i64) = sqlx::query_as(
        "SELECT sqlite_version(), COALESCE((SELECT MAX(version) FROM _sqlx_migrations),0)",
    ).fetch_one(&state.db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(SystemDiagnostics {
        database_name: "fdora".to_string(),
        server_version: format!("SQLite {sqlite_version}"),
        schema_version,
        api_host: env::var("FDORA_API_HOST").unwrap_or_else(|_| "127.0.0.1".to_string()),
        backup_available: true,
    }))
}

fn prepare_backup_destination() -> Result<(std::path::PathBuf, String, u64), StatusCode> {
    let profile = env::var("USERPROFILE").or_else(|_| env::var("HOME")).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let backup_dir = std::path::PathBuf::from(profile).join("Documents").join("F DORA Backups");
    std::fs::create_dir_all(&backup_dir).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let epoch = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?.as_secs();
    let filename = format!("fdora-backup-{epoch}-{}.db", random_secret(6));
    let path = backup_dir.join(&filename);
    Ok((path, filename, epoch))
}

fn finalize_backup_checksum(path: std::path::PathBuf, filename: String, epoch: u64) -> Result<BackupCreated, StatusCode> {
    let metadata = std::fs::metadata(&path).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    if metadata.len() == 0 { let _ = std::fs::remove_file(&path); return Err(StatusCode::INTERNAL_SERVER_ERROR); }
    let mut file = std::fs::File::open(&path).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let mut hasher = Sha256::new();
    let mut buf = [0_u8; 64 * 1024];
    loop { let n = file.read(&mut buf).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?; if n == 0 { break; } hasher.update(&buf[..n]); }
    let sha256 = format!("{:x}", hasher.finalize());
    let checksum_path = path.with_file_name(format!("{filename}.sha256"));
    std::fs::write(&checksum_path, format!("{sha256}  {filename}\n")).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(BackupCreated { filename, path: path.to_string_lossy().into_owned(), size_bytes: metadata.len(), sha256, created_at_epoch: epoch })
}

#[derive(Deserialize)]
struct ResetTestDataRequest {
    password: String,
}

async fn reset_test_data(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<ResetTestDataRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let owner = require_owner(&state, &headers).await.map_err(|s| {
        (s, Json(serde_json::json!({ "message": "Owner authentication required." })))
    })?;

    if payload.password.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "message": "Enter your owner password to reset test data." })),
        ));
    }

    let password_hash: String = sqlx::query_scalar("SELECT password_hash FROM users WHERE id = ?1")
        .bind(&owner.id)
        .fetch_one(&state.db)
        .await
        .map_err(|_| {
            (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "message": "Could not verify owner account." })))
        })?;

    if !verify_password(&payload.password, &password_hash) {
        return Err((
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "message": "Incorrect owner password." })),
        ));
    }

    let mut tx = state.db.begin().await.map_err(|_| {
        (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "message": "Could not start reset transaction." })))
    })?;

    for table in [
        "kitchen_ticket_items",
        "kitchen_tickets",
        "payments",
        "bills",
        "order_items",
        "orders",
        "expenses",
        "cash_sessions",
        "email_delivery_jobs",
    ] {
        let query = format!("DELETE FROM {table}");
        sqlx::query(&query).execute(&mut *tx).await.map_err(|_| {
            (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "message": "Could not clear test data." })))
        })?;
    }

    tx.commit().await.map_err(|_| {
        (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "message": "Could not commit test data reset." })))
    })?;

    sqlx::query("INSERT INTO audit_logs(actor_id,action,entity_type,details) VALUES(?1,'test_data.reset','system',?2)")
        .bind(&owner.id)
        .bind(serde_json::json!({ "cleared": ["orders", "bills", "payments", "kitchen_tickets", "expenses", "cash_sessions", "email_delivery_jobs"] }).to_string())
        .execute(&state.db)
        .await
        .ok();

    Ok(Json(serde_json::json!({
        "ok": true,
        "message": "All test orders, bills, payments, expenses, cash sessions, and queued email jobs have been cleared."
    })))
}

async fn create_database_backup(State(state): State<AppState>, headers: HeaderMap)
    -> Result<Json<BackupCreated>, StatusCode> {
    let owner = require_owner(&state, &headers).await?;
    let (path, filename, epoch) = prepare_backup_destination()?;
    let path_str = path.to_string_lossy().into_owned();
    sqlx::query("VACUUM INTO ?1")
        .bind(&path_str)
        .execute(&state.db)
        .await
        .map_err(|e| { tracing::error!(?e, "sqlite backup vacuum failed"); StatusCode::INTERNAL_SERVER_ERROR })?;
    let backup = tokio::task::spawn_blocking(move || finalize_backup_checksum(path, filename, epoch))
        .await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)??;
    sqlx::query("INSERT INTO audit_logs(actor_id,action,entity_type,details) VALUES(?1,'database.backup.created','backup',?2)")
        .bind(&owner.id).bind(serde_json::json!({"filename":backup.filename,"size_bytes":backup.size_bytes}).to_string())
        .execute(&state.db).await.ok();
    Ok(Json(backup))
}

// ---------------------------------------------------------------------------
// main()
// ---------------------------------------------------------------------------

async fn connect_database(db_path: &str) -> anyhow::Result<SqlitePool> {
    let url = format!("sqlite:{db_path}?mode=rwc");
    let db = SqlitePoolOptions::new()
        .max_connections(1)
        .connect(&url)
        .await?;
    // Enable WAL mode for better concurrent read performance
    sqlx::query("PRAGMA journal_mode=WAL").execute(&db).await.ok();
    sqlx::query("PRAGMA foreign_keys=ON").execute(&db).await.ok();
    Ok(db)
}

fn print_json(value: &impl serde::Serialize) {
    println!("{}", serde_json::to_string(value).unwrap_or_else(|_| "{}".into()));
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();

    let db_path = env::var("FDORA_DB_PATH").unwrap_or_else(|_| {
        #[cfg(windows)]
        {
            let appdata = env::var("APPDATA").unwrap_or_else(|_| ".".to_string());
            format!("{appdata}\\F DORA\\fdora.db")
        }
        #[cfg(not(windows))]
        { "./fdora.db".to_string() }
    });

    // Ensure parent directory exists
    if let Some(parent) = std::path::Path::new(&db_path).parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let first_argument = env::args().nth(1);
    match first_argument.as_deref() {
        Some("--email-worker") => {
            let db = connect_database(&db_path).await?;
            sqlx::migrate!("./migrations_sqlite").run(&db).await?;
            match email::run_pass(&db).await {
                Ok(summary) => { print_json(&summary); return Ok(()); }
                Err(error) => { print_json(&serde_json::json!({"error":format!("{error:#}")})); return Err(error); }
            }
        }
        Some("--test-smtp") => {
            let db = connect_database(&db_path).await?;
            match email::test_smtp(&db).await {
                Ok(message) => { print_json(&serde_json::json!({"ok":true,"message":message})); return Ok(()); }
                Err(error) => { print_json(&serde_json::json!({"ok":false,"error":format!("{error:#}")})); std::process::exit(1); }
            }
        }
        _ => {}
    }

    tracing_subscriber::registry()
        .with(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "fdora_api=info,tower_http=info".into()))
        .with(tracing_subscriber::fmt::layer())
        .init();

    let db = connect_database(&db_path).await?;
    sqlx::migrate!("./migrations_sqlite").run(&db).await?;

    tokio::spawn(email::run_scheduler(db.clone()));

    let cors = CorsLayer::new()
        .allow_origin([
            "http://tauri.localhost".parse().expect("valid origin"),
            "https://tauri.localhost".parse().expect("valid origin"),
            "tauri://localhost".parse().expect("valid origin"),
            "http://localhost:1420".parse().expect("valid origin"),
            "http://127.0.0.1:1420".parse().expect("valid origin"),
        ])
        .allow_methods([Method::GET, Method::POST, Method::PATCH, Method::OPTIONS])
        .allow_headers([AUTHORIZATION, CONTENT_TYPE]);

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
        .route("/api/v1/pos/checkout", post(pos_checkout))
        .route("/api/v1/orders/:order_id/items", post(add_order_items))
        .route("/api/v1/orders/:order_id/bill", get(preview_order_bill))
        .route("/api/v1/orders/:order_id/pay", post(pay_order_cash))
        .route("/api/v1/bills", get(list_bill_history))
        .route("/api/v1/bills/:bill_id", get(get_bill_receipt))
        .route("/api/v1/expense-categories", get(list_expense_categories).post(create_expense_category))
        .route("/api/v1/expenses", get(list_expenses).post(create_expense))
        .route("/api/v1/expenses/:expense_id/cancel", post(cancel_expense))
        .route("/api/v1/cash-session", get(get_cash_session))
        .route("/api/v1/cash-sessions", get(list_cash_sessions).post(open_cash_session))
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
        .route("/api/v1/admin/reset-test-data", post(reset_test_data))
        .with_state(state)
        .layer(cors)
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
mod tests {
    use super::*;
    #[test]
    fn cash_amount_valid() {
        for v in ["0","10","10.5","10.50","9999999999.99"] { assert!(valid_cash_amount(v)); }
    }
    #[test]
    fn cash_amount_invalid() {
        for v in ["",".50","10.","10.555","abc","1.00.00"] { assert!(!valid_cash_amount(v)); }
    }
}
