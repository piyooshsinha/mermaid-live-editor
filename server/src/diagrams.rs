//! Diagram storage API.
//!
//! This is the cloud half of the local library: the same records the browser
//! keeps in IndexedDB, but owned by the server so they follow a person between
//! machines. The shape deliberately mirrors `SavedDiagram` on the client, so
//! syncing is a field-for-field copy rather than a translation.
//!
//! Manual layout and style are not columns here. Both live inside `code` — the
//! layout as a `%%` comment, the style as Mermaid config — so the diagram text
//! stays the single source of truth and cannot drift from its own appearance.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::ApiError;
use crate::AppState;

#[derive(Debug, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Diagram {
    pub id: String,
    pub name: String,
    pub code: String,
    pub config: String,
    pub favorite: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewDiagram {
    pub name: String,
    pub code: String,
    pub config: String,
}

/// Every field optional: a rename and a content save are the same endpoint,
/// and omitting a field leaves it as it was.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagramPatch {
    pub name: Option<String>,
    pub code: Option<String>,
    pub config: Option<String>,
    pub favorite: Option<bool>,
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/diagrams", get(list).post(create))
        .route("/diagrams/{id}", get(fetch).patch(update).delete(remove))
        .route("/diagrams/{id}/duplicate", post(duplicate))
}

async fn list(State(state): State<AppState>) -> Result<Json<Vec<Diagram>>, ApiError> {
    // Favourites first, then most recently edited — the order the dashboard
    // shows, computed here so every client agrees on it.
    let rows = sqlx::query_as::<_, Diagram>(
        "SELECT id, name, code, config, favorite, created_at, updated_at
         FROM diagrams ORDER BY favorite DESC, updated_at DESC",
    )
    .fetch_all(&state.db)
    .await?;
    Ok(Json(rows))
}

async fn fetch(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Diagram>, ApiError> {
    let row = sqlx::query_as::<_, Diagram>(
        "SELECT id, name, code, config, favorite, created_at, updated_at
         FROM diagrams WHERE id = ?",
    )
    .bind(&id)
    .fetch_optional(&state.db)
    .await?
    .ok_or(ApiError::NotFound)?;
    Ok(Json(row))
}

async fn create(
    State(state): State<AppState>,
    Json(body): Json<NewDiagram>,
) -> Result<(StatusCode, Json<Diagram>), ApiError> {
    let now = Utc::now().to_rfc3339();
    let diagram = Diagram {
        id: Uuid::new_v4().to_string(),
        name: if body.name.trim().is_empty() {
            "Untitled diagram".to_owned()
        } else {
            body.name.trim().to_owned()
        },
        code: body.code,
        config: body.config,
        favorite: false,
        created_at: now.clone(),
        updated_at: now,
    };

    sqlx::query(
        "INSERT INTO diagrams (id, name, code, config, favorite, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&diagram.id)
    .bind(&diagram.name)
    .bind(&diagram.code)
    .bind(&diagram.config)
    .bind(diagram.favorite)
    .bind(&diagram.created_at)
    .bind(&diagram.updated_at)
    .execute(&state.db)
    .await?;

    Ok((StatusCode::CREATED, Json(diagram)))
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(patch): Json<DiagramPatch>,
) -> Result<Json<Diagram>, ApiError> {
    // COALESCE keeps the stored value whenever the patch omits a field, so a
    // partial update cannot blank out columns it never mentioned.
    let updated = sqlx::query(
        "UPDATE diagrams SET
            name = COALESCE(?, name),
            code = COALESCE(?, code),
            config = COALESCE(?, config),
            favorite = COALESCE(?, favorite),
            updated_at = ?
         WHERE id = ?",
    )
    .bind(patch.name)
    .bind(patch.code)
    .bind(patch.config)
    .bind(patch.favorite)
    .bind(Utc::now().to_rfc3339())
    .bind(&id)
    .execute(&state.db)
    .await?;

    if updated.rows_affected() == 0 {
        return Err(ApiError::NotFound);
    }
    fetch(State(state), Path(id)).await
}

async fn duplicate(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<(StatusCode, Json<Diagram>), ApiError> {
    let source = fetch(State(state.clone()), Path(id)).await?.0;
    create(
        State(state),
        Json(NewDiagram {
            name: format!("{} copy", source.name),
            code: source.code,
            config: source.config,
        }),
    )
    .await
}

async fn remove(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let deleted = sqlx::query("DELETE FROM diagrams WHERE id = ?")
        .bind(&id)
        .execute(&state.db)
        .await?;
    if deleted.rows_affected() == 0 {
        return Err(ApiError::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}
