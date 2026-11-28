//! Comments on a diagram.
//!
//! A comment may carry an `anchor` — a node id or edge key such as
//! `L_A_B_0` — so feedback can point at the shape it is about. The anchor is
//! stored as opaque text rather than a foreign key, because the diagram it
//! refers to is Mermaid source: a node can be renamed or deleted out from
//! under a comment, and that must orphan the anchor, not fail a write.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::ApiError;
use crate::AppState;

#[derive(Debug, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Comment {
    pub id: String,
    pub diagram_id: String,
    /// Node id or edge key this comment points at, if any.
    pub anchor: Option<String>,
    pub author: String,
    pub body: String,
    pub resolved: bool,
    pub created_at: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewComment {
    pub anchor: Option<String>,
    pub author: String,
    pub body: String,
}

#[derive(Debug, Deserialize)]
pub struct CommentPatch {
    pub resolved: Option<bool>,
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/diagrams/{id}/comments", get(list).post(create))
        .route(
            "/comments/{id}",
            axum::routing::patch(update).delete(remove),
        )
}

async fn list(
    State(state): State<AppState>,
    Path(diagram_id): Path<String>,
) -> Result<Json<Vec<Comment>>, ApiError> {
    let rows = sqlx::query_as::<_, Comment>(
        "SELECT id, diagram_id, anchor, author, body, resolved, created_at
         FROM comments WHERE diagram_id = ? ORDER BY created_at",
    )
    .bind(&diagram_id)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(rows))
}

async fn create(
    State(state): State<AppState>,
    Path(diagram_id): Path<String>,
    Json(body): Json<NewComment>,
) -> Result<(StatusCode, Json<Comment>), ApiError> {
    if body.body.trim().is_empty() {
        return Err(ApiError::BadRequest("comment body is empty".to_owned()));
    }

    let comment = Comment {
        id: Uuid::new_v4().to_string(),
        diagram_id,
        anchor: body.anchor,
        author: body.author,
        body: body.body.trim().to_owned(),
        resolved: false,
        created_at: Utc::now().to_rfc3339(),
    };

    sqlx::query(
        "INSERT INTO comments (id, diagram_id, anchor, author, body, resolved, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&comment.id)
    .bind(&comment.diagram_id)
    .bind(&comment.anchor)
    .bind(&comment.author)
    .bind(&comment.body)
    .bind(comment.resolved)
    .bind(&comment.created_at)
    .execute(&state.db)
    .await?;

    Ok((StatusCode::CREATED, Json(comment)))
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(patch): Json<CommentPatch>,
) -> Result<StatusCode, ApiError> {
    let updated = sqlx::query("UPDATE comments SET resolved = COALESCE(?, resolved) WHERE id = ?")
        .bind(patch.resolved)
        .bind(&id)
        .execute(&state.db)
        .await?;
    if updated.rows_affected() == 0 {
        return Err(ApiError::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn remove(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let deleted = sqlx::query("DELETE FROM comments WHERE id = ?")
        .bind(&id)
        .execute(&state.db)
        .await?;
    if deleted.rows_affected() == 0 {
        return Err(ApiError::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}
