//! Direct, read-only Interactive Brokers import through the Flex Web Service.

use std::sync::Arc;

use crate::{error::ApiResult, main_lib::AppState};
use axum::{
    routing::{delete, get, post, put},
    Json, Router,
};
use wealthfolio_connect::ibkr_flex::{
    IbkrFlexConfigUpdate, IbkrFlexConnectionTest, IbkrFlexStatus, IbkrFlexSyncResult,
};

async fn get_status(
    axum::Extension(state): axum::Extension<Arc<AppState>>,
) -> ApiResult<Json<IbkrFlexStatus>> {
    Ok(Json(state.ibkr_flex_service.get_status()?))
}

async fn update_config(
    axum::Extension(state): axum::Extension<Arc<AppState>>,
    Json(config): Json<IbkrFlexConfigUpdate>,
) -> ApiResult<Json<IbkrFlexStatus>> {
    Ok(Json(state.ibkr_flex_service.update_config(config).await?))
}

async fn delete_token(
    axum::Extension(state): axum::Extension<Arc<AppState>>,
) -> ApiResult<Json<()>> {
    state.ibkr_flex_service.delete_token()?;
    Ok(Json(()))
}

async fn test_connection(
    axum::Extension(state): axum::Extension<Arc<AppState>>,
) -> ApiResult<Json<IbkrFlexConnectionTest>> {
    Ok(Json(state.ibkr_flex_service.test_connection().await?))
}

async fn sync(
    axum::Extension(state): axum::Extension<Arc<AppState>>,
) -> ApiResult<Json<IbkrFlexSyncResult>> {
    Ok(Json(state.ibkr_flex_service.sync().await?))
}

pub fn router<S: Clone + Send + Sync + 'static>() -> Router<S> {
    Router::new()
        .route("/ibkr-flex/status", get(get_status))
        .route("/ibkr-flex/config", put(update_config))
        .route("/ibkr-flex/token", delete(delete_token))
        .route("/ibkr-flex/test", post(test_connection))
        .route("/ibkr-flex/sync", post(sync))
}
