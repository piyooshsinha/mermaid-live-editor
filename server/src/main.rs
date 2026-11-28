//! Backend for the Mermaid editor.
//!
//! One binary serves three things: the built SvelteKit app, a JSON API for
//! diagrams and comments, and a WebSocket for real-time co-editing. Keeping
//! them in one process is deliberate — this is sized for a single machine, and
//! one binary plus one SQLite file is the whole deployment.

mod collab;
mod comments;
mod db;
mod diagrams;
mod error;

use std::net::SocketAddr;
use std::sync::Arc;

use axum::http::{header, HeaderValue, Method, StatusCode};
use axum::routing::get;
use axum::{Json, Router};
use serde_json::json;
use tower_http::compression::CompressionLayer;
use tower_http::cors::CorsLayer;
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;

#[derive(Clone)]
pub struct AppState {
    pub db: db::Db,
    pub rooms: Arc<collab::Rooms>,
}

/// Reads a setting from the environment, falling back to a default.
fn env_or(key: &str, fallback: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| fallback.to_owned())
}

/// `--health` probe used by the container healthcheck.
///
/// Implemented in the binary rather than shelling out to curl, so the runtime
/// image does not need an HTTP client installed just to answer "are you up".
/// A plain TCP request also exercises the real listener rather than just
/// checking the process exists.
async fn health_probe(port: u16) -> anyhow::Result<()> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port)).await?;
    stream
        .write_all(b"GET /api/health HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .await?;
    let mut response = String::new();
    stream.read_to_string(&mut response).await?;
    if response.starts_with("HTTP/1.1 200") {
        Ok(())
    } else {
        anyhow::bail!(
            "health endpoint returned: {}",
            response.lines().next().unwrap_or("")
        )
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    if std::env::args().any(|argument| argument == "--health") {
        let port: u16 = env_or("PORT", "8080").parse()?;
        return health_probe(port).await;
    }

    tracing_subscriber::fmt()
        .with_env_filter(env_or("RUST_LOG", "info,tower_http=warn"))
        .init();

    let database_url = env_or("DATABASE_URL", "sqlite://data/mermaid.db");
    // SQLite will not create the directory for us.
    if let Some(path) = database_url.strip_prefix("sqlite://") {
        if let Some(parent) = std::path::Path::new(path).parent() {
            std::fs::create_dir_all(parent).ok();
        }
    }

    let state = AppState {
        db: db::connect(&database_url).await?,
        rooms: Arc::new(collab::Rooms::default()),
    };

    // Where the built frontend lives. In the container this is /app/web.
    let web_root = env_or("WEB_ROOT", "../docs");

    let api = Router::new()
        .route("/health", get(health))
        .merge(diagrams::routes())
        .merge(comments::routes());

    let mut app = Router::new()
        .nest("/api", api)
        .merge(collab::routes())
        .layer(CompressionLayer::new())
        .layer(TraceLayer::new_for_http());

    // CORS is only needed when the frontend is served from somewhere else,
    // which in production it is not. Opt in explicitly for split deployments
    // rather than shipping a permissive default.
    if let Ok(origin) = std::env::var("CORS_ORIGIN") {
        let origin: HeaderValue = origin.parse()?;
        app = app.layer(
            CorsLayer::new()
                .allow_origin(origin)
                .allow_methods([Method::GET, Method::POST, Method::PATCH, Method::DELETE])
                .allow_headers([header::CONTENT_TYPE]),
        );
    }

    // The frontend is a single-page app, so any unmatched path has to fall
    // back to index.html or a deep link reloads into a 404.
    let index = ServeFile::new(format!("{web_root}/index.html"));
    let app = app
        .fallback_service(ServeDir::new(&web_root).fallback(index))
        .with_state(state);

    let port: u16 = env_or("PORT", "8080").parse()?;
    let address = SocketAddr::from(([0, 0, 0, 0], port));
    let listener = tokio::net::TcpListener::bind(address).await?;
    tracing::info!(%address, web_root, "mermaid-server listening");

    axum::serve(listener, app).await?;
    Ok(())
}

async fn health() -> (StatusCode, Json<serde_json::Value>) {
    (
        StatusCode::OK,
        Json(json!({ "status": "ok", "version": env!("CARGO_PKG_VERSION") })),
    )
}
