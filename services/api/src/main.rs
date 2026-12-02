use axum::{extract::State, http::StatusCode, routing::get, Json, Router};
use serde::Serialize;
use sqlx::{postgres::PgPoolOptions, FromRow, PgPool};
use std::{env, net::SocketAddr, time::Duration};
use tower_http::trace::TraceLayer;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};
use uuid::Uuid;

#[derive(Clone)]
struct AppState {
    db: PgPool,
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

async fn list_categories(
    State(state): State<AppState>,
) -> Result<Json<Vec<CategoryResponse>>, StatusCode> {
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
) -> Result<Json<Vec<ProductResponse>>, StatusCode> {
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

async fn list_tables(
    State(state): State<AppState>,
) -> Result<Json<Vec<DiningTableResponse>>, StatusCode> {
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

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();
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

    let state = AppState { db };
    let app = Router::new()
        .route("/health/live", get(live))
        .route("/health/ready", get(ready))
        .route("/api/v1/categories", get(list_categories))
        .route("/api/v1/products", get(list_products))
        .route("/api/v1/tables", get(list_tables))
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
