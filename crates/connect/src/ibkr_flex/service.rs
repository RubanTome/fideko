//! Configuration and on-demand sync of IBKR Flex statements into local accounts.
//!
//! The Flex token lives only in the platform `SecretStore`; the rest of the
//! configuration (Query ID, start date, account links, last result) is a local,
//! non-synced app setting. Activities are written through the same local
//! `BrokerSyncServiceTrait::upsert_account_activities` path as other broker
//! imports, so asset creation, deduplication and user-edit protection are shared.
//! Linked accounts keep no provider identifiers, so Wealthfolio Connect never
//! treats them as its own.

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use wealthfolio_core::accounts::AccountServiceTrait;
use wealthfolio_core::secrets::SecretStore;
use wealthfolio_core::settings::SettingsServiceTrait;

use super::client::FlexClient;
use super::error::{IbkrFlexError, Result};
use super::mapping::{map_cash_transaction, map_trade, record_date, MappedRecord};
use super::parser::{FlexRecord, FlexStatement};
use crate::broker::{AccountUniversalActivity, BrokerSyncServiceTrait};

/// Secret-store key of the Flex Web Service token.
pub const IBKR_FLEX_TOKEN_SECRET_KEY: &str = "ibkr_flex_token";
/// App-setting key of the non-secret IBKR Flex configuration.
pub const IBKR_FLEX_CONFIG_SETTING_KEY: &str = "ibkr_flex_config";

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
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IbkrFlexConnectionTest {
    pub ibkr_account_ids: Vec<String>,
    pub from_date: Option<String>,
    pub to_date: Option<String>,
}

pub struct IbkrFlexService {
    secret_store: Arc<dyn SecretStore>,
    settings_service: Arc<dyn SettingsServiceTrait>,
    account_service: Arc<dyn AccountServiceTrait>,
    sync_service: Arc<dyn BrokerSyncServiceTrait>,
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
        }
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
        FlexClient::new()?.fetch_statements(&token, &query_id).await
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
        let mut config = self.load_config()?;
        if config.account_links.is_empty() {
            return Err(IbkrFlexError::NoLinkedAccount);
        }

        let statements = match self.fetch(&config).await {
            Ok(statements) => statements,
            Err(error) => {
                config.last_sync = Some(IbkrFlexSyncResult {
                    synced_at: Utc::now(),
                    accounts: Vec::new(),
                    unlinked_ibkr_account_ids: Vec::new(),
                    error: Some(error.code()),
                });
                self.save_config(&config).await?;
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
        config.last_sync = Some(result.clone());
        self.save_config(&config).await?;
        Ok(result)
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
}
