//! Configuration, on-demand and scheduled sync of IBKR Flex statements into local
//! accounts.
//!
//! The Flex token lives only in the platform `SecretStore`; the rest of the
//! configuration (Query ID, start date, account links, last result) is a local,
//! non-synced app setting. Activities are written through the same local
//! `BrokerSyncServiceTrait::upsert_account_activities` path as other broker
//! imports, so asset creation, deduplication and user-edit protection are shared.
//! Linked accounts keep no provider identifiers, so Wealthfolio Connect never
//! treats them as its own.
//!
//! Only one sync runs at a time per service: IBKR throttles Flex requests, and two
//! concurrent syncs would download the statement twice and race on `last_sync`.

use std::collections::{BTreeMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use wealthfolio_core::accounts::AccountServiceTrait;
use wealthfolio_core::secrets::SecretStore;
use wealthfolio_core::settings::SettingsServiceTrait;

use super::client::{FlexClient, FlexEndpoint};
use super::error::{IbkrFlexError, Result};
use super::mapping::{map_cash_transaction, map_trade, record_date, MappedRecord};
use super::parser::{FlexRecord, FlexStatement};
use crate::broker::{AccountUniversalActivity, BrokerSyncServiceTrait};

/// Secret-store key of the Flex Web Service token.
pub const IBKR_FLEX_TOKEN_SECRET_KEY: &str = "ibkr_flex_token";
/// App-setting key of the non-secret IBKR Flex configuration.
pub const IBKR_FLEX_CONFIG_SETTING_KEY: &str = "ibkr_flex_config";
/// Interval between scheduled syncs (fixed, to stay well within IBKR's limits).
pub const IBKR_FLEX_SYNC_INTERVAL: Duration = Duration::from_secs(4 * 60 * 60);
/// Delay before the first scheduled sync, so startup work settles first.
pub const IBKR_FLEX_SYNC_INITIAL_DELAY: Duration = Duration::from_secs(90);

/// Links an IBKR account (`U1234567`) to a local account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IbkrAccountLink {
    pub ibkr_account_id: String,
    pub account_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IbkrSkippedRecords {
    pub label: String,
    pub count: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IbkrAccountSyncResult {
    pub ibkr_account_id: String,
    pub account_id: String,
    pub activities_upserted: usize,
    pub assets_created: usize,
    pub needs_review: usize,
    /// Records dated before the configured start date.
    pub before_start_date: usize,
    pub skipped: Vec<IbkrSkippedRecords>,
    /// Public error code when this account's import failed.
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IbkrFlexSyncResult {
    pub synced_at: DateTime<Utc>,
    pub accounts: Vec<IbkrAccountSyncResult>,
    /// IBKR accounts in the statement that are not linked to a local account.
    pub unlinked_ibkr_account_ids: Vec<String>,
    pub error: Option<String>,
}

/// Persisted configuration (never contains the token).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredConfig {
    query_id: Option<String>,
    start_date: Option<NaiveDate>,
    #[serde(default)]
    account_links: Vec<IbkrAccountLink>,
    last_sync: Option<IbkrFlexSyncResult>,
    /// Absent in configurations stored before scheduled sync existed.
    #[serde(default)]
    auto_sync: bool,
}

/// What the UI sees; `has_token` replaces the token itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IbkrFlexStatus {
    pub has_token: bool,
    pub query_id: Option<String>,
    pub start_date: Option<NaiveDate>,
    pub account_links: Vec<IbkrAccountLink>,
    pub last_sync: Option<IbkrFlexSyncResult>,
    pub auto_sync: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IbkrFlexConfigUpdate {
    /// A new token; omitted or blank keeps the stored one.
    pub token: Option<String>,
    pub query_id: Option<String>,
    pub start_date: Option<NaiveDate>,
    #[serde(default)]
    pub account_links: Vec<IbkrAccountLink>,
    #[serde(default)]
    pub auto_sync: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IbkrFlexConnectionTest {
    pub ibkr_account_ids: Vec<String>,
    pub from_date: Option<String>,
    pub to_date: Option<String>,
}

/// What a scheduled sync did.
#[derive(Debug)]
pub enum IbkrScheduledSync {
    /// Automatic sync is turned off.
    Disabled,
    /// The token, Query ID or account links are missing.
    NotConfigured,
    /// Another sync was running.
    AlreadyRunning,
    /// The sync ran; its result is also stored as the last sync.
    Ran(Result<IbkrFlexSyncResult>),
}

pub struct IbkrFlexService {
    secret_store: Arc<dyn SecretStore>,
    settings_service: Arc<dyn SettingsServiceTrait>,
    account_service: Arc<dyn AccountServiceTrait>,
    sync_service: Arc<dyn BrokerSyncServiceTrait>,
    endpoint: FlexEndpoint,
    sync_running: AtomicBool,
}

/// Marks a sync as running until dropped.
struct SyncGuard<'a>(&'a AtomicBool);

impl Drop for SyncGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

fn normalize_query_id(query_id: Option<String>) -> Result<Option<String>> {
    let Some(query_id) = query_id
        .map(|id| id.trim().to_string())
        .filter(|id| !id.is_empty())
    else {
        return Ok(None);
    };
    if query_id.len() > 32 || !query_id.chars().all(|c| c.is_ascii_digit()) {
        return Err(IbkrFlexError::InvalidQueryId);
    }
    Ok(Some(query_id))
}

fn normalize_ibkr_account_id(id: &str) -> Result<String> {
    let id = id.trim().to_ascii_uppercase();
    if id.is_empty() || id.len() > 32 || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err(IbkrFlexError::InvalidAccountId);
    }
    Ok(id)
}

/// Activities grouped for one linked account, ready to upsert.
#[derive(Debug, Default)]
struct AccountBatch {
    result: IbkrAccountSyncResult,
    activities: Vec<AccountUniversalActivity>,
}

fn map_statement(
    statement: &FlexStatement,
    link: &IbkrAccountLink,
    start_date: Option<NaiveDate>,
) -> AccountBatch {
    let mut batch = AccountBatch {
        result: IbkrAccountSyncResult {
            ibkr_account_id: link.ibkr_account_id.clone(),
            account_id: link.account_id.clone(),
            ..Default::default()
        },
        ..Default::default()
    };
    let mut skipped: BTreeMap<String, usize> = statement
        .unsupported_records
        .iter()
        .map(|(section, count)| (section.clone(), *count))
        .collect();

    type Mapper = fn(&FlexRecord, &str) -> MappedRecord;
    let sources: [(&[FlexRecord], Mapper); 2] = [
        (&statement.trades, map_trade),
        (&statement.cash_transactions, map_cash_transaction),
    ];
    for (records, mapper) in sources {
        for record in records {
            if let (Some(start), Some(date)) = (start_date, record_date(record)) {
                if date < start {
                    batch.result.before_start_date += 1;
                    continue;
                }
            }
            match mapper(record, &statement.account_id) {
                MappedRecord::Activity(activity) => batch.activities.push(*activity),
                MappedRecord::Skipped(label) => *skipped.entry(label).or_default() += 1,
            }
        }
    }
    batch.result.skipped = skipped
        .into_iter()
        .map(|(label, count)| IbkrSkippedRecords { label, count })
        .collect();
    batch
}

/// Pair each statement with its linked account; report statements with no link.
fn plan_batches(
    statements: &[FlexStatement],
    links: &[IbkrAccountLink],
    start_date: Option<NaiveDate>,
) -> (Vec<AccountBatch>, Vec<String>) {
    let mut batches = Vec::new();
    let mut unlinked = Vec::new();
    for statement in statements {
        let statement_account = statement.account_id.trim().to_ascii_uppercase();
        match links
            .iter()
            .find(|link| link.ibkr_account_id == statement_account)
        {
            Some(link) => batches.push(map_statement(statement, link, start_date)),
            None => unlinked.push(statement_account),
        }
    }
    unlinked.sort();
    unlinked.dedup();
    (batches, unlinked)
}

impl IbkrFlexService {
    pub fn new(
        secret_store: Arc<dyn SecretStore>,
        settings_service: Arc<dyn SettingsServiceTrait>,
        account_service: Arc<dyn AccountServiceTrait>,
        sync_service: Arc<dyn BrokerSyncServiceTrait>,
    ) -> Self {
        Self {
            secret_store,
            settings_service,
            account_service,
            sync_service,
            endpoint: FlexEndpoint::default(),
            sync_running: AtomicBool::new(false),
        }
    }

    #[cfg(test)]
    fn with_endpoint(mut self, endpoint: FlexEndpoint) -> Self {
        self.endpoint = endpoint;
        self
    }

    fn begin_sync(&self) -> Option<SyncGuard<'_>> {
        self.sync_running
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .ok()
            .map(|_| SyncGuard(&self.sync_running))
    }

    fn load_config(&self) -> Result<StoredConfig> {
        match self
            .settings_service
            .get_setting_value(IBKR_FLEX_CONFIG_SETTING_KEY)?
        {
            Some(json) => serde_json::from_str(&json).map_err(|_| {
                IbkrFlexError::Core(wealthfolio_core::Error::InvalidConfigValue(
                    IBKR_FLEX_CONFIG_SETTING_KEY.into(),
                ))
            }),
            None => Ok(StoredConfig::default()),
        }
    }

    async fn save_config(&self, config: &StoredConfig) -> Result<()> {
        let json = serde_json::to_string(config).map_err(|_| {
            IbkrFlexError::Core(wealthfolio_core::Error::InvalidConfigValue(
                IBKR_FLEX_CONFIG_SETTING_KEY.into(),
            ))
        })?;
        Ok(self
            .settings_service
            .set_setting_value(IBKR_FLEX_CONFIG_SETTING_KEY, &json)
            .await?)
    }

    fn token(&self) -> Result<Option<String>> {
        Ok(self
            .secret_store
            .get_secret(IBKR_FLEX_TOKEN_SECRET_KEY)?
            .map(|token| token.trim().to_string())
            .filter(|token| !token.is_empty()))
    }

    fn status_from(&self, config: StoredConfig) -> Result<IbkrFlexStatus> {
        Ok(IbkrFlexStatus {
            has_token: self.token()?.is_some(),
            query_id: config.query_id,
            start_date: config.start_date,
            account_links: config.account_links,
            last_sync: config.last_sync,
            auto_sync: config.auto_sync,
        })
    }

    pub fn get_status(&self) -> Result<IbkrFlexStatus> {
        let config = self.load_config()?;
        self.status_from(config)
    }

    pub async fn update_config(&self, update: IbkrFlexConfigUpdate) -> Result<IbkrFlexStatus> {
        let query_id = normalize_query_id(update.query_id)?;

        let mut seen = HashSet::new();
        let mut account_links = Vec::with_capacity(update.account_links.len());
        for link in update.account_links {
            let ibkr_account_id = normalize_ibkr_account_id(&link.ibkr_account_id)?;
            if !seen.insert(ibkr_account_id.clone()) {
                return Err(IbkrFlexError::DuplicateLink);
            }
            self.account_service
                .get_account(&link.account_id)
                .map_err(|_| IbkrFlexError::LinkedAccountNotFound)?;
            account_links.push(IbkrAccountLink {
                ibkr_account_id,
                account_id: link.account_id,
            });
        }

        if let Some(token) = update
            .token
            .map(|token| token.trim().to_string())
            .filter(|token| !token.is_empty())
        {
            if token.len() > 256 || token.chars().any(char::is_whitespace) {
                return Err(IbkrFlexError::InvalidTokenFormat);
            }
            self.secret_store
                .set_secret(IBKR_FLEX_TOKEN_SECRET_KEY, &token)?;
        }

        let mut config = self.load_config()?;
        config.query_id = query_id;
        config.start_date = update.start_date;
        config.account_links = account_links;
        config.auto_sync = update.auto_sync;
        self.save_config(&config).await?;
        self.status_from(config)
    }

    /// Forget the token; the rest of the configuration is kept.
    pub fn delete_token(&self) -> Result<()> {
        Ok(self
            .secret_store
            .delete_secret(IBKR_FLEX_TOKEN_SECRET_KEY)?)
    }

    fn credentials(&self, config: &StoredConfig) -> Result<(String, String)> {
        let token = self.token()?.ok_or(IbkrFlexError::TokenMissing)?;
        let query_id = config
            .query_id
            .clone()
            .ok_or(IbkrFlexError::QueryIdMissing)?;
        Ok((token, query_id))
    }

    async fn fetch(&self, config: &StoredConfig) -> Result<Vec<FlexStatement>> {
        let (token, query_id) = self.credentials(config)?;
        FlexClient::new(self.endpoint.clone())?
            .fetch_statements(&token, &query_id)
            .await
    }

    /// Download the statement once to check the token and list its accounts. Writes nothing.
    pub async fn test_connection(&self) -> Result<IbkrFlexConnectionTest> {
        let config = self.load_config()?;
        let statements = self.fetch(&config).await?;
        let mut ibkr_account_ids: Vec<String> = statements
            .iter()
            .map(|statement| statement.account_id.trim().to_ascii_uppercase())
            .collect();
        ibkr_account_ids.sort();
        ibkr_account_ids.dedup();
        Ok(IbkrFlexConnectionTest {
            ibkr_account_ids,
            from_date: statements.first().and_then(|s| s.from_date.clone()),
            to_date: statements.first().and_then(|s| s.to_date.clone()),
        })
    }

    /// Download the statement and import it into the linked accounts.
    pub async fn sync(&self) -> Result<IbkrFlexSyncResult> {
        let _guard = self.begin_sync().ok_or(IbkrFlexError::SyncInProgress)?;
        self.run_sync().await
    }

    /// One scheduled sync. Makes no request unless automatic sync is on and the
    /// token, Query ID and at least one account link are configured. Logs only the
    /// outcome and public error codes.
    pub async fn run_scheduled_sync(&self) -> IbkrScheduledSync {
        let config = match self.load_config() {
            Ok(config) => config,
            Err(error) => {
                log::warn!(
                    "IBKR Flex scheduled sync skipped: configuration unreadable ({})",
                    error.code()
                );
                return IbkrScheduledSync::NotConfigured;
            }
        };
        if !config.auto_sync {
            log::debug!("IBKR Flex scheduled sync skipped: automatic sync is off");
            return IbkrScheduledSync::Disabled;
        }
        let has_token = match self.token() {
            Ok(token) => token.is_some(),
            Err(error) => {
                log::warn!(
                    "IBKR Flex scheduled sync skipped: token unreadable ({})",
                    error.code()
                );
                return IbkrScheduledSync::NotConfigured;
            }
        };
        if !has_token || config.query_id.is_none() || config.account_links.is_empty() {
            log::info!("IBKR Flex scheduled sync skipped: token, Query ID or account link missing");
            return IbkrScheduledSync::NotConfigured;
        }
        let Some(_guard) = self.begin_sync() else {
            log::info!("IBKR Flex scheduled sync skipped: another sync is running");
            return IbkrScheduledSync::AlreadyRunning;
        };

        let outcome = self.run_sync().await;
        match &outcome {
            Ok(result) => {
                let failed: Vec<&str> = result
                    .accounts
                    .iter()
                    .filter_map(|account| account.error.as_deref())
                    .collect();
                if failed.is_empty() {
                    log::info!("IBKR Flex scheduled sync completed");
                } else {
                    log::warn!("IBKR Flex scheduled sync completed with account errors {failed:?}");
                }
            }
            Err(error) => log::warn!("IBKR Flex scheduled sync failed ({})", error.code()),
        }
        IbkrScheduledSync::Ran(outcome)
    }

    /// Run scheduled syncs after `initial_delay`, then every `interval`, while
    /// `keep_running` holds. The caller owns the task and aborts it with its profile.
    pub async fn run_periodic_sync(
        &self,
        initial_delay: Duration,
        interval: Duration,
        keep_running: impl Fn() -> bool,
    ) {
        tokio::time::sleep(initial_delay).await;
        while keep_running() {
            self.run_scheduled_sync().await;
            tokio::time::sleep(interval).await;
        }
    }

    /// The sync itself; the caller holds the sync guard.
    async fn run_sync(&self) -> Result<IbkrFlexSyncResult> {
        let config = self.load_config()?;
        if config.account_links.is_empty() {
            return Err(IbkrFlexError::NoLinkedAccount);
        }

        let statements = match self.fetch(&config).await {
            Ok(statements) => statements,
            Err(error) => {
                self.record_last_sync(IbkrFlexSyncResult {
                    synced_at: Utc::now(),
                    accounts: Vec::new(),
                    unlinked_ibkr_account_ids: Vec::new(),
                    error: Some(error.code()),
                })
                .await?;
                return Err(error);
            }
        };

        let (batches, unlinked_ibkr_account_ids) =
            plan_batches(&statements, &config.account_links, config.start_date);
        let mut accounts = Vec::with_capacity(batches.len());
        for batch in batches {
            let mut result = batch.result;
            match self
                .sync_service
                .upsert_account_activities(result.account_id.clone(), None, batch.activities)
                .await
            {
                Ok((upserted, assets_created, _, needs_review)) => {
                    result.activities_upserted = upserted;
                    result.assets_created = assets_created;
                    result.needs_review = needs_review;
                }
                Err(error) => {
                    log::warn!("IBKR Flex import failed for one linked account");
                    result.error = Some(error.public_error().error_code);
                }
            }
            accounts.push(result);
        }

        let result = IbkrFlexSyncResult {
            synced_at: Utc::now(),
            accounts,
            unlinked_ibkr_account_ids,
            error: None,
        };
        self.record_last_sync(result.clone()).await?;
        Ok(result)
    }

    /// Store a sync result over the configuration as it is *now*: the download can
    /// take minutes, and edits saved meanwhile must survive.
    async fn record_last_sync(&self, result: IbkrFlexSyncResult) -> Result<()> {
        let mut config = self.load_config()?;
        config.last_sync = Some(result);
        self.save_config(&config).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(ibkr: &str, account: &str) -> IbkrAccountLink {
        IbkrAccountLink {
            ibkr_account_id: ibkr.into(),
            account_id: account.into(),
        }
    }

    fn statement(account_id: &str) -> FlexStatement {
        FlexStatement {
            account_id: account_id.into(),
            trades: vec![
                FlexRecord::from_pairs([
                    ("symbol", "AAPL"),
                    ("currency", "USD"),
                    ("dateTime", "20251215;100000"),
                    ("quantity", "1"),
                    ("tradePrice", "190"),
                    ("transactionID", "1"),
                ]),
                FlexRecord::from_pairs([
                    ("symbol", "AAPL"),
                    ("currency", "USD"),
                    ("dateTime", "20260115;100000"),
                    ("quantity", "2"),
                    ("tradePrice", "200"),
                    ("transactionID", "2"),
                ]),
                FlexRecord::from_pairs([
                    ("assetCategory", "CASH"),
                    ("symbol", "EUR.USD"),
                    ("dateTime", "20260116;100000"),
                    ("quantity", "100"),
                    ("transactionID", "3"),
                ]),
            ],
            cash_transactions: vec![FlexRecord::from_pairs([
                ("type", "Dividends"),
                ("symbol", "AAPL"),
                ("currency", "USD"),
                ("amount", "0.5"),
                ("dateTime", "20260210"),
                ("transactionID", "4"),
            ])],
            unsupported_records: [("CorporateActions".to_string(), 2)].into_iter().collect(),
            ..Default::default()
        }
    }

    #[test]
    fn imports_only_linked_accounts_from_the_start_date() {
        let statements = vec![statement("U1"), statement("u2")];
        let (batches, unlinked) = plan_batches(
            &statements,
            &[link("U1", "local-1")],
            NaiveDate::from_ymd_opt(2026, 1, 1),
        );
        assert_eq!(unlinked, vec!["U2".to_string()]);
        assert_eq!(batches.len(), 1);

        let batch = &batches[0];
        assert_eq!(batch.result.account_id, "local-1");
        assert_eq!(batch.result.before_start_date, 1);
        let ids: Vec<_> = batch
            .activities
            .iter()
            .filter_map(|activity| activity.id.as_deref())
            .collect();
        assert_eq!(ids, vec!["ibkr-U1-2", "ibkr-U1-4"]);
        assert_eq!(
            batch.result.skipped,
            vec![
                IbkrSkippedRecords {
                    label: "CorporateActions".into(),
                    count: 2
                },
                IbkrSkippedRecords {
                    label: "Trade (CASH)".into(),
                    count: 1
                },
            ]
        );
    }

    #[test]
    fn without_start_date_everything_is_imported() {
        let (batches, _) = plan_batches(&[statement("U1")], &[link("U1", "a")], None);
        assert_eq!(batches[0].activities.len(), 3);
        assert_eq!(batches[0].result.before_start_date, 0);
    }

    #[test]
    fn validates_query_and_account_ids() {
        assert_eq!(
            normalize_query_id(Some(" 123456 ".into())).unwrap(),
            Some("123456".into())
        );
        assert_eq!(normalize_query_id(Some("  ".into())).unwrap(), None);
        assert!(normalize_query_id(Some("12a".into())).is_err());
        assert_eq!(normalize_ibkr_account_id(" u1234567 ").unwrap(), "U1234567");
        assert!(normalize_ibkr_account_id("U12 34").is_err());
    }

    #[test]
    fn stored_config_never_serializes_a_token() {
        let config = StoredConfig {
            query_id: Some("1".into()),
            ..Default::default()
        };
        let json = serde_json::to_string(&config).unwrap();
        assert!(!json.to_lowercase().contains("token"));
    }

    mod syncing {
        use super::super::*;
        use super::link;
        use crate::broker::{
            BrokerAccount, BrokerConnection, HoldingsBalance, HoldingsDiff, HoldingsOptionPosition,
            HoldingsPosition, SyncAccountsResponse, SyncConnectionsResponse,
        };
        use crate::broker_ingest::{
            BrokerSyncState, ImportRun, ImportRunMode, ImportRunStatus, ImportRunSummary,
        };
        use crate::platform::Platform;
        use async_trait::async_trait;
        use std::collections::HashMap;
        use std::sync::Mutex;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use wealthfolio_core::accounts::{Account, AccountUpdate, NewAccount};
        use wealthfolio_core::settings::{Settings, SettingsUpdate};
        use wealthfolio_core::Result as CoreResult;

        #[derive(Default)]
        struct MemorySecrets(Mutex<HashMap<String, String>>);

        impl SecretStore for MemorySecrets {
            fn set_secret(&self, service: &str, secret: &str) -> CoreResult<()> {
                self.0.lock().unwrap().insert(service.into(), secret.into());
                Ok(())
            }
            fn get_secret(&self, service: &str) -> CoreResult<Option<String>> {
                Ok(self.0.lock().unwrap().get(service).cloned())
            }
            fn delete_secret(&self, service: &str) -> CoreResult<()> {
                self.0.lock().unwrap().remove(service);
                Ok(())
            }
        }

        #[derive(Default)]
        struct MemorySettings(Mutex<HashMap<String, String>>);

        impl MemorySettings {
            fn config(&self) -> StoredConfig {
                let values = self.0.lock().unwrap();
                serde_json::from_str(&values[IBKR_FLEX_CONFIG_SETTING_KEY]).unwrap()
            }
            fn put(&self, config: &StoredConfig) {
                self.0.lock().unwrap().insert(
                    IBKR_FLEX_CONFIG_SETTING_KEY.into(),
                    serde_json::to_string(config).unwrap(),
                );
            }
        }

        #[async_trait]
        impl SettingsServiceTrait for MemorySettings {
            fn get_settings(&self) -> CoreResult<Settings> {
                Ok(Settings::default())
            }
            async fn update_settings(&self, _: &SettingsUpdate) -> CoreResult<()> {
                unimplemented!()
            }
            fn get_base_currency(&self) -> CoreResult<Option<String>> {
                Ok(None)
            }
            fn is_auto_update_check_enabled(&self) -> CoreResult<bool> {
                Ok(false)
            }
            fn is_sync_enabled(&self) -> CoreResult<bool> {
                Ok(false)
            }
            fn get_setting_value(&self, key: &str) -> CoreResult<Option<String>> {
                Ok(self.0.lock().unwrap().get(key).cloned())
            }
            async fn set_setting_value(&self, key: &str, value: &str) -> CoreResult<()> {
                self.0.lock().unwrap().insert(key.into(), value.into());
                Ok(())
            }
        }

        struct Accounts;

        #[async_trait]
        impl AccountServiceTrait for Accounts {
            async fn create_account(&self, _: NewAccount) -> CoreResult<Account> {
                unimplemented!()
            }
            async fn update_account(&self, _: AccountUpdate) -> CoreResult<Account> {
                unimplemented!()
            }
            async fn delete_account(&self, _: &str) -> CoreResult<()> {
                unimplemented!()
            }
            fn get_account(&self, account_id: &str) -> CoreResult<Account> {
                Ok(Account {
                    id: account_id.into(),
                    ..Account::default()
                })
            }
            fn list_accounts(
                &self,
                _: Option<bool>,
                _: Option<bool>,
                _: Option<&[String]>,
            ) -> CoreResult<Vec<Account>> {
                unimplemented!()
            }
            fn get_all_accounts(&self) -> CoreResult<Vec<Account>> {
                unimplemented!()
            }
            fn get_active_accounts(&self) -> CoreResult<Vec<Account>> {
                unimplemented!()
            }
            fn get_accounts_by_ids(&self, _: &[String]) -> CoreResult<Vec<Account>> {
                unimplemented!()
            }
            fn get_non_archived_accounts(&self) -> CoreResult<Vec<Account>> {
                unimplemented!()
            }
            fn get_active_non_archived_accounts(&self) -> CoreResult<Vec<Account>> {
                unimplemented!()
            }
            fn get_base_currency(&self) -> Option<String> {
                None
            }
        }

        /// Accepts every activity it is given.
        struct Importer;

        #[async_trait]
        impl BrokerSyncServiceTrait for Importer {
            async fn sync_connections(
                &self,
                _: Vec<BrokerConnection>,
            ) -> CoreResult<SyncConnectionsResponse> {
                unimplemented!()
            }
            async fn sync_accounts(
                &self,
                _: Vec<BrokerAccount>,
            ) -> CoreResult<SyncAccountsResponse> {
                unimplemented!()
            }
            fn get_synced_accounts(&self) -> CoreResult<Vec<Account>> {
                unimplemented!()
            }
            fn has_broker_imported_holdings_snapshot(&self, _: &str) -> CoreResult<bool> {
                unimplemented!()
            }
            fn get_platforms(&self) -> CoreResult<Vec<Platform>> {
                unimplemented!()
            }
            fn get_activity_sync_state(&self, _: &str) -> CoreResult<Option<BrokerSyncState>> {
                unimplemented!()
            }
            async fn mark_activity_sync_attempt(&self, _: String) -> CoreResult<()> {
                unimplemented!()
            }
            async fn upsert_account_activities(
                &self,
                _: String,
                _: Option<String>,
                activities: Vec<AccountUniversalActivity>,
            ) -> CoreResult<(usize, usize, Vec<String>, usize)> {
                Ok((activities.len(), 0, Vec::new(), 0))
            }
            async fn finalize_activity_sync_success(
                &self,
                _: String,
                _: String,
                _: Option<String>,
            ) -> CoreResult<()> {
                unimplemented!()
            }
            async fn finalize_activity_sync_failure(
                &self,
                _: String,
                _: String,
                _: Option<String>,
            ) -> CoreResult<()> {
                unimplemented!()
            }
            async fn finalize_activity_sync_needs_review(
                &self,
                _: String,
                _: String,
                _: Option<String>,
            ) -> CoreResult<()> {
                unimplemented!()
            }
            fn get_all_sync_states(&self) -> CoreResult<Vec<BrokerSyncState>> {
                unimplemented!()
            }
            fn get_import_runs(
                &self,
                _: Option<&str>,
                _: i64,
                _: i64,
            ) -> CoreResult<Vec<ImportRun>> {
                unimplemented!()
            }
            async fn create_import_run(&self, _: &str, _: ImportRunMode) -> CoreResult<ImportRun> {
                unimplemented!()
            }
            async fn finalize_import_run(
                &self,
                _: &str,
                _: ImportRunSummary,
                _: ImportRunStatus,
                _: Option<String>,
            ) -> CoreResult<()> {
                unimplemented!()
            }
            async fn save_broker_holdings(
                &self,
                _: String,
                _: Vec<HoldingsBalance>,
                _: Vec<HoldingsPosition>,
                _: Vec<HoldingsOptionPosition>,
            ) -> CoreResult<(HoldingsDiff, usize, Vec<String>)> {
                unimplemented!()
            }
        }

        type Hook = Box<dyn Fn(usize) + Send>;

        /// A local Flex service: answers request `n` with body `n` (empty once they
        /// run out) after calling `hook(n)`, and counts every request.
        async fn serve(
            make_bodies: impl FnOnce(&str) -> Vec<String>,
            hook: Hook,
        ) -> (FlexEndpoint, Arc<Mutex<usize>>) {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let base = format!("http://{}", listener.local_addr().unwrap());
            let bodies = make_bodies(&base);
            let count = Arc::new(Mutex::new(0));
            let counted = count.clone();
            tokio::spawn(async move {
                loop {
                    let (mut socket, _) = listener.accept().await.unwrap();
                    let mut buffer = vec![0u8; 8192];
                    let _ = socket.read(&mut buffer).await.unwrap();
                    let index = {
                        let mut count = counted.lock().unwrap();
                        *count += 1;
                        *count - 1
                    };
                    hook(index);
                    let body = bodies.get(index).cloned().unwrap_or_default();
                    let response = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    socket.write_all(response.as_bytes()).await.unwrap();
                }
            });
            (FlexEndpoint::local(&base), count)
        }

        fn accepted(base: &str) -> String {
            format!(
                "<FlexStatementResponse><Status>Success</Status><ReferenceCode>REF1</ReferenceCode><Url>{base}/GetStatement</Url></FlexStatementResponse>"
            )
        }

        const STATEMENT: &str = r#"<FlexQueryResponse><FlexStatements count="1"><FlexStatement accountId="U1"><Trades><Trade symbol="AAPL" currency="USD" dateTime="20260115;100000" quantity="2" tradePrice="200" transactionID="2"/></Trades></FlexStatement></FlexStatements></FlexQueryResponse>"#;
        const TOKEN_EXPIRED: &str = "<FlexStatementResponse><Status>Fail</Status><ErrorCode>1012</ErrorCode><ErrorMessage>Token has expired.</ErrorMessage></FlexStatementResponse>";

        fn configured(auto_sync: bool) -> StoredConfig {
            StoredConfig {
                query_id: Some("42".into()),
                account_links: vec![link("U1", "local-1")],
                auto_sync,
                ..Default::default()
            }
        }

        fn service(
            endpoint: FlexEndpoint,
            settings: Arc<MemorySettings>,
            token: Option<&str>,
        ) -> IbkrFlexService {
            let secrets = Arc::new(MemorySecrets::default());
            if let Some(token) = token {
                secrets
                    .set_secret(IBKR_FLEX_TOKEN_SECRET_KEY, token)
                    .unwrap();
            }
            IbkrFlexService::new(secrets, settings, Arc::new(Accounts), Arc::new(Importer))
                .with_endpoint(endpoint)
        }

        #[tokio::test]
        async fn scheduled_sync_sends_nothing_unless_enabled_and_configured() {
            let (endpoint, requests) = serve(|_| Vec::new(), Box::new(|_| {})).await;
            let cases = [
                (configured(false), Some("token"), "disabled"),
                (configured(true), None, "no token"),
                (
                    StoredConfig {
                        query_id: None,
                        ..configured(true)
                    },
                    Some("token"),
                    "no query",
                ),
                (
                    StoredConfig {
                        account_links: Vec::new(),
                        ..configured(true)
                    },
                    Some("token"),
                    "no link",
                ),
            ];
            for (config, token, case) in cases {
                let settings = Arc::new(MemorySettings::default());
                settings.put(&config);
                let service = service(endpoint.clone(), settings.clone(), token);
                let outcome = service.run_scheduled_sync().await;
                assert!(
                    matches!(
                        outcome,
                        IbkrScheduledSync::Disabled | IbkrScheduledSync::NotConfigured
                    ),
                    "{case}: {outcome:?}"
                );
                assert_eq!(settings.config().last_sync, None, "{case}");
            }
            // Nothing stored at all: off by default.
            let settings = Arc::new(MemorySettings::default());
            let outcome = service(endpoint, settings, Some("token"))
                .run_scheduled_sync()
                .await;
            assert!(matches!(outcome, IbkrScheduledSync::Disabled));
            assert_eq!(*requests.lock().unwrap(), 0);
        }

        #[tokio::test]
        async fn a_running_sync_refuses_manual_and_skips_scheduled_syncs() {
            let (endpoint, requests) = serve(|_| Vec::new(), Box::new(|_| {})).await;
            let settings = Arc::new(MemorySettings::default());
            settings.put(&configured(true));
            let service = service(endpoint, settings, Some("token"));

            let guard = service.begin_sync().unwrap();
            assert!(matches!(
                service.sync().await,
                Err(IbkrFlexError::SyncInProgress)
            ));
            assert!(matches!(
                service.run_scheduled_sync().await,
                IbkrScheduledSync::AlreadyRunning
            ));
            assert_eq!(*requests.lock().unwrap(), 0);

            drop(guard);
            assert!(service.begin_sync().is_some());
        }

        #[tokio::test]
        async fn scheduled_sync_imports_and_keeps_edits_made_during_the_download() {
            let settings = Arc::new(MemorySettings::default());
            settings.put(&configured(true));
            let editor = settings.clone();
            // The user changes the Query ID while the statement is being generated.
            let (endpoint, requests) = serve(
                |base| vec![accepted(base), STATEMENT.into()],
                Box::new(move |index| {
                    if index == 1 {
                        let mut config = editor.config();
                        config.query_id = Some("77".into());
                        editor.put(&config);
                    }
                }),
            )
            .await;
            let service = service(endpoint, settings.clone(), Some("token"));

            let IbkrScheduledSync::Ran(Ok(result)) = service.run_scheduled_sync().await else {
                panic!("the scheduled sync should have run");
            };
            assert_eq!(result.accounts.len(), 1);
            assert_eq!(result.accounts[0].activities_upserted, 1);
            assert_eq!(*requests.lock().unwrap(), 2);

            let stored = settings.config();
            assert_eq!(stored.query_id.as_deref(), Some("77"));
            assert!(stored.auto_sync);
            assert_eq!(stored.last_sync, Some(result));
        }

        #[tokio::test]
        async fn a_failed_sync_records_its_code_without_reverting_edits() {
            let settings = Arc::new(MemorySettings::default());
            settings.put(&configured(false));
            let editor = settings.clone();
            let (endpoint, _) = serve(
                |_| vec![TOKEN_EXPIRED.into()],
                Box::new(move |_| {
                    let mut config = editor.config();
                    config.auto_sync = true;
                    config.account_links.push(link("U2", "local-2"));
                    editor.put(&config);
                }),
            )
            .await;
            let service = service(endpoint, settings.clone(), Some("token"));

            assert!(matches!(
                service.sync().await,
                Err(IbkrFlexError::TokenExpired)
            ));
            let stored = settings.config();
            assert!(stored.auto_sync);
            assert_eq!(stored.account_links.len(), 2);
            assert_eq!(
                stored.last_sync.and_then(|sync| sync.error).as_deref(),
                Some("IBKR_TOKEN_EXPIRED")
            );
            // The guard is released after a failure.
            assert!(service.begin_sync().is_some());
        }

        #[tokio::test]
        async fn update_config_stores_auto_sync() {
            let settings = Arc::new(MemorySettings::default());
            let service = service(FlexEndpoint::default(), settings.clone(), None);
            let status = service
                .update_config(IbkrFlexConfigUpdate {
                    query_id: Some("42".into()),
                    auto_sync: true,
                    ..Default::default()
                })
                .await
                .unwrap();
            assert!(status.auto_sync);
            assert!(settings.config().auto_sync);
        }
    }

    #[test]
    fn auto_sync_defaults_to_off_for_older_configs_and_updates() {
        let config: StoredConfig = serde_json::from_str(
            r#"{"queryId":"1","startDate":null,"accountLinks":[],"lastSync":null}"#,
        )
        .unwrap();
        assert!(!config.auto_sync);
        let update: IbkrFlexConfigUpdate =
            serde_json::from_str(r#"{"queryId":"1","startDate":null,"accountLinks":[]}"#).unwrap();
        assert!(!update.auto_sync);
        let status = serde_json::to_value(IbkrFlexStatus {
            has_token: false,
            query_id: None,
            start_date: None,
            account_links: Vec::new(),
            last_sync: None,
            auto_sync: true,
        })
        .unwrap();
        assert_eq!(status["autoSync"], true);
    }
}
