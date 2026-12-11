use std::{
    path::Path as StdPath,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::Mutex;

use crate::{
    api::shared::{process_portfolio_job, PortfolioJobConfig},
    error::{ApiError, ApiResult},
    main_lib::AppState,
    updates,
};
use axum::{
    routing::{get, post},
    Json, Router,
};
use serde::Deserialize;
use wealthfolio_core::{
    quotes::MarketSyncMode,
    settings::{Settings, SettingsServiceTrait, SettingsUpdate},
};

async fn get_settings(
    axum::Extension(state): axum::Extension<Arc<AppState>>,
) -> ApiResult<Json<Settings>> {
    let s = state.settings_service.get_settings()?;
    Ok(Json(s))
}

async fn update_settings(
    axum::Extension(state): axum::Extension<Arc<AppState>>,
    Json(payload): Json<SettingsUpdate>,
) -> ApiResult<Json<Settings>> {
    let _connect = payload
        .sync_enabled
        .map(|_| crate::profiles::connect_guard(&state))
        .transpose()
        .map_err(crate::error::ApiError::Forbidden)?;
    let previous_base_currency = state
        .base_currency
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    let previous_timezone = state
        .timezone
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    state.settings_service.update_settings(&payload).await?;
    let updated_settings = state.settings_service.get_settings()?;
    *state
        .timezone
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = updated_settings.timezone.clone();
    state.health_service.clear_cache().await;

    let base_currency_changed = updated_settings.base_currency != previous_base_currency;
    let timezone_changed = updated_settings.timezone != previous_timezone;

    if base_currency_changed {
        *state
            .base_currency
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) =
            updated_settings.base_currency.clone();

        let state_for_job = state.clone();
        tokio::spawn(async move {
            // Base currency change needs BackfillHistory mode to ensure FX pairs
            // have sufficient quote coverage from earliest activity date (US-006)
            let job_config = PortfolioJobConfig {
                account_ids: None,
                market_sync_mode: MarketSyncMode::BackfillHistory {
                    asset_ids: None,
                    days: wealthfolio_core::quotes::DEFAULT_HISTORY_DAYS,
                },
                // Another job may consume the settings trigger's marker before
                // the runtime currency changes. Invalidate again when this job runs.
                force_full: true,
            };

            if let Err(err) = process_portfolio_job(state_for_job, job_config).await {
                tracing::warn!("Base currency change recalculation failed: {}", err);
            }
        });
    } else if timezone_changed {
        let state_for_job = state.clone();
        tokio::spawn(async move {
            let job_config = PortfolioJobConfig {
                account_ids: None,
                market_sync_mode: MarketSyncMode::None,
                force_full: false,
            };

            if let Err(err) = process_portfolio_job(state_for_job, job_config).await {
                tracing::warn!("Timezone change recalculation failed: {}", err);
            }
        });
    }

    Ok(Json(updated_settings))
}

async fn is_auto_update_check_enabled(
    axum::Extension(state): axum::Extension<Arc<AppState>>,
) -> ApiResult<Json<bool>> {
    let enabled = state.settings_service.is_auto_update_check_enabled()?;
    Ok(Json(enabled))
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct AppInfoResponse {
    version: String,
    /// Commit of a CI-built image; absent in local builds.
    build_sha: Option<&'static str>,
    db_path: String,
    logs_dir: String,
}

async fn get_app_info(
    axum::Extension(state): axum::Extension<Arc<AppState>>,
) -> ApiResult<Json<AppInfoResponse>> {
    let version = updates::app_version().to_string();

    let db_path = state.db_path.clone();

    // For web mode, logs typically go to the same directory or a subdirectory
    // In production, this would typically be configured via environment variables
    let logs_dir = std::env::var("WF_LOGS_DIR").unwrap_or_else(|_| {
        StdPath::new(&state.data_root)
            .join("logs")
            .to_str()
            .unwrap_or("")
            .to_string()
    });

    Ok(Json(AppInfoResponse {
        version,
        build_sha: updates::build_sha(),
        db_path,
        logs_dir,
    }))
}

#[derive(serde::Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct UpdateCheckResponse {
    update_available: bool,
    latest_version: String,
    notes: Option<String>,
    pub_date: Option<String>,
    download_url: Option<String>,
    changelog_url: Option<String>,
    screenshots: Option<Vec<String>>,
    /// Whether `POST /app/install-update` can install it (an updater is configured).
    can_install: bool,
}

static UPDATE_CACHE: std::sync::LazyLock<Mutex<Option<(Instant, UpdateCheckResponse)>>> =
    std::sync::LazyLock::new(|| Mutex::new(None));
// Also keeps the server under GitHub's anonymous rate limit (60 requests/hour).
const UPDATE_CACHE_TTL: Duration = Duration::from_secs(60 * 60); // 1 hour

#[derive(Deserialize)]
struct CheckUpdateQuery {
    #[serde(default)]
    force: bool,
}

/// Compare this build with the newest image CI published on the configured
/// channel: the newest release in production, the newest green pull request
/// on staging (see `crate::updates`).
async fn check_update(
    axum::extract::Query(query): axum::extract::Query<CheckUpdateQuery>,
) -> ApiResult<Json<UpdateCheckResponse>> {
    // Return cached response if still fresh (unless force refresh requested)
    if !query.force {
        let cache = UPDATE_CACHE.lock().await;
        if let Some((cached_at, ref response)) = *cache {
            if cached_at.elapsed() < UPDATE_CACHE_TTL {
                return Ok(Json(response.clone()));
            }
        }
    }

    let config = updates::config();
    let result = match config.channel {
        updates::UpdateChannel::Latest => check_release(config).await?,
        updates::UpdateChannel::Staging => check_staging_build(config).await?,
    };

    // Cache the response
    {
        let mut cache = UPDATE_CACHE.lock().await;
        *cache = Some((Instant::now(), result.clone()));
    }

    Ok(Json(result))
}

fn up_to_date(latest_version: String) -> UpdateCheckResponse {
    UpdateCheckResponse {
        update_available: false,
        latest_version,
        notes: None,
        pub_date: None,
        download_url: None,
        changelog_url: None,
        screenshots: None,
        can_install: false,
    }
}

async fn check_release(config: &updates::UpdateConfig) -> ApiResult<UpdateCheckResponse> {
    let current = updates::release_version();
    let published = updates::fetch_latest_release(&wealthfolio_http::client()).await?;
    Ok(match published {
        Some(release) if updates::is_newer_release(current, &release.version) => {
            UpdateCheckResponse {
                update_available: true,
                latest_version: format!("v{}", release.version),
                notes: release.notes,
                pub_date: release.date,
                download_url: None,
                changelog_url: Some(release.url),
                screenshots: None,
                can_install: config.updater.is_some(),
            }
        }
        _ => up_to_date(updates::app_version().to_string()),
    })
}

async fn check_staging_build(config: &updates::UpdateConfig) -> ApiResult<UpdateCheckResponse> {
    let current = updates::build_sha();
    let published =
        updates::fetch_published_build(&wealthfolio_http::client(), config.channel).await?;

    Ok(match published {
        Some(build) if updates::is_newer(current, &build.sha) => UpdateCheckResponse {
            update_available: true,
            latest_version: build.short_sha().to_string(),
            notes: Some(build.summary.clone()).filter(|summary| !summary.is_empty()),
            pub_date: build.date.clone(),
            download_url: None,
            changelog_url: current.map(|current| updates::compare_url(current, &build.sha)),
            screenshots: None,
            can_install: config.updater.is_some(),
        },
        _ => up_to_date(
            current
                .map(|sha| updates::short_sha(sha).to_string())
                .unwrap_or_else(|| updates::app_version().to_string()),
        ),
    })
}

/// Ask the configured updater (Watchtower) to pull the newest image and
/// recreate this container. The data volume is kept, and the server backs the
/// database up before running any migration of the new version.
async fn install_update() -> ApiResult<axum::http::StatusCode> {
    let Some(updater) = updates::config().updater.as_ref() else {
        return Err(ApiError::NotImplemented(
            "In-app updates are not configured on this server (WF_UPDATER_URL)".into(),
        ));
    };
    updates::trigger_update(&wealthfolio_http::client(), updater)
        .await
        .map_err(|error| ApiError::Internal(error.to_string()))?;
    Ok(axum::http::StatusCode::ACCEPTED)
}

pub fn router<S: Clone + Send + Sync + 'static>() -> Router<S> {
    Router::new()
        .route("/settings", get(get_settings).put(update_settings))
        .route(
            "/settings/auto-update-enabled",
            get(is_auto_update_check_enabled),
        )
        .route("/app/info", get(get_app_info))
        .route("/app/check-update", get(check_update))
        .route("/app/install-update", post(install_update))
}

#[cfg(test)]
mod tests;
