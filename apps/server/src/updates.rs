//! Self-hosted Fideko updates.
//!
//! CI publishes each tested image to GHCR. Every image built from `main` is a
//! release: CI tags it `vX.Y.Z` and publishes a GitHub release, and the
//! production server compares that version with its own (`FIDEKO_VERSION`, a
//! Docker build argument). Pull request images are not releases: CI moves the
//! git tag `image-staging` to the commit it built, and a staging server
//! compares that commit with its own (`FIDEKO_BUILD_SHA`). CI also keeps moving
//! `image-latest` for servers built before releases existed. Installing is
//! delegated to a Watchtower sidecar through its
//! HTTP API: it pulls the image and recreates this container, keeping the data
//! volume.

use std::{sync::OnceLock, time::Duration};

use serde::Deserialize;

static CONFIG: OnceLock<UpdateConfig> = OnceLock::new();

/// Read the update settings once at startup so a bad value stops the server
/// instead of surfacing later from the update dialog.
pub fn init_from_env() -> anyhow::Result<()> {
    let config = UpdateConfig::from_env()?;
    if let Some(updater) = &config.updater {
        tracing::info!("In-app updates enabled through {}", updater.url);
    }
    // A second call keeps the first value; the environment does not change.
    let _ = CONFIG.set(config);
    Ok(())
}

/// Settings read at startup; defaults (latest channel, no updater) otherwise.
pub fn config() -> &'static UpdateConfig {
    CONFIG.get_or_init(|| UpdateConfig {
        channel: UpdateChannel::Latest,
        updater: None,
    })
}

/// Repository whose CI publishes the images and moves the release tags.
pub const UPDATE_REPOSITORY: &str = "RubanTome/fideko";
const GITHUB_API_BASE: &str = "https://api.github.com";
/// Commit the running binary was built from; absent in local builds.
pub fn build_sha() -> Option<&'static str> {
    option_env!("FIDEKO_BUILD_SHA")
        .map(str::trim)
        .filter(|sha| !sha.is_empty())
}

/// Version shown in the app: the release (e.g. `1.2.0`) or pull request label
/// (e.g. `1.2.0+pr.7`) of a CI-built image, the crate version otherwise.
pub fn app_version() -> &'static str {
    option_env!("FIDEKO_VERSION")
        .map(str::trim)
        .filter(|version| !version.is_empty())
        .unwrap_or(env!("CARGO_PKG_VERSION"))
}

/// Release version of a CI-built `main` image; absent in local and pull
/// request builds, which never offer releases.
pub fn release_version() -> Option<&'static str> {
    option_env!("FIDEKO_VERSION")
        .map(str::trim)
        .filter(|version| parse_version(version).is_some())
}

const SHORT_SHA_LEN: usize = 7;
const GITHUB_TIMEOUT: Duration = Duration::from_secs(15);
/// Watchtower answers 202 at once in async mode; versions without it answer
/// only after recreating the container, by which time this process has been
/// stopped. A request still open after this delay is treated as an update in
/// progress and left to finish on its own.
const UPDATER_RESPONSE_WAIT: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateChannel {
    /// Images built from `main` (the production container).
    Latest,
    /// Images built from the most recent green pull request.
    Staging,
}

impl UpdateChannel {
    /// `WF_UPDATE_CHANNEL`: `latest` (default) or `staging`.
    pub fn parse(value: Option<&str>) -> anyhow::Result<Self> {
        match value.map(str::trim).filter(|value| !value.is_empty()) {
            None => Ok(Self::Latest),
            Some(value) => match value.to_ascii_lowercase().as_str() {
                "latest" | "main" | "prod" | "production" => Ok(Self::Latest),
                "staging" => Ok(Self::Staging),
                other => anyhow::bail!(
                    "Invalid WF_UPDATE_CHANNEL value: \"{other}\". Expected latest or staging"
                ),
            },
        }
    }

    /// Git tag CI moves to the commit of the newest image on this channel.
    pub fn release_ref(self) -> &'static str {
        match self {
            Self::Latest => "image-latest",
            Self::Staging => "image-staging",
        }
    }
}

/// Watchtower HTTP API endpoint and token.
#[derive(Clone)]
pub struct Updater {
    pub url: String,
    pub token: String,
}

impl std::fmt::Debug for Updater {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Updater")
            .field("url", &self.url)
            .field("token", &"<redacted>")
            .finish()
    }
}

#[derive(Debug, Clone)]
pub struct UpdateConfig {
    pub channel: UpdateChannel,
    pub updater: Option<Updater>,
}

impl UpdateConfig {
    pub fn from_env() -> anyhow::Result<Self> {
        Self::from_values(
            std::env::var("WF_UPDATE_CHANNEL").ok().as_deref(),
            std::env::var("WF_UPDATER_URL").ok().as_deref(),
            std::env::var("WF_UPDATER_TOKEN").ok().as_deref(),
        )
    }

    fn from_values(
        channel: Option<&str>,
        url: Option<&str>,
        token: Option<&str>,
    ) -> anyhow::Result<Self> {
        let channel = UpdateChannel::parse(channel)?;
        let url = url.map(str::trim).filter(|value| !value.is_empty());
        let token = token.map(str::trim).filter(|value| !value.is_empty());
        let updater = match (url, token) {
            (None, None) => None,
            (Some(url), Some(token)) => {
                let url = url.trim_end_matches('/');
                if !(url.starts_with("http://") || url.starts_with("https://")) {
                    anyhow::bail!("WF_UPDATER_URL must start with http:// or https://");
                }
                Some(Updater {
                    url: url.to_string(),
                    token: token.to_string(),
                })
            }
            _ => anyhow::bail!("WF_UPDATER_URL and WF_UPDATER_TOKEN must be set together"),
        };
        Ok(Self { channel, updater })
    }
}

/// Newest published image on a channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishedBuild {
    pub sha: String,
    pub summary: String,
    pub date: Option<String>,
}

impl PublishedBuild {
    pub fn short_sha(&self) -> &str {
        short_sha(&self.sha)
    }
}

pub fn short_sha(sha: &str) -> &str {
    sha.get(..SHORT_SHA_LEN).unwrap_or(sha)
}

/// Whether `published` is a different build from the running one. Local
/// builds carry no commit and never report updates.
pub fn is_newer(current: Option<&str>, published: &str) -> bool {
    match current.map(str::trim).filter(|sha| !sha.is_empty()) {
        Some(current) => !current.eq_ignore_ascii_case(published.trim()),
        None => false,
    }
}

/// `X.Y.Z` or `vX.Y.Z` as numbers; anything else (labels such as
/// `1.2.0+pr.7`, partial versions) is not a release version.
pub fn parse_version(version: &str) -> Option<(u64, u64, u64)> {
    let version = version.trim();
    let version = version.strip_prefix('v').unwrap_or(version);
    let mut parts = version.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    parts.next().is_none().then_some((major, minor, patch))
}

/// Whether the published release is newer than the running one. Builds
/// without a release version (local, pull request) never report updates.
pub fn is_newer_release(current: Option<&str>, published: &str) -> bool {
    match (current.and_then(parse_version), parse_version(published)) {
        (Some(current), Some(published)) => published > current,
        _ => false,
    }
}

/// One line describing a commit: the pull request title for a merge commit,
/// otherwise the commit subject.
pub fn summarize_commit(message: &str) -> String {
    let mut lines = message.lines().map(str::trim);
    let subject = lines.next().unwrap_or_default();
    if subject.starts_with("Merge pull request") {
        if let Some(title) = lines.find(|line| !line.is_empty()) {
            return title.to_string();
        }
    }
    subject.to_string()
}

/// Link to the commits between the running build and the published one.
pub fn compare_url(current: &str, published: &str) -> String {
    format!(
        "https://github.com/{UPDATE_REPOSITORY}/compare/{}...{}",
        short_sha(current),
        short_sha(published)
    )
}

#[derive(Deserialize)]
struct CommitResponse {
    sha: String,
    commit: CommitDetails,
}

#[derive(Deserialize)]
struct CommitDetails {
    message: String,
    committer: Option<CommitSignature>,
}

#[derive(Deserialize)]
struct CommitSignature {
    date: Option<String>,
}

/// Read the commit the channel's release tag points to. `Ok(None)` when no
/// image has been published on this channel yet.
pub async fn fetch_published_build(
    client: &reqwest::Client,
    channel: UpdateChannel,
) -> anyhow::Result<Option<PublishedBuild>> {
    fetch_published_build_from(client, GITHUB_API_BASE, channel).await
}

async fn fetch_published_build_from(
    client: &reqwest::Client,
    api_base: &str,
    channel: UpdateChannel,
) -> anyhow::Result<Option<PublishedBuild>> {
    let url = format!(
        "{api_base}/repos/{UPDATE_REPOSITORY}/commits/{}",
        channel.release_ref()
    );
    let response = client
        .get(&url)
        .timeout(GITHUB_TIMEOUT)
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .header(reqwest::header::USER_AGENT, "Fideko-server")
        .send()
        .await
        .map_err(|error| anyhow::anyhow!("Failed to query the update channel: {error}"))?;
    // GitHub answers 404 or 422 for a ref that does not exist yet.
    if matches!(
        response.status(),
        reqwest::StatusCode::NOT_FOUND | reqwest::StatusCode::UNPROCESSABLE_ENTITY
    ) {
        return Ok(None);
    }
    if !response.status().is_success() {
        anyhow::bail!(
            "Update channel query failed with status {}",
            response.status()
        );
    }
    let payload: CommitResponse = response
        .json()
        .await
        .map_err(|error| anyhow::anyhow!("Failed to parse the update channel response: {error}"))?;
    Ok(Some(PublishedBuild {
        sha: payload.sha,
        summary: summarize_commit(&payload.commit.message),
        date: payload
            .commit
            .committer
            .and_then(|signature| signature.date),
    }))
}

/// Newest GitHub release, published by CI for each `main` image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishedRelease {
    /// Without the `v` prefix, e.g. `1.2.0`.
    pub version: String,
    pub notes: Option<String>,
    pub date: Option<String>,
    pub url: String,
}

#[derive(Deserialize)]
struct ReleaseResponse {
    tag_name: String,
    body: Option<String>,
    published_at: Option<String>,
    html_url: String,
}

/// Read the newest release. `Ok(None)` when none has been published yet.
pub async fn fetch_latest_release(
    client: &reqwest::Client,
) -> anyhow::Result<Option<PublishedRelease>> {
    fetch_latest_release_from(client, GITHUB_API_BASE).await
}

async fn fetch_latest_release_from(
    client: &reqwest::Client,
    api_base: &str,
) -> anyhow::Result<Option<PublishedRelease>> {
    let url = format!("{api_base}/repos/{UPDATE_REPOSITORY}/releases/latest");
    let response = client
        .get(&url)
        .timeout(GITHUB_TIMEOUT)
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .header(reqwest::header::USER_AGENT, "Fideko-server")
        .send()
        .await
        .map_err(|error| anyhow::anyhow!("Failed to query the latest release: {error}"))?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !response.status().is_success() {
        anyhow::bail!(
            "Latest release query failed with status {}",
            response.status()
        );
    }
    let payload: ReleaseResponse = response
        .json()
        .await
        .map_err(|error| anyhow::anyhow!("Failed to parse the latest release: {error}"))?;
    let version = payload.tag_name.trim();
    Ok(Some(PublishedRelease {
        version: version.strip_prefix('v').unwrap_or(version).to_string(),
        notes: payload
            .body
            .map(|body| body.trim().to_string())
            .filter(|body| !body.is_empty()),
        date: payload.published_at,
        url: payload.html_url,
    }))
}

#[derive(Debug, PartialEq, Eq)]
pub enum TriggerOutcome {
    /// Watchtower finished (or is still working) and will restart this server.
    Started,
}

/// Ask Watchtower to pull the newest image and recreate this container.
pub async fn trigger_update(
    client: &reqwest::Client,
    updater: &Updater,
) -> anyhow::Result<TriggerOutcome> {
    trigger_update_with_wait(client, updater, UPDATER_RESPONSE_WAIT).await
}

async fn trigger_update_with_wait(
    client: &reqwest::Client,
    updater: &Updater,
    wait: Duration,
) -> anyhow::Result<TriggerOutcome> {
    // Spawned so the request stays open after this handler answers: dropping
    // it would close the connection while Watchtower is still working.
    let mut request = tokio::spawn(
        client
            // async: Watchtower answers 202 at once and updates in the background.
            .post(format!("{}/v1/update?async=true", updater.url))
            .bearer_auth(&updater.token)
            .send(),
    );
    match tokio::time::timeout(wait, &mut request).await {
        // Still pulling or recreating: the restart will end this process.
        Err(_elapsed) => Ok(TriggerOutcome::Started),
        Ok(Err(join_error)) => anyhow::bail!("The update request failed: {join_error}"),
        Ok(Ok(Ok(response))) if response.status().is_success() => Ok(TriggerOutcome::Started),
        Ok(Ok(Ok(response)))
            if matches!(
                response.status(),
                reqwest::StatusCode::UNAUTHORIZED | reqwest::StatusCode::FORBIDDEN
            ) =>
        {
            anyhow::bail!("The updater rejected the token (WF_UPDATER_TOKEN)")
        }
        Ok(Ok(Ok(response))) => {
            anyhow::bail!("The updater answered with status {}", response.status())
        }
        Ok(Ok(Err(error))) => anyhow::bail!("The updater is unreachable: {error}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{http::HeaderMap, routing::post, Json, Router};

    #[test]
    fn channel_defaults_to_latest_and_rejects_unknown_values() {
        assert_eq!(UpdateChannel::parse(None).unwrap(), UpdateChannel::Latest);
        assert_eq!(
            UpdateChannel::parse(Some(" ")).unwrap(),
            UpdateChannel::Latest
        );
        assert_eq!(
            UpdateChannel::parse(Some("Staging")).unwrap(),
            UpdateChannel::Staging
        );
        assert!(UpdateChannel::parse(Some("nightly")).is_err());
        assert_eq!(UpdateChannel::Latest.release_ref(), "image-latest");
        assert_eq!(UpdateChannel::Staging.release_ref(), "image-staging");
    }

    #[test]
    fn updater_needs_both_url_and_token() {
        let none = UpdateConfig::from_values(None, None, None).unwrap();
        assert!(none.updater.is_none());
        assert!(UpdateConfig::from_values(None, Some("http://watchtower:8080"), None).is_err());
        assert!(UpdateConfig::from_values(None, None, Some("secret")).is_err());
        assert!(UpdateConfig::from_values(None, Some("watchtower:8080"), Some("secret")).is_err());
        let config =
            UpdateConfig::from_values(Some("staging"), Some("http://watchtower:8080/"), Some("s"))
                .unwrap();
        assert_eq!(config.channel, UpdateChannel::Staging);
        assert_eq!(config.updater.unwrap().url, "http://watchtower:8080");
    }

    #[test]
    fn updater_debug_output_hides_the_token() {
        let updater = Updater {
            url: "http://watchtower:8080".into(),
            token: "do-not-print".into(),
        };
        assert!(!format!("{updater:?}").contains("do-not-print"));
    }

    #[test]
    fn local_builds_never_report_updates() {
        assert!(!is_newer(None, "abc"));
        assert!(!is_newer(Some(""), "abc"));
        assert!(!is_newer(Some("ABC"), "abc"));
        assert!(is_newer(Some("abc"), "def"));
    }

    #[test]
    fn only_newer_release_versions_are_updates() {
        assert_eq!(parse_version("v1.2.3"), Some((1, 2, 3)));
        assert_eq!(parse_version("1.10.0"), Some((1, 10, 0)));
        assert_eq!(parse_version("1.2.0+pr.7"), None);
        assert_eq!(parse_version("1.2"), None);
        assert_eq!(parse_version("1.2.3.4"), None);
        assert!(is_newer_release(Some("1.9.0"), "1.10.0"));
        assert!(is_newer_release(Some("1.2.3"), "v2.0.0"));
        assert!(!is_newer_release(Some("1.2.3"), "1.2.3"));
        // A rolled-back server is not pushed forward by an older release.
        assert!(!is_newer_release(Some("1.3.0"), "1.2.9"));
        // Local and pull request builds have no release version.
        assert!(!is_newer_release(None, "9.9.9"));
        assert!(!is_newer_release(Some("1.2.0+pr.7"), "1.3.0"));
    }

    #[test]
    fn merge_commits_are_summarized_by_their_pull_request_title() {
        assert_eq!(
            summarize_commit("Merge pull request #4 from RubanTome/ci-cd\n\nfeat(ci): ship images"),
            "feat(ci): ship images"
        );
        assert_eq!(summarize_commit("fix(ui): align\n\nbody"), "fix(ui): align");
        assert_eq!(summarize_commit(""), "");
    }

    #[test]
    fn compare_url_uses_short_shas() {
        assert_eq!(
            compare_url("0123456789abcdef", "fedcba9876543210"),
            "https://github.com/RubanTome/fideko/compare/0123456...fedcba9"
        );
    }

    async fn serve(router: Router) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        format!("http://{address}")
    }

    #[tokio::test]
    async fn reads_the_commit_behind_the_channel_tag() {
        let base = serve(Router::new().route(
            "/repos/RubanTome/fideko/commits/image-latest",
            axum::routing::get(|| async {
                Json(serde_json::json!({
                    "sha": "fedcba9876543210",
                    "commit": {
                        "message": "Merge pull request #5 from RubanTome/x\n\nfeat: x",
                        "committer": { "date": "2026-12-11T10:00:00Z" }
                    }
                }))
            }),
        ))
        .await;
        let client = reqwest::Client::new();
        let build = fetch_published_build_from(&client, &base, UpdateChannel::Latest)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(build.short_sha(), "fedcba9");
        assert_eq!(build.summary, "feat: x");
        assert_eq!(build.date.as_deref(), Some("2026-12-11T10:00:00Z"));

        // No staging image published yet.
        assert_eq!(
            fetch_published_build_from(&client, &base, UpdateChannel::Staging)
                .await
                .unwrap(),
            None
        );
    }

    #[tokio::test]
    async fn reads_the_newest_release() {
        let base = serve(Router::new().route(
            "/repos/RubanTome/fideko/releases/latest",
            axum::routing::get(|| async {
                Json(serde_json::json!({
                    "tag_name": "v1.3.0",
                    "body": "- feat(chart): new chart (#7)\n",
                    "published_at": "2026-12-11T10:00:00Z",
                    "html_url": "https://github.com/RubanTome/fideko/releases/tag/v1.3.0"
                }))
            }),
        ))
        .await;
        let release = fetch_latest_release_from(&reqwest::Client::new(), &base)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(release.version, "1.3.0");
        assert_eq!(
            release.notes.as_deref(),
            Some("- feat(chart): new chart (#7)")
        );
        assert_eq!(release.date.as_deref(), Some("2026-12-11T10:00:00Z"));
        assert!(release.url.ends_with("/releases/tag/v1.3.0"));
    }

    #[tokio::test]
    async fn no_release_yet_is_not_an_error() {
        let base = serve(Router::new()).await;
        assert_eq!(
            fetch_latest_release_from(&reqwest::Client::new(), &base)
                .await
                .unwrap(),
            None
        );
    }

    #[tokio::test]
    async fn trigger_sends_the_token_and_reports_rejections() {
        let base = serve(Router::new().route(
            "/v1/update",
            post(
                |headers: HeaderMap, query: axum::extract::RawQuery| async move {
                    assert_eq!(query.0.as_deref(), Some("async=true"));
                    if headers.get("authorization").and_then(|v| v.to_str().ok())
                        == Some("Bearer good")
                    {
                        axum::http::StatusCode::OK
                    } else {
                        axum::http::StatusCode::UNAUTHORIZED
                    }
                },
            ),
        ))
        .await;
        let client = reqwest::Client::new();
        let good = Updater {
            url: base.clone(),
            token: "good".into(),
        };
        let bad = Updater {
            url: base,
            token: "bad".into(),
        };
        assert_eq!(
            trigger_update(&client, &good).await.unwrap(),
            TriggerOutcome::Started
        );
        assert!(trigger_update(&client, &bad).await.is_err());
    }

    #[tokio::test]
    async fn a_slow_updater_counts_as_started() {
        let base = serve(Router::new().route(
            "/v1/update",
            post(|| async {
                tokio::time::sleep(Duration::from_secs(5)).await;
                axum::http::StatusCode::OK
            }),
        ))
        .await;
        let updater = Updater {
            url: base,
            token: "t".into(),
        };
        let outcome = trigger_update_with_wait(
            &reqwest::Client::new(),
            &updater,
            Duration::from_millis(200),
        )
        .await
        .unwrap();
        assert_eq!(outcome, TriggerOutcome::Started);
    }

    #[tokio::test]
    async fn an_unreachable_updater_is_an_error() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        drop(listener);
        let updater = Updater {
            url: format!("http://{address}"),
            token: "t".into(),
        };
        assert!(trigger_update(&reqwest::Client::new(), &updater)
            .await
            .is_err());
    }
}
