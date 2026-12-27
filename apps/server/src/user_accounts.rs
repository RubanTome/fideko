//! Public sign-in endpoints of user accounts: register, claim existing data,
//! recover and change a password. Each success starts a session bound to one
//! account; [`crate::auth::AuthManager::validate_token`] enforces that binding.
use std::sync::Arc;

use axum::{
    extract::{FromRequest, State},
    http::{header::SET_COOKIE, HeaderMap, HeaderValue, Request, StatusCode},
    response::{IntoResponse, Response},
    routing::post,
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;
use wealthfolio_core::profiles::{ProfileError, ProfileRegistry};

use crate::auth::{extract_token, AuthError, AuthManager, AuthState, LoginRequest};

struct AccountError(StatusCode, &'static str, Option<u64>);

impl IntoResponse for AccountError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({"code": self.1, "retryAfter": self.2}))).into_response()
    }
}

impl From<ProfileError> for AccountError {
    fn from(error: ProfileError) -> Self {
        match error {
            ProfileError::IncorrectPassword | ProfileError::Locked => {
                Self(StatusCode::UNAUTHORIZED, "INVALID_CREDENTIALS", None)
            }
            ProfileError::Cooldown(seconds) => Self(
                StatusCode::TOO_MANY_REQUESTS,
                "TOO_MANY_ATTEMPTS",
                Some(seconds),
            ),
            ProfileError::UsernameTaken => Self(StatusCode::CONFLICT, "USERNAME_TAKEN", None),
            ProfileError::InvalidUsername => {
                Self(StatusCode::BAD_REQUEST, "INVALID_USERNAME", None)
            }
            ProfileError::Invalid(_) => Self(StatusCode::BAD_REQUEST, "INVALID_DETAILS", None),
            ProfileError::NotFound => Self(StatusCode::NOT_FOUND, "NOT_FOUND", None),
            error => {
                tracing::error!(%error, "User account operation failed");
                Self(StatusCode::INTERNAL_SERVER_ERROR, "UNAVAILABLE", None)
            }
        }
    }
}

impl From<AuthError> for AccountError {
    fn from(error: AuthError) -> Self {
        match error {
            AuthError::InvalidCredentials | AuthError::Unauthorized => {
                Self(StatusCode::UNAUTHORIZED, "INVALID_CREDENTIALS", None)
            }
            AuthError::NotConfigured => Self(StatusCode::NOT_FOUND, "NOT_CONFIGURED", None),
            AuthError::Internal(error) => {
                tracing::error!(%error, "User account operation failed");
                Self(StatusCode::INTERNAL_SERVER_ERROR, "UNAVAILABLE", None)
            }
        }
    }
}

type Result<T> = std::result::Result<T, AccountError>;

pub(crate) fn router() -> Router<AuthState> {
    use tower_governor::{governor::GovernorConfigBuilder, GovernorLayer};
    // Same budget as signing in: 5 requests per 60 seconds per peer IP.
    let governor = GovernorConfigBuilder::default()
        .per_second(12)
        .burst_size(5)
        .finish()
        .expect("valid governor config");
    Router::new()
        .route("/auth/register", post(register))
        .route("/auth/claim/profiles", post(claimable_profiles))
        .route("/auth/claim", post(claim))
        .route("/auth/recover", post(recover))
        .route("/auth/password", post(change_password))
        .layer(GovernorLayer::new(governor))
}

fn manager(state: &AuthState) -> Result<(Arc<AuthManager>, Arc<ProfileRegistry>)> {
    let auth = state.auth.clone().ok_or(AuthError::NotConfigured)?;
    let registry = auth.accounts().cloned().ok_or(AuthError::NotConfigured)?;
    Ok((auth, registry))
}

/// Password hashing is deliberately slow: keep it off the async workers.
async fn blocking<T: Send + 'static>(
    task: impl FnOnce() -> std::result::Result<T, AccountError> + Send + 'static,
) -> Result<T> {
    tokio::task::spawn_blocking(task).await.map_err(|error| {
        tracing::error!(%error, "User account task failed");
        AccountError(StatusCode::INTERNAL_SERVER_ERROR, "UNAVAILABLE", None)
    })?
}

fn signed_in(auth: &AuthManager, headers: &HeaderMap, id: Uuid, body: Value) -> Result<Response> {
    let cookie = auth.issue_account_cookie(headers, id)?;
    let mut response = Json(body).into_response();
    response.headers_mut().insert(
        SET_COOKIE,
        HeaderValue::from_str(&cookie)
            .map_err(|_| AuthError::Internal("Failed to set cookie".into()))?,
    );
    Ok(response)
}

pub(crate) async fn login(
    auth: Arc<AuthManager>,
    headers: HeaderMap,
    request: LoginRequest,
) -> Response {
    let attempt = async {
        let registry = auth.accounts().cloned().ok_or(AuthError::NotConfigured)?;
        let id = blocking(move || {
            let username = request.username.as_deref().unwrap_or_default();
            match registry.account_id(username)? {
                Some(id) => {
                    registry.verify(id, Some(&request.password))?;
                    Ok(id)
                }
                None => Err(registry.reject_unknown_account(&request.password).into()),
            }
        })
        .await?;
        let expires_in = auth.expires_in().as_secs();
        signed_in(
            &auth,
            &headers,
            id,
            json!({"authenticated": true, "expiresIn": expires_in}),
        )
    };
    attempt.await.unwrap_or_else(IntoResponse::into_response)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NewAccount {
    username: String,
    name: String,
    avatar_id: String,
    password: String,
}

async fn register(
    State(state): State<AuthState>,
    headers: HeaderMap,
    Json(account): Json<NewAccount>,
) -> Result<Response> {
    let (auth, registry) = manager(&state)?;
    if !auth.signup_enabled() {
        return Err(AccountError(StatusCode::FORBIDDEN, "SIGNUP_CLOSED", None));
    }
    let (id, code) = blocking(move || {
        Ok(registry.register_account(
            &account.username,
            &account.name,
            &account.avatar_id,
            &account.password,
        )?)
    })
    .await?;
    signed_in(&auth, &headers, id, json!({"recoveryCode": code}))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ServerPassword {
    server_password: String,
}

/// Lists data that predates accounts, only for someone who could already open it.
async fn claimable_profiles(
    State(state): State<AuthState>,
    Json(proof): Json<ServerPassword>,
) -> Result<Json<Value>> {
    let (auth, registry) = manager(&state)?;
    blocking(move || {
        auth.verify_password(&proof.server_password)?;
        Ok(Json(json!(registry.unclaimed_profiles()?)))
    })
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClaimRequest {
    server_password: String,
    profile_id: Uuid,
    profile_password: Option<String>,
    #[serde(flatten)]
    account: NewAccount,
}

async fn claim(
    State(state): State<AuthState>,
    headers: HeaderMap,
    Json(request): Json<ClaimRequest>,
) -> Result<Response> {
    let (auth, registry) = manager(&state)?;
    let id = request.profile_id;
    let verifier = auth.clone();
    let code = blocking(move || {
        verifier.verify_password(&request.server_password)?;
        Ok(registry.claim_account(
            id,
            request.profile_password.as_deref(),
            &request.account.username,
            &request.account.name,
            &request.account.avatar_id,
            &request.account.password,
        )?)
    })
    .await?;
    signed_in(&auth, &headers, id, json!({"recoveryCode": code}))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RecoverRequest {
    username: String,
    recovery_code: String,
    password: String,
}

async fn recover(
    State(state): State<AuthState>,
    headers: HeaderMap,
    Json(request): Json<RecoverRequest>,
) -> Result<Response> {
    let (auth, registry) = manager(&state)?;
    let (id, code) = blocking(move || {
        let Some(id) = registry.account_id(&request.username)? else {
            return Err(registry
                .reject_unknown_account(&request.recovery_code)
                .into());
        };
        let code =
            registry.change_account_password(id, &request.recovery_code, &request.password)?;
        Ok((id, code))
    })
    .await?;
    signed_in(&auth, &headers, id, json!({"recoveryCode": code}))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PasswordRequest {
    current_password: String,
    password: String,
}

/// Signs every other device out and gives this browser a new session.
async fn change_password(
    State(state): State<AuthState>,
    request: Request<axum::body::Body>,
) -> Result<Response> {
    let (auth, registry) = manager(&state)?;
    let session = extract_token(&request).and_then(|token| auth.validate_token(&token))?;
    let id = session.account.ok_or(AuthError::Unauthorized)?.id;
    let headers = request.headers().clone();
    let Json(passwords) = Json::<PasswordRequest>::from_request(request, &())
        .await
        .map_err(|_| AccountError(StatusCode::BAD_REQUEST, "INVALID_DETAILS", None))?;
    let code = blocking(move || {
        Ok(registry.change_account_password(
            id,
            &passwords.current_password,
            &passwords.password,
        )?)
    })
    .await?;
    signed_in(&auth, &headers, id, json!({"recoveryCode": code}))
}
