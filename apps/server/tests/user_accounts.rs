//! User accounts: every session reaches exactly one account's data.
#![allow(clippy::unwrap_used, clippy::panic, reason = "test code")]
use std::net::SocketAddr;

use argon2::{Argon2, PasswordHasher};
use axum::{
    body::{to_bytes, Body},
    extract::ConnectInfo,
    http::{header, Method, Request, StatusCode},
    Router,
};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use serde_json::{json, Value};
use tower::ServiceExt;
use wealthfolio_server::{api::app_router_from_config, config::Config};

const SERVER_PASSWORD: &str = "server-password";
const SCOPE: &str = "x-wf-profile-scope";
/// Env vars are process-global.
static ENV_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

struct Reply {
    status: StatusCode,
    cookie: Option<String>,
    body: Value,
}

/// Each call uses its own peer address, so the sign-in rate limit stays out of the way.
async fn call(
    app: &Router,
    path: &str,
    cookie: &str,
    scope: Option<&str>,
    body: Option<Value>,
) -> Reply {
    static PEER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
    let peer = PEER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut request = Request::builder()
        .uri(format!("/api/v1{path}"))
        .method(if body.is_some() {
            Method::POST
        } else {
            Method::GET
        })
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::COOKIE, format!("wf_session={cookie}"));
    if let Some(scope) = scope {
        request = request.header(SCOPE, scope);
    }
    let mut request = request
        .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string())))
        .unwrap();
    request
        .extensions_mut()
        .insert(ConnectInfo(SocketAddr::from((peer.to_be_bytes(), 0))));
    let response = app.clone().oneshot(request).await.unwrap();
    let cookie = response.headers().get(header::SET_COOKIE).map(|value| {
        let value = value.to_str().unwrap();
        assert!(value.contains("HttpOnly"));
        value
            .split(';')
            .next()
            .unwrap()
            .trim_start_matches("wf_session=")
            .to_string()
    });
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    Reply {
        status,
        cookie,
        body: serde_json::from_slice(&bytes)
            .unwrap_or_else(|_| json!(String::from_utf8_lossy(&bytes))),
    }
}

async fn server(root: &std::path::Path, accounts: bool, signup: bool) -> Router {
    let _guard = ENV_LOCK.lock().await;
    std::env::set_var("WF_DATA_DIR", "");
    std::env::set_var("WF_DB_PATH", root.join("app.db"));
    std::env::set_var("WF_SECRET_FILE", root.join("secrets.json"));
    let hash = Argon2::default()
        .hash_password(SERVER_PASSWORD.as_bytes())
        .unwrap();
    std::env::set_var("WF_AUTH_PASSWORD_HASH", hash.to_string());
    std::env::set_var("WF_SECRET_KEY", BASE64.encode([7u8; 32]));
    std::env::set_var("WF_CORS_ALLOW_ORIGINS", "http://localhost:3000");
    std::env::set_var("WF_USER_ACCOUNTS", accounts.to_string());
    std::env::set_var("WF_SIGNUP_ENABLED", signup.to_string());
    app_router_from_config(&Config::from_env().unwrap())
        .await
        .unwrap()
}

fn account(username: &str, password: &str) -> Value {
    json!({"username": username, "name": username, "avatarId": "default", "password": password})
}

async fn register(app: &Router, username: &str, password: &str) -> (String, String) {
    let reply = call(
        app,
        "/auth/register",
        "",
        None,
        Some(account(username, password)),
    )
    .await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    let code = reply.body["recoveryCode"].as_str().unwrap().to_string();
    (reply.cookie.unwrap(), code)
}

async fn state(app: &Router, cookie: &str) -> Value {
    let reply = call(
        app,
        "/profiles/get_profile_state",
        cookie,
        None,
        Some(json!({})),
    )
    .await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    reply.body
}

async fn add_account(app: &Router, cookie: &str, scope: &str, name: &str) {
    let body = json!({"name": name, "accountType": "SECURITIES", "currency": "EUR",
        "isDefault": false, "isActive": true, "trackingMode": "TRANSACTIONS"});
    let reply = call(app, "/accounts", cookie, Some(scope), Some(body)).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
}

#[tokio::test(flavor = "multi_thread")]
async fn accounts_never_see_or_select_each_other() {
    let root = tempfile::tempdir().unwrap();
    let app = server(root.path(), true, true).await;
    let (ruben, _) = register(&app, "ruben", "password-one").await;
    let (alex, _) = register(&app, "alex", "password-two").await;
    let ruben_state = state(&app, &ruben).await;
    let alex_state = state(&app, &alex).await;
    let ruben_scope = ruben_state["session"]["scopeId"].as_str().unwrap();
    let alex_scope = alex_state["session"]["scopeId"].as_str().unwrap();
    let ruben_id = ruben_state["session"]["profileId"].as_str().unwrap();

    // The account list holds the signed-in account only.
    assert_eq!(alex_state["profiles"].as_array().unwrap().len(), 1);
    assert_eq!(alex_state["profiles"][0]["username"], "alex");
    assert!(!alex_state.to_string().contains("ruben"));

    add_account(&app, &ruben, ruben_scope, "Private savings").await;
    let own = call(&app, "/accounts", &ruben, Some(ruben_scope), None).await;
    assert!(own.body.to_string().contains("Private savings"));
    for scope in [Some(alex_scope), None] {
        let other = call(&app, "/accounts", &alex, scope, None).await;
        assert_eq!(other.status, 200);
        assert!(!other.body.to_string().contains("Private savings"));
    }

    // Neither another account's scope nor its profile ID gives access.
    let stolen = call(&app, "/accounts", &alex, Some(ruben_scope), None).await;
    assert_eq!(stolen.status, StatusCode::LOCKED);
    for (command, body) in [
        (
            "unlock_profile",
            json!({"profileId": ruben_id, "proof": "password-one"}),
        ),
        (
            "create_profile",
            json!({"name": "x", "avatarId": "default"}),
        ),
        (
            "recover_profile_password",
            json!({"profileId": ruben_id, "recoveryCode": "x"}),
        ),
        ("set_profile_password", json!({"password": null})),
    ] {
        let reply = call(
            &app,
            &format!("/profiles/{command}"),
            &alex,
            Some(alex_scope),
            Some(body),
        )
        .await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN, "{command}");
    }
    let delete = json!({"profileId": ruben_id, "confirmation": "ruben", "proof": "password-one"});
    let reply = call(
        &app,
        "/profiles/delete_profile",
        &alex,
        Some(alex_scope),
        Some(delete),
    )
    .await;
    assert_eq!(reply.status, StatusCode::LOCKED);
    assert_eq!(call(&app, "/accounts", "", None, None).await.status, 401);
}

#[tokio::test(flavor = "multi_thread")]
async fn sign_in_needs_the_right_account_and_password() {
    let root = tempfile::tempdir().unwrap();
    let app = server(root.path(), true, true).await;
    register(&app, "ruben", "password-one").await;
    for (username, password) in [
        ("ruben", "password-two"),
        ("nobody", "password-one"),
        ("ruben", SERVER_PASSWORD),
        ("", SERVER_PASSWORD),
    ] {
        let body = json!({"username": username, "password": password});
        let reply = call(&app, "/auth/login", "", None, Some(body)).await;
        assert_eq!(reply.status, 401, "{username}");
        assert_eq!(reply.body["code"], "INVALID_CREDENTIALS");
        assert!(reply.cookie.is_none());
    }
    let body = json!({"username": "Ruben", "password": "password-one"});
    let cookie = call(&app, "/auth/login", "", None, Some(body))
        .await
        .cookie
        .unwrap();
    assert_eq!(
        call(&app, "/auth/me", &cookie, None, None).await.status,
        200
    );

    // A copy of the cookie stops working once the person signs out.
    call(&app, "/auth/logout", &cookie, None, Some(json!({}))).await;
    assert_eq!(
        call(&app, "/auth/me", &cookie, None, None).await.status,
        401
    );
    assert_eq!(
        call(&app, "/accounts", &cookie, None, None).await.status,
        401
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn password_change_and_recovery_sign_other_devices_out() {
    let root = tempfile::tempdir().unwrap();
    let app = server(root.path(), true, true).await;
    let (phone, code) = register(&app, "ruben", "password-one").await;
    let login = json!({"username": "ruben", "password": "password-one"});
    let laptop = call(&app, "/auth/login", "", None, Some(login))
        .await
        .cookie
        .unwrap();

    let wrong = json!({"currentPassword": "nope", "password": "password-two"});
    assert_eq!(
        call(&app, "/auth/password", &laptop, None, Some(wrong))
            .await
            .status,
        401
    );
    let change = json!({"currentPassword": "password-one", "password": "password-two"});
    assert_eq!(
        call(&app, "/auth/password", "", None, Some(change.clone()))
            .await
            .status,
        401
    );
    let changed = call(&app, "/auth/password", &laptop, None, Some(change)).await;
    assert_eq!(changed.status, 200, "{}", changed.body);
    for old in [&phone, &laptop] {
        assert_eq!(call(&app, "/accounts", old, None, None).await.status, 401);
    }
    let current = changed.cookie.unwrap();
    assert_eq!(
        call(&app, "/accounts", &current, None, None).await.status,
        200
    );

    let recover = |code: &str| json!({"username": "ruben", "recoveryCode": code, "password": "password-three"});
    let stale = call(&app, "/auth/recover", "", None, Some(recover(&code))).await;
    assert_eq!(stale.status, 401, "a replaced code is refused");
    let fresh = changed.body["recoveryCode"].as_str().unwrap();
    let recovered = call(&app, "/auth/recover", "", None, Some(recover(fresh))).await;
    assert_eq!(recovered.status, 200, "{}", recovered.body);
    assert_eq!(
        call(&app, "/accounts", &current, None, None).await.status,
        401
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn upgrade_keeps_existing_data_for_the_owner_of_the_server_password() {
    let root = tempfile::tempdir().unwrap();
    let shared = {
        let app = server(root.path(), false, true).await;
        let body = json!({"password": SERVER_PASSWORD});
        let cookie = call(&app, "/auth/login", "", None, Some(body))
            .await
            .cookie
            .unwrap();
        let current = state(&app, &cookie).await;
        let scope = current["session"]["scopeId"].as_str().unwrap();
        add_account(&app, &cookie, scope, "Before accounts").await;
        cookie
    };
    // The first server's workers release the database shortly after it is dropped.
    let copy = tempfile::tempdir().unwrap();
    for name in ["app.db", "app.db-wal", "profiles.json", "secrets.json"] {
        let _ = std::fs::copy(root.path().join(name), copy.path().join(name));
    }
    let registry = std::fs::read_to_string(copy.path().join("profiles.json")).unwrap();
    let id = serde_json::from_str::<Value>(&registry).unwrap()["defaultProfileId"]
        .as_str()
        .unwrap()
        .to_string();
    let profile_directory = copy.path().join("profiles").join(&id);
    let source = root.path().join("profiles").join(&id);
    if source.exists() {
        std::fs::create_dir_all(&profile_directory).unwrap();
        for name in ["app.db", "app.db-wal"] {
            let _ = std::fs::copy(source.join(name), profile_directory.join(name));
        }
    }

    let app = server(copy.path(), true, true).await;
    assert_eq!(
        call(&app, "/auth/me", &shared, None, None).await.status,
        401,
        "old sessions end"
    );
    let status = call(&app, "/auth/status", "", None, None).await.body;
    assert_eq!(status["claimAvailable"], true);

    // Someone registering first gets an empty account, not the existing data.
    let (alex, _) = register(&app, "alex", "password-two").await;
    let accounts = call(&app, "/accounts", &alex, None, None).await;
    assert!(!accounts.body.to_string().contains("Before accounts"));

    let wrong = json!({"serverPassword": "wrong"});
    assert_eq!(
        call(&app, "/auth/claim/profiles", "", None, Some(wrong))
            .await
            .status,
        401
    );
    let proof = json!({"serverPassword": SERVER_PASSWORD});
    let list = call(&app, "/auth/claim/profiles", "", None, Some(proof))
        .await
        .body;
    assert_eq!(list.as_array().unwrap().len(), 1);
    let mut claim = account("ruben", "password-one");
    claim["profileId"] = list[0]["id"].clone();
    claim["serverPassword"] = json!("wrong");
    assert_eq!(
        call(&app, "/auth/claim", "", None, Some(claim.clone()))
            .await
            .status,
        401
    );
    claim["serverPassword"] = json!(SERVER_PASSWORD);
    let claimed = call(&app, "/auth/claim", "", None, Some(claim.clone())).await;
    assert_eq!(claimed.status, 200, "{}", claimed.body);
    let accounts = call(&app, "/accounts", &claimed.cookie.unwrap(), None, None).await;
    assert!(accounts.body.to_string().contains("Before accounts"));
    claim["username"] = json!("eve");
    assert_eq!(
        call(&app, "/auth/claim", "", None, Some(claim))
            .await
            .status,
        404
    );
    assert_eq!(
        call(&app, "/auth/status", "", None, None).await.body["claimAvailable"],
        false
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn registration_can_be_closed_and_accounts_deleted() {
    let root = tempfile::tempdir().unwrap();
    let app = server(root.path(), true, true).await;
    let (cookie, _) = register(&app, "ruben", "password-one").await;
    let current = state(&app, &cookie).await;
    let scope = current["session"]["scopeId"].as_str().unwrap();
    let photo = json!({"photo": BASE64.encode([0xff, 0xd8, 0xff, 0])});
    assert_eq!(
        call(
            &app,
            "/profiles/set_profile_photo",
            &cookie,
            Some(scope),
            Some(photo)
        )
        .await
        .status,
        200
    );
    let svg = json!({"photo": BASE64.encode("<svg/>")});
    assert_eq!(
        call(
            &app,
            "/profiles/set_profile_photo",
            &cookie,
            Some(scope),
            Some(svg)
        )
        .await
        .status,
        400
    );
    assert!(state(&app, &cookie).await["profiles"][0]["photo"].is_string());

    let delete = json!({"profileId": current["session"]["profileId"], "confirmation": "ruben", "proof": "password-one"});
    let reply = call(
        &app,
        "/profiles/delete_profile",
        &cookie,
        Some(scope),
        Some(delete),
    )
    .await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    assert_eq!(
        call(&app, "/auth/me", &cookie, None, None).await.status,
        401
    );

    let other = tempfile::tempdir().unwrap();
    let closed = server(other.path(), true, false).await;
    let reply = call(
        &closed,
        "/auth/register",
        "",
        None,
        Some(account("alex", "password-two")),
    )
    .await;
    assert_eq!(reply.status, 403);
}
