//! HTTP client for the IBKR Flex Web Service (version 3).
//!
//! The service is report-only: a Flex token can download the statements its owner
//! configured and nothing else, so it cannot place orders or move money.
//! Generation is asynchronous — `SendRequest` returns a reference code and
//! `GetStatement` answers "in progress" until the report is ready.
//!
//! The token travels as a query parameter, as IBKR requires. It is therefore only
//! ever sent to an `https://*.interactivebrokers.com` host, and request errors are
//! stripped of their URL before they can reach a log or the UI.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::error::{IbkrFlexError, Result};
use chrono::NaiveDate;
use reqwest::Url;

use super::parser::{
    parse_service_response, parse_statement_document, FlexDocument, FlexServiceResponse,
    FlexStatement,
};

pub const FLEX_SEND_REQUEST_URL: &str =
    "https://ndcdyn.interactivebrokers.com/AccountManagement/FlexWebService/SendRequest";
const FLEX_API_VERSION: &str = "3";
/// IBKR rejects Flex requests that carry no user agent.
const USER_AGENT: &str = "Wealthfolio";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// `GetStatement` codes meaning "not ready yet, ask again".
const RETRYABLE_CODES: &[&str] = &["1001", "1004", "1009", "1018", "1019", "1021"];
/// Waits between `GetStatement` attempts, about two minutes in total.
const POLL_DELAYS: &[Duration] = &[
    Duration::from_secs(2),
    Duration::from_secs(3),
    Duration::from_secs(5),
    Duration::from_secs(5),
    Duration::from_secs(10),
    Duration::from_secs(10),
    Duration::from_secs(15),
    Duration::from_secs(15),
    Duration::from_secs(20),
    Duration::from_secs(30),
];
/// IBKR's Flex limits: at least one second between requests, at most ten a minute.
const MIN_REQUEST_GAP: Duration = Duration::from_secs(1);
const MAX_REQUESTS_PER_MINUTE: usize = 10;
const RATE_WINDOW: Duration = Duration::from_secs(60);
/// Longest period one statement request may cover (`fd`/`td`).
pub const MAX_PERIOD_DAYS: u64 = 365;

/// An explicit statement period, sent as `fd`/`td` (`yyyyMMdd`) instead of the
/// period saved in the Flex Query.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlexPeriod {
    pub from: NaiveDate,
    pub to: NaiveDate,
}

/// Keeps requests within IBKR's limits; shared by every request of one client.
#[derive(Debug)]
struct RateLimiter {
    min_gap: Duration,
    per_window: usize,
    window: Duration,
    sent: Mutex<VecDeque<Instant>>,
}

impl RateLimiter {
    fn new(min_gap: Duration, per_window: usize, window: Duration) -> Self {
        Self {
            min_gap,
            per_window,
            window,
            sent: Mutex::new(VecDeque::new()),
        }
    }

    /// How long to wait at `now` before the next request, given the requests sent.
    fn delay(&self, sent: &VecDeque<Instant>, now: Instant) -> Duration {
        let after_last = sent
            .back()
            .map(|last| (*last + self.min_gap).saturating_duration_since(now))
            .unwrap_or_default();
        let recent: Vec<&Instant> = sent
            .iter()
            .filter(|at| now.saturating_duration_since(**at) < self.window)
            .collect();
        let for_window = if recent.len() >= self.per_window {
            let oldest_counted = recent[recent.len() - self.per_window];
            (*oldest_counted + self.window).saturating_duration_since(now)
        } else {
            Duration::ZERO
        };
        after_last.max(for_window)
    }

    async fn acquire(&self) {
        let delay = {
            let sent = self.sent.lock().unwrap_or_else(|p| p.into_inner());
            self.delay(&sent, Instant::now())
        };
        if !delay.is_zero() {
            tokio::time::sleep(delay).await;
        }
        let mut sent = self.sent.lock().unwrap_or_else(|p| p.into_inner());
        let now = Instant::now();
        sent.push_back(now);
        while sent
            .front()
            .is_some_and(|at| now.saturating_duration_since(*at) >= self.window)
        {
            sent.pop_front();
        }
    }
}

/// Where the Flex service lives; tests point it at a local server.
#[derive(Debug, Clone)]
pub struct FlexEndpoint {
    send_request_url: Url,
    allow_insecure_local: bool,
}

impl Default for FlexEndpoint {
    fn default() -> Self {
        Self {
            send_request_url: Url::parse(FLEX_SEND_REQUEST_URL)
                .expect("the Flex SendRequest URL is a valid constant"),
            allow_insecure_local: false,
        }
    }
}

impl FlexEndpoint {
    #[cfg(test)]
    pub(super) fn local(base: &str) -> Self {
        Self {
            send_request_url: Url::parse(&format!("{base}/SendRequest")).unwrap(),
            allow_insecure_local: true,
        }
    }

    /// Only IBKR's own HTTPS hosts may receive the token.
    fn is_trusted(&self, url: &Url) -> bool {
        let Some(host) = url.host_str() else {
            return false;
        };
        if self.allow_insecure_local {
            return host == "127.0.0.1";
        }
        url.scheme() == "https"
            && (host == "interactivebrokers.com" || host.ends_with(".interactivebrokers.com"))
    }
}

pub struct FlexClient {
    http: reqwest::Client,
    endpoint: FlexEndpoint,
    poll_delays: Vec<Duration>,
    limiter: RateLimiter,
}

/// reqwest errors name the request URL, and therefore the token: the URL is
/// stripped before the cause is logged, and only the kind is returned.
fn request_error(error: reqwest::Error) -> IbkrFlexError {
    let error = error.without_url();
    let mut cause = error.to_string();
    let mut source = std::error::Error::source(&error);
    while let Some(inner) = source {
        cause.push_str(": ");
        cause.push_str(&inner.to_string());
        source = inner.source();
    }
    log::warn!(
        "IBKR Flex request failed (timeout: {}, connect: {}, body: {}): {cause}",
        error.is_timeout(),
        error.is_connect(),
        error.is_body() || error.is_decode()
    );
    IbkrFlexError::Unreachable
}

/// Classify a refusal from the Flex service by its documented error code.
fn refusal_error(code: Option<&str>) -> IbkrFlexError {
    match code {
        Some("1012") => IbkrFlexError::TokenExpired,
        Some("1015") => IbkrFlexError::TokenInvalid,
        Some("1014") => IbkrFlexError::QueryInvalid,
        Some("1013") => IbkrFlexError::IpRestricted,
        // Keep only a numeric code; the response text is not carried further.
        Some(code)
            if !code.is_empty() && code.len() <= 8 && code.bytes().all(|b| b.is_ascii_digit()) =>
        {
            IbkrFlexError::Refused(code.to_string())
        }
        _ => IbkrFlexError::BadResponse,
    }
}

/// A refusal of a request that named a period: unless IBKR blamed the token, the
/// query or the address, the period is what it refused.
fn period_refusal_error(code: Option<&str>) -> IbkrFlexError {
    match refusal_error(code) {
        IbkrFlexError::Refused(_) | IbkrFlexError::BadResponse => IbkrFlexError::PeriodRefused,
        other => other,
    }
}

impl FlexClient {
    pub fn new(endpoint: FlexEndpoint) -> Result<Self> {
        // The local test server has no limits to respect.
        let rate_limited = !endpoint.allow_insecure_local;
        let mut client = Self::with_endpoint(endpoint, POLL_DELAYS.to_vec())?;
        if rate_limited {
            client.limiter =
                RateLimiter::new(MIN_REQUEST_GAP, MAX_REQUESTS_PER_MINUTE, RATE_WINDOW);
        }
        Ok(client)
    }

    /// Without rate limiting: tests poll a local server.
    fn with_endpoint(endpoint: FlexEndpoint, poll_delays: Vec<Duration>) -> Result<Self> {
        let http = wealthfolio_http::client_builder()
            .timeout(REQUEST_TIMEOUT)
            // A redirect could carry the token to another host.
            .redirect(reqwest::redirect::Policy::none())
            .user_agent(USER_AGENT)
            .build()
            .map_err(|_| IbkrFlexError::Unreachable)?;
        Ok(Self {
            http,
            endpoint,
            poll_delays,
            limiter: RateLimiter::new(Duration::ZERO, usize::MAX, RATE_WINDOW),
        })
    }

    async fn get(
        &self,
        url: &Url,
        token: &str,
        query: &str,
        period: Option<FlexPeriod>,
    ) -> Result<String> {
        if !self.endpoint.is_trusted(url) {
            return Err(IbkrFlexError::UntrustedHost);
        }
        let mut params = vec![
            ("t", token.to_string()),
            ("q", query.to_string()),
            ("v", FLEX_API_VERSION.to_string()),
        ];
        if let Some(period) = period {
            params.push(("fd", period.from.format("%Y%m%d").to_string()));
            params.push(("td", period.to.format("%Y%m%d").to_string()));
        }
        self.limiter.acquire().await;
        let response = self
            .http
            .get(url.clone())
            .query(&params)
            .send()
            .await
            .map_err(request_error)?;
        if !response.status().is_success() {
            log::warn!("IBKR Flex answered HTTP {}", response.status().as_u16());
            return Err(IbkrFlexError::BadResponse);
        }
        response.text().await.map_err(request_error)
    }

    /// Generate and download the Flex statement of `query_id`, over `period` when
    /// given (at most [`MAX_PERIOD_DAYS`]) or the query's own period otherwise.
    pub async fn fetch_statements(
        &self,
        token: &str,
        query_id: &str,
        period: Option<FlexPeriod>,
    ) -> Result<Vec<FlexStatement>> {
        let accepted = self
            .get(&self.endpoint.send_request_url, token, query_id, period)
            .await?;
        let (reference_code, statement_url) = match parse_service_response(&accepted)? {
            FlexServiceResponse::Accepted {
                reference_code,
                url,
            } => (reference_code, url),
            FlexServiceResponse::Failed { code, .. } if period.is_some() => {
                // Dates and IBKR's numeric code only: no token, account or amount.
                if let Some(period) = period {
                    log::warn!(
                        "IBKR Flex refused period {}..{} (code {:?})",
                        period.from.format("%Y%m%d"),
                        period.to.format("%Y%m%d"),
                        code.as_deref().filter(|code| code.len() <= 8)
                    );
                }
                return Err(period_refusal_error(code.as_deref()));
            }
            FlexServiceResponse::Failed { code, .. } => return Err(refusal_error(code.as_deref())),
        };
        let statement_url = match statement_url {
            Some(url) => Url::parse(&url).map_err(|_| IbkrFlexError::BadResponse)?,
            None => self
                .endpoint
                .send_request_url
                .join("GetStatement")
                .map_err(|_| IbkrFlexError::BadResponse)?,
        };

        let mut delays = self.poll_delays.iter();
        loop {
            let body = self
                .get(&statement_url, token, &reference_code, None)
                .await?;
            match parse_statement_document(&body)? {
                FlexDocument::Statements(statements) => return Ok(statements),
                FlexDocument::Service(FlexServiceResponse::Failed { code, .. })
                    if code
                        .as_deref()
                        .is_some_and(|code| RETRYABLE_CODES.contains(&code)) =>
                {
                    let Some(delay) = delays.next() else {
                        return Err(IbkrFlexError::StillGenerating);
                    };
                    log::debug!("IBKR Flex statement not ready (code {code:?}); retrying");
                    tokio::time::sleep(*delay).await;
                }
                FlexDocument::Service(FlexServiceResponse::Failed { code, .. }) => {
                    return Err(refusal_error(code.as_deref()))
                }
                FlexDocument::Service(FlexServiceResponse::Accepted { .. }) => {
                    return Err(IbkrFlexError::BadResponse)
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// Serves the bodies `make_bodies` builds from the server's own base URL, in order,
    /// and records each request line.
    async fn serve(
        make_bodies: impl FnOnce(&str) -> Vec<String>,
    ) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let bodies = make_bodies(&base);
        let requests = Arc::new(Mutex::new(Vec::new()));
        let recorded = requests.clone();
        tokio::spawn(async move {
            for body in bodies {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut buffer = vec![0u8; 8192];
                let read = socket.read(&mut buffer).await.unwrap();
                let request = String::from_utf8_lossy(&buffer[..read]).to_string();
                recorded
                    .lock()
                    .unwrap()
                    .push(request.lines().next().unwrap_or_default().to_string());
                let response = format!(
                    "HTTP/1.1 200 OK
Content-Type: text/xml
Content-Length: {}
Connection: close

{}",
                    body.len(),
                    body
                );
                socket.write_all(response.as_bytes()).await.unwrap();
            }
        });
        (base, requests)
    }

    fn accepted(base: &str) -> String {
        format!(
            "<FlexStatementResponse><Status>Success</Status><ReferenceCode>REF1</ReferenceCode><Url>{base}/GetStatement</Url></FlexStatementResponse>"
        )
    }

    const STATEMENT: &str = r#"<FlexQueryResponse><FlexStatements count="1"><FlexStatement accountId="U1"><Trades><Trade symbol="AAPL"/></Trades></FlexStatement></FlexStatements></FlexQueryResponse>"#;
    const IN_PROGRESS: &str = "<FlexStatementResponse><Status>Warn</Status><ErrorCode>1019</ErrorCode><ErrorMessage>Statement generation in progress.</ErrorMessage></FlexStatementResponse>";

    fn client(base: &str, polls: usize) -> FlexClient {
        FlexClient::with_endpoint(FlexEndpoint::local(base), vec![Duration::ZERO; polls]).unwrap()
    }

    #[tokio::test]
    async fn requests_then_polls_until_the_statement_is_ready() {
        let (base, requests) =
            serve(|base| vec![accepted(base), IN_PROGRESS.into(), STATEMENT.into()]).await;
        let statements = client(&base, 3)
            .fetch_statements("secret-token", "42", None)
            .await
            .unwrap();
        assert_eq!(statements.len(), 1);
        assert_eq!(statements[0].account_id, "U1");

        let requests = requests.lock().unwrap().clone();
        assert_eq!(requests.len(), 3);
        assert!(requests[0].starts_with("GET /SendRequest?t=secret-token&q=42&v=3 "));
        assert!(requests[1].starts_with("GET /GetStatement?t=secret-token&q=REF1&v=3 "));
    }

    #[tokio::test]
    async fn gives_up_when_the_statement_stays_in_progress() {
        let (base, requests) =
            serve(|base| vec![accepted(base), IN_PROGRESS.into(), IN_PROGRESS.into()]).await;
        let error = client(&base, 1)
            .fetch_statements("secret-token", "42", None)
            .await
            .unwrap_err();
        assert!(matches!(error, IbkrFlexError::StillGenerating));
        assert_eq!(requests.lock().unwrap().len(), 3);
    }

    #[tokio::test]
    async fn refusal_is_classified_by_its_code() {
        let (base, _) = serve(|_| {
            vec!["<FlexStatementResponse><Status>Fail</Status><ErrorCode>1012</ErrorCode><ErrorMessage>Token has expired.</ErrorMessage></FlexStatementResponse>".into()]
        })
        .await;
        let error = client(&base, 0)
            .fetch_statements("secret-token", "42", None)
            .await
            .unwrap_err();
        assert!(matches!(error, IbkrFlexError::TokenExpired));
    }

    #[tokio::test]
    async fn connection_errors_do_not_leak_the_token() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        drop(listener);
        let error = client(&base, 0)
            .fetch_statements("secret-token", "42", None)
            .await
            .unwrap_err();
        assert!(matches!(error, IbkrFlexError::Unreachable));
        assert!(!format!("{error:?}").contains("secret-token"));
    }

    #[tokio::test]
    async fn never_sends_the_token_to_a_foreign_download_address() {
        let (base, requests) = serve(|_| {
            vec!["<FlexStatementResponse><Status>Success</Status><ReferenceCode>R</ReferenceCode><Url>https://example.com/GetStatement</Url></FlexStatementResponse>".into()]
        })
        .await;
        let error = client(&base, 0)
            .fetch_statements("secret-token", "42", None)
            .await
            .unwrap_err();
        assert!(matches!(error, IbkrFlexError::UntrustedHost));
        assert_eq!(requests.lock().unwrap().len(), 1);
    }

    fn period() -> FlexPeriod {
        FlexPeriod {
            from: NaiveDate::from_ymd_opt(2024, 1, 1).unwrap(),
            to: NaiveDate::from_ymd_opt(2024, 12, 30).unwrap(),
        }
    }

    #[tokio::test]
    async fn sends_the_period_as_fd_and_td() {
        let (base, requests) = serve(|base| vec![accepted(base), STATEMENT.into()]).await;
        client(&base, 0)
            .fetch_statements("secret-token", "42", Some(period()))
            .await
            .unwrap();
        let requests = requests.lock().unwrap().clone();
        assert!(requests[0]
            .starts_with("GET /SendRequest?t=secret-token&q=42&v=3&fd=20240101&td=20241230 "));
        // The download itself names no period.
        assert!(requests[1].starts_with("GET /GetStatement?t=secret-token&q=REF1&v=3 "));
    }

    #[tokio::test]
    async fn a_refused_period_is_reported_as_such() {
        let (base, _) = serve(|_| {
            vec!["<FlexStatementResponse><Status>Fail</Status><ErrorCode>1003</ErrorCode><ErrorMessage>Statement is not available.</ErrorMessage></FlexStatementResponse>".into()]
        })
        .await;
        let error = client(&base, 0)
            .fetch_statements("secret-token", "42", Some(period()))
            .await
            .unwrap_err();
        assert!(matches!(error, IbkrFlexError::PeriodRefused));
        assert_eq!(error.code(), "IBKR_PERIOD_REFUSED");
    }

    #[test]
    fn rate_limiter_keeps_a_gap_and_ten_requests_a_minute() {
        let limiter = RateLimiter::new(MIN_REQUEST_GAP, MAX_REQUESTS_PER_MINUTE, RATE_WINDOW);
        let start = Instant::now();
        let mut sent = VecDeque::new();
        assert_eq!(limiter.delay(&sent, start), Duration::ZERO);

        sent.push_back(start);
        assert_eq!(
            limiter.delay(&sent, start + Duration::from_millis(300)),
            Duration::from_millis(700)
        );

        // Ten requests two seconds apart: the eleventh waits for the first to age out.
        sent.clear();
        for i in 0..10 {
            sent.push_back(start + Duration::from_secs(2 * i));
        }
        let now = start + Duration::from_secs(20);
        assert_eq!(limiter.delay(&sent, now), Duration::from_secs(40));
        assert_eq!(
            limiter.delay(&sent, start + Duration::from_secs(60)),
            Duration::ZERO
        );
    }

    #[test]
    fn only_ibkr_https_hosts_are_trusted() {
        let endpoint = FlexEndpoint::default();
        for (url, trusted) in [
            (FLEX_SEND_REQUEST_URL, true),
            ("https://gdcdyn.interactivebrokers.com/x", true),
            ("http://ndcdyn.interactivebrokers.com/x", false),
            ("https://interactivebrokers.com.evil.test/x", false),
            ("https://evilinteractivebrokers.com/x", false),
        ] {
            assert_eq!(
                endpoint.is_trusted(&Url::parse(url).unwrap()),
                trusted,
                "{url}"
            );
        }
    }
}
