use std::sync::Arc;

use axum::{
    extract::{DefaultBodyLimit, Path},
    routing::{get, put},
    Json, Router,
};
use serde::Deserialize;
use wealthfolio_core::documents::{
    Document, DocumentContent, DocumentInput, NewDocument, MAX_DOCUMENT_BYTES,
};

use crate::{error::ApiResult, main_lib::AppState};

/// The file travels as base64, a third larger, next to its details.
const BODY_LIMIT: usize = MAX_DOCUMENT_BYTES / 3 * 4 + 64 * 1024;

async fn list_documents(
    axum::Extension(state): axum::Extension<Arc<AppState>>,
) -> ApiResult<Json<Vec<Document>>> {
    Ok(Json(state.document_service.list()?))
}

async fn get_document_content(
    axum::Extension(state): axum::Extension<Arc<AppState>>,
    Path(id): Path<String>,
) -> ApiResult<Json<DocumentContent>> {
    Ok(Json(state.document_service.content(&id)?))
}

async fn create_document(
    axum::Extension(state): axum::Extension<Arc<AppState>>,
    Json(document): Json<NewDocument>,
) -> ApiResult<Json<Document>> {
    Ok(Json(state.document_service.create(document).await?))
}

async fn update_document(
    axum::Extension(state): axum::Extension<Arc<AppState>>,
    Path(id): Path<String>,
    Json(details): Json<DocumentInput>,
) -> ApiResult<Json<Document>> {
    Ok(Json(state.document_service.update(&id, details).await?))
}

async fn delete_document(
    axum::Extension(state): axum::Extension<Arc<AppState>>,
    Path(id): Path<String>,
) -> ApiResult<()> {
    state.document_service.delete(&id).await?;
    Ok(())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ActivityDocumentsBody {
    document_ids: Vec<String>,
}

async fn set_activity_documents(
    axum::Extension(state): axum::Extension<Arc<AppState>>,
    Path(activity_id): Path<String>,
    Json(body): Json<ActivityDocumentsBody>,
) -> ApiResult<()> {
    state
        .document_service
        .set_for_activity(&activity_id, body.document_ids)
        .await?;
    Ok(())
}

pub fn router<S: Clone + Send + Sync + 'static>() -> Router<S> {
    Router::new()
        .route(
            "/documents",
            get(list_documents)
                .post(create_document)
                .layer(DefaultBodyLimit::max(BODY_LIMIT)),
        )
        .route(
            "/documents/{id}",
            put(update_document).delete(delete_document),
        )
        .route("/documents/{id}/content", get(get_document_content))
        .route(
            "/documents/by-activity/{activity_id}",
            put(set_activity_documents),
        )
}
