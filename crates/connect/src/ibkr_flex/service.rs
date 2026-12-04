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
//!
//! History longer than IBKR's 365-day limit is fetched in consecutive `fd`/`td`
//! windows; later syncs start a few days before the last synced date. After the
//! import, each account is reconciled against the statement's Cash Report and
//! Open Positions.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Days, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use wealthfolio_core::accounts::AccountServiceTrait;
use wealthfolio_core::secrets::SecretStore;
use wealthfolio_core::settings::SettingsServiceTrait;

use super::client::{FlexClient, FlexEndpoint, FlexPeriod, MAX_PERIOD_DAYS};
use super::error::{IbkrFlexError, Result};
use super::ledger::{position_key, AccountBook, CancelledTrade, IbkrLedger};
use super::mapping::{
    decimal, is_trade_cancellation, map_cash_transaction, map_corporate_action, map_trade,
    map_transaction_tax, map_transfer, parse_flex_datetime, record_date, tax_trade_id,
    MappedRecord,
};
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
/// Days an incremental sync re-reads before the last synced date, for records IBKR
/// books late; identifiers already prevent duplicates.
const INCREMENTAL_OVERLAP_DAYS: u64 = 7;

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
    /// Previously imported activities removed because IBKR cancelled their trade.
    #[serde(default)]
    pub activities_removed: usize,
    /// Public error code when this account's import failed.
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IbkrReconciliationStatus {
    Matched,
    Mismatched,
    /// A section was missing from the statement, or Wealthfolio's figures could not be read.
    Unverified,
}

/// One currency's ending cash, in decimal strings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IbkrCashReconciliation {
    pub currency: String,
    pub ibkr: String,
    pub wealthfolio: String,
    /// Wealthfolio minus IBKR.
    pub difference: String,
}

/// One position whose quantity differs, in decimal strings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IbkrPositionReconciliation {
    pub symbol: String,
    pub ibkr: String,
    pub wealthfolio: String,
    /// Wealthfolio minus IBKR.
    pub difference: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IbkrReconciliation {
    pub ibkr_account_id: String,
    pub status: IbkrReconciliationStatus,
    /// Every currency either side holds.
    pub cash: Vec<IbkrCashReconciliation>,
    /// Only the positions that differ.
    pub positions: Vec<IbkrPositionReconciliation>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IbkrFlexSyncResult {
    pub synced_at: DateTime<Utc>,
    pub accounts: Vec<IbkrAccountSyncResult>,
    /// IBKR accounts in the statement that are not linked to a local account.
    pub unlinked_ibkr_account_ids: Vec<String>,
    pub error: Option<String>,
    /// One entry per imported linked account; absent in results stored before it existed.
    #[serde(default)]
    pub reconciliation: Vec<IbkrReconciliation>,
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
    /// Last day fully imported; the next sync starts a few days before it.
    /// Cleared when the start date changes.
    #[serde(default)]
    synced_through: Option<NaiveDate>,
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
    ledger: Arc<dyn IbkrLedger>,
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
    /// Trades IBKR cancelled, to remove if an earlier sync imported them.
    cancelled: Vec<CancelledTrade>,
    cash_report: Option<Vec<FlexRecord>>,
    open_positions: Option<Vec<FlexRecord>>,
}

/// The activity IDs a trade's records may have been imported under.
fn trade_activity_ids(account_id: &str, source_id: &str) -> Vec<String> {
    let id = format!("ibkr-{account_id}-{source_id}");
    ["out", "in", "commission", "tax"]
        .iter()
        .map(|suffix| format!("{id}-{suffix}"))
        .chain([id.clone()])
        .collect()
}

fn map_statement(
    statement: &FlexStatement,
    link: &IbkrAccountLink,
    start_date: Option<NaiveDate>,
) -> AccountBatch {
    let account_id = statement.account_id.as_str();
    let mut batch = AccountBatch {
        result: IbkrAccountSyncResult {
            ibkr_account_id: link.ibkr_account_id.clone(),
            account_id: link.account_id.clone(),
            ..Default::default()
        },
        cash_report: statement.cash_report.clone(),
        open_positions: statement.open_positions.clone(),
        ..Default::default()
    };
    let mut skipped: BTreeMap<String, usize> = BTreeMap::new();
    let mut before_start = 0;
    let mut in_range = |record: &FlexRecord| match (start_date, record_date(record)) {
        (Some(start), Some(date)) if date < start => {
            before_start += 1;
            false
        }
        _ => true,
    };
    fn push(
        mapped: MappedRecord,
        activities: &mut Vec<AccountUniversalActivity>,
        skipped: &mut BTreeMap<String, usize>,
    ) {
        match mapped {
            MappedRecord::Activity(activity) => activities.push(*activity),
            MappedRecord::Skipped(label) => *skipped.entry(label).or_default() += 1,
        }
    }

    // Cancellations: the cancelled trade is dropped here, and removed later if an
    // earlier sync imported it.
    let cancellations: Vec<&FlexRecord> = statement
        .trades
        .iter()
        .filter(|record| is_trade_cancellation(record))
        .collect();
    let cancelled_trade_ids: HashSet<&str> = cancellations
        .iter()
        .filter_map(|record| record.get("origTradeID"))
        .collect();
    let cancelled_transaction_ids: HashSet<&str> = cancellations
        .iter()
        .filter_map(|record| record.get("origTransactionID"))
        .collect();
    let is_cancelled = |record: &FlexRecord| {
        !is_trade_cancellation(record)
            && (record
                .get("tradeID")
                .is_some_and(|id| cancelled_trade_ids.contains(id))
                || record
                    .get("transactionID")
                    .is_some_and(|id| cancelled_transaction_ids.contains(id)))
    };
    for cancellation in &cancellations {
        let trade_id = cancellation.get("origTradeID");
        let mut activity_ids: Vec<String> = cancellation
            .get("origTransactionID")
            .map(|id| trade_activity_ids(account_id, id))
            .unwrap_or_default();
        for original in statement.trades.iter().filter(|record| {
            !is_trade_cancellation(record)
                && trade_id.is_some()
                && record.get("tradeID") == trade_id
        }) {
            if let Some(source_id) = original.get("transactionID").or(original.get("tradeID")) {
                activity_ids.extend(trade_activity_ids(account_id, source_id));
            }
        }
        if trade_id.is_some() || !activity_ids.is_empty() {
            batch.cancelled.push(CancelledTrade {
                activity_ids,
                trade_id: trade_id.map(str::to_string),
            });
        }
    }

    for record in &statement.trades {
        if is_cancelled(record) {
            *skipped.entry("Cancelled trade".into()).or_default() += 1;
            continue;
        }
        if !in_range(record) {
            continue;
        }
        for mapped in map_trade(record, account_id) {
            push(mapped, &mut batch.activities, &mut skipped);
        }
    }
    for record in &statement.cash_transactions {
        if in_range(record) {
            push(
                map_cash_transaction(record, account_id),
                &mut batch.activities,
                &mut skipped,
            );
        }
    }

    // Transaction Fees: a trade's `taxes` already counts them. A tax names its
    // trade by ID, but some (the French daily tax) carry an ID no trade has: those
    // are matched by instrument and day. Only a matching trade with `taxes` set
    // makes the row a double count; overlapping windows keep a tax's trade in the
    // same statement.
    for record in &statement.transaction_taxes {
        let trade_id = tax_trade_id(record);
        let by_id = trade_id.and_then(|id| {
            statement.trades.iter().find(|trade| {
                trade.get("tradeID") == Some(id) || trade.get("transactionID") == Some(id)
            })
        });
        let instrument = |trade: &FlexRecord| match (record.get("conid"), trade.get("conid")) {
            (Some(tax), Some(trade)) => tax == trade,
            _ => record.get("symbol").is_some() && record.get("symbol") == trade.get("symbol"),
        };
        let day = record_date(record);
        let already_taxed =
            |trade: &&FlexRecord| decimal(trade, "taxes").is_some_and(|taxes| !taxes.is_zero());
        let counted = match by_id {
            Some(trade) => already_taxed(&trade),
            None => statement.trades.iter().any(|trade| {
                instrument(trade)
                    && day.is_some()
                    && record_date(trade) == day
                    && already_taxed(&trade)
            }),
        };
        if counted {
            continue;
        }
        if in_range(record) {
            push(
                map_transaction_tax(record, account_id),
                &mut batch.activities,
                &mut skipped,
            );
        }
    }

    // Corporate actions, one action (all its rows) at a time.
    let mut actions: Vec<(String, Vec<&FlexRecord>)> = Vec::new();
    for (index, record) in statement.corporate_actions.iter().enumerate() {
        let key = record
            .get("actionID")
            .or(record.get("transactionID"))
            .map(str::to_string)
            .unwrap_or_else(|| format!("row{index}"));
        match actions.iter_mut().find(|(existing, _)| *existing == key) {
            Some((_, rows)) => rows.push(record),
            None => actions.push((key, vec![record])),
        }
    }
    for (key, rows) in &actions {
        if !rows.first().is_some_and(|first| in_range(first)) {
            continue;
        }
        for mapped in map_corporate_action(rows, account_id, key) {
            push(mapped, &mut batch.activities, &mut skipped);
        }
    }

    for record in &statement.transfers {
        if in_range(record) {
            push(
                map_transfer(record, account_id),
                &mut batch.activities,
                &mut skipped,
            );
        }
    }

    batch.result.before_start_date = before_start;
    batch.result.skipped = skipped
        .into_iter()
        .map(|(label, count)| IbkrSkippedRecords { label, count })
        .collect();
    batch
}

/// One statement per account: the windows of a long history are concatenated, and
/// the reconciliation sections come from the latest window.
fn merge_statements(statements: Vec<FlexStatement>) -> Vec<FlexStatement> {
    let mut merged: Vec<FlexStatement> = Vec::new();
    for statement in statements {
        let key = statement.account_id.trim().to_ascii_uppercase();
        let Some(existing) = merged
            .iter_mut()
            .find(|existing| existing.account_id.trim().eq_ignore_ascii_case(&key))
        else {
            merged.push(statement);
            continue;
        };
        existing.from_date = match (existing.from_date.take(), statement.from_date) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        let later = match (&existing.to_date, &statement.to_date) {
            (Some(a), Some(b)) => b >= a,
            _ => true,
        };
        if later {
            existing.to_date = statement.to_date.or(existing.to_date.take());
            if statement.cash_report.is_some() {
                existing.cash_report = statement.cash_report;
            }
            if statement.open_positions.is_some() {
                existing.open_positions = statement.open_positions;
            }
        }
        existing.trades.extend(statement.trades);
        existing
            .cash_transactions
            .extend(statement.cash_transactions);
        existing
            .corporate_actions
            .extend(statement.corporate_actions);
        existing.transfers.extend(statement.transfers);
        existing
            .transaction_taxes
            .extend(statement.transaction_taxes);
    }
    merged
}

/// The last day a Flex statement can cover: the day before `today`.
fn last_statement_day(today: NaiveDate) -> NaiveDate {
    today.pred_opt().unwrap_or(today)
}

/// The `fd`/`td` windows of one sync, oldest first, each at most `MAX_PERIOD_DAYS`
/// long. `[None]` (the query's own period) when there is neither a start date nor
/// an earlier sync to start from.
fn plan_windows(
    start_date: Option<NaiveDate>,
    synced_through: Option<NaiveDate>,
    today: NaiveDate,
) -> Vec<Option<FlexPeriod>> {
    let resume =
        synced_through.and_then(|day| day.checked_sub_days(Days::new(INCREMENTAL_OVERLAP_DAYS)));
    let from = match (start_date, resume) {
        (Some(start), Some(resume)) => Some(start.max(resume)),
        (start, resume) => start.or(resume),
    };
    let Some(mut from) = from.map(|from| from.min(today)) else {
        return vec![None];
    };
    let mut windows = Vec::new();
    loop {
        let to = from
            .checked_add_days(Days::new(MAX_PERIOD_DAYS - 1))
            .map_or(today, |end| end.min(today));
        windows.push(Some(FlexPeriod { from, to }));
        match to.checked_add_days(Days::new(1)) {
            Some(next) if to < today => from = next,
            _ => return windows,
        }
    }
}

fn decimal_text(value: Decimal) -> String {
    value.normalize().to_string()
}

/// Compare the statement's Cash Report and Open Positions with Wealthfolio's figures.
/// Cash is compared to the cent, quantities to 1e-6.
fn reconcile(
    ibkr_account_id: &str,
    cash_report: Option<&[FlexRecord]>,
    open_positions: Option<&[FlexRecord]>,
    book: Option<&AccountBook>,
) -> IbkrReconciliation {
    let mut reconciliation = IbkrReconciliation {
        ibkr_account_id: ibkr_account_id.to_string(),
        status: IbkrReconciliationStatus::Unverified,
        cash: Vec::new(),
        positions: Vec::new(),
    };
    let Some(book) = book else {
        return reconciliation;
    };
    let mut differs = false;

    if let Some(rows) = cash_report {
        // One row per currency; the per-currency total (`Currency`) wins over
        // any other level IBKR may add. `BASE_SUMMARY` is not a currency.
        let mut ibkr: BTreeMap<String, (bool, Decimal)> = BTreeMap::new();
        for row in rows {
            let (Some(currency), Some(ending)) = (row.get("currency"), decimal(row, "endingCash"))
            else {
                continue;
            };
            if currency.len() != 3 || !currency.chars().all(|c| c.is_ascii_alphabetic()) {
                continue;
            }
            let is_total = row
                .get("levelOfDetail")
                .is_none_or(|level| level.eq_ignore_ascii_case("Currency"));
            let entry = ibkr
                .entry(currency.to_ascii_uppercase())
                .or_insert((is_total, ending));
            if is_total && !entry.0 {
                *entry = (true, ending);
            }
        }
        let currencies: BTreeSet<&String> = ibkr.keys().chain(book.cash.keys()).collect();
        for currency in currencies {
            let theirs = ibkr
                .get(currency)
                .map(|(_, amount)| *amount)
                .unwrap_or_default()
                .round_dp(2);
            let ours = book
                .cash
                .get(currency)
                .copied()
                .unwrap_or_default()
                .round_dp(2);
            if theirs.is_zero() && ours.is_zero() {
                continue;
            }
            let difference = ours - theirs;
            differs |= !difference.is_zero();
            reconciliation.cash.push(IbkrCashReconciliation {
                currency: currency.clone(),
                ibkr: decimal_text(theirs),
                wealthfolio: decimal_text(ours),
                difference: decimal_text(difference),
            });
        }
    }

    if let Some(rows) = open_positions {
        let mut ibkr: BTreeMap<String, Decimal> = BTreeMap::new();
        for row in rows {
            let lot = row
                .get("levelOfDetail")
                .is_some_and(|level| level.eq_ignore_ascii_case("LOT"));
            let cash = row
                .get("assetCategory")
                .is_some_and(|category| category.eq_ignore_ascii_case("CASH"));
            if lot || cash {
                continue;
            }
            if let (Some(symbol), Some(quantity)) = (row.get("symbol"), decimal(row, "position")) {
                *ibkr.entry(position_key(symbol)).or_default() += quantity;
            }
        }
        let symbols: BTreeSet<&String> = ibkr.keys().chain(book.positions.keys()).collect();
        for symbol in symbols {
            let theirs = ibkr.get(symbol).copied().unwrap_or_default().round_dp(6);
            let ours = book
                .positions
                .get(symbol)
                .copied()
                .unwrap_or_default()
                .round_dp(6);
            if theirs != ours {
                reconciliation.positions.push(IbkrPositionReconciliation {
                    symbol: symbol.clone(),
                    ibkr: decimal_text(theirs),
                    wealthfolio: decimal_text(ours),
                    difference: decimal_text(ours - theirs),
                });
            }
        }
        differs |= !reconciliation.positions.is_empty();
    }

    reconciliation.status = if cash_report.is_none() || open_positions.is_none() {
        IbkrReconciliationStatus::Unverified
    } else if differs {
        IbkrReconciliationStatus::Mismatched
    } else {
        IbkrReconciliationStatus::Matched
    };
    reconciliation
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
        ledger: Arc<dyn IbkrLedger>,
    ) -> Self {
        Self {
            secret_store,
            settings_service,
            account_service,
            sync_service,
            ledger,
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
        if config.start_date != update.start_date {
            // A new start date means a new history to fetch.
            config.synced_through = None;
        }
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

    /// Download the statements of `windows` in order, through one rate-limited client.
    async fn fetch(
        &self,
        config: &StoredConfig,
        windows: &[Option<FlexPeriod>],
    ) -> Result<Vec<FlexStatement>> {
        let (token, query_id) = self.credentials(config)?;
        let client = FlexClient::new(self.endpoint.clone())?;
        let mut statements = Vec::new();
        for window in windows {
            statements.extend(client.fetch_statements(&token, &query_id, *window).await?);
        }
        Ok(statements)
    }

    /// Download the statement once to check the token and list its accounts. Writes nothing.
    pub async fn test_connection(&self) -> Result<IbkrFlexConnectionTest> {
        let config = self.load_config()?;
        let statements = self.fetch(&config, &[None]).await?;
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

        // IBKR builds Flex statements after the close: today is not available yet.
        let today = last_statement_day(Utc::now().date_naive());
        let windows = plan_windows(config.start_date, config.synced_through, today);
        let statements = match self.fetch(&config, &windows).await {
            Ok(statements) => merge_statements(statements),
            Err(error) => {
                self.record_last_sync(
                    IbkrFlexSyncResult {
                        synced_at: Utc::now(),
                        accounts: Vec::new(),
                        unlinked_ibkr_account_ids: Vec::new(),
                        error: Some(error.code()),
                        reconciliation: Vec::new(),
                    },
                    None,
                )
                .await?;
                return Err(error);
            }
        };
        // The day the downloaded history reaches.
        let reached = if windows.iter().any(Option::is_some) {
            Some(today)
        } else {
            statements
                .iter()
                .filter_map(|statement| statement.to_date.as_deref())
                .filter_map(parse_flex_datetime)
                .map(|datetime| datetime.date())
                .max()
        };

        let (batches, unlinked_ibkr_account_ids) =
            plan_batches(&statements, &config.account_links, config.start_date);
        let mut accounts = Vec::with_capacity(batches.len());
        let mut reconciliation = Vec::with_capacity(batches.len());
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
            if result.error.is_none() && !batch.cancelled.is_empty() {
                match self
                    .ledger
                    .remove_cancelled_trades(&result.account_id, &batch.cancelled)
                    .await
                {
                    Ok(removed) => {
                        result.activities_removed = removed.removed;
                        if removed.kept_user_modified > 0 {
                            result.skipped.push(IbkrSkippedRecords {
                                label: "Cancelled trade kept because it was edited".into(),
                                count: removed.kept_user_modified,
                            });
                        }
                    }
                    Err(error) => {
                        log::warn!("IBKR Flex could not remove cancelled trades for one account");
                        result.error = Some(error.public_error().error_code);
                    }
                }
            }

            let book = if result.error.is_none() {
                match self.ledger.account_book(&result.account_id).await {
                    Ok(book) => Some(book),
                    Err(_) => {
                        log::warn!("IBKR Flex could not read one account's balances to reconcile");
                        None
                    }
                }
            } else {
                None
            };
            let checked = reconcile(
                &result.ibkr_account_id,
                batch.cash_report.as_deref(),
                batch.open_positions.as_deref(),
                book.as_ref(),
            );
            if checked.status == IbkrReconciliationStatus::Mismatched {
                log::info!("IBKR Flex reconciliation found differences for one account");
            }
            reconciliation.push(checked);
            accounts.push(result);
        }

        let complete = accounts.iter().all(|account| account.error.is_none());
        let result = IbkrFlexSyncResult {
            synced_at: Utc::now(),
            accounts,
            unlinked_ibkr_account_ids,
            error: None,
            reconciliation,
        };
        let synced_through = reached.filter(|_| complete);
        self.record_last_sync(
            result.clone(),
            synced_through.map(|day| (config.start_date, day)),
        )
        .await?;
        Ok(result)
    }

    /// Store a sync result over the configuration as it is *now*: the download can
    /// take minutes, and edits saved meanwhile must survive. The synced day is kept
    /// only if the start date it was fetched from is still the configured one.
    async fn record_last_sync(
        &self,
        result: IbkrFlexSyncResult,
        synced_through: Option<(Option<NaiveDate>, NaiveDate)>,
    ) -> Result<()> {
        let mut config = self.load_config()?;
        config.last_sync = Some(result);
        if let Some((start_date, day)) = synced_through {
            if config.start_date == start_date {
                config.synced_through = Some(day);
            }
        }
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
                    ("currency", "USD"),
                    ("dateTime", "20260116;100000"),
                    ("quantity", "100"),
                    ("tradePrice", "1.1"),
                    ("transactionID", "3"),
                ]),
                FlexRecord::from_pairs([
                    ("assetCategory", "FUT"),
                    ("symbol", "ESH6"),
                    ("dateTime", "20260117;100000"),
                    ("quantity", "1"),
                    ("transactionID", "5"),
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
        assert_eq!(
            ids,
            vec!["ibkr-U1-2", "ibkr-U1-3-out", "ibkr-U1-3-in", "ibkr-U1-4"]
        );
        assert_eq!(
            batch.result.skipped,
            vec![IbkrSkippedRecords {
                label: "Trade (FUT)".into(),
                count: 1
            }]
        );
    }

    #[test]
    fn without_start_date_everything_is_imported() {
        let (batches, _) = plan_batches(&[statement("U1")], &[link("U1", "a")], None);
        assert_eq!(batches[0].activities.len(), 5);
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

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn long_histories_are_split_into_windows_of_at_most_365_days() {
        let today = day(2026, 12, 4);
        let windows: Vec<FlexPeriod> = plan_windows(Some(day(2023, 1, 1)), None, today)
            .into_iter()
            .map(Option::unwrap)
            .collect();
        assert_eq!(windows.len(), 4);
        assert_eq!(windows[0].from, day(2023, 1, 1));
        assert_eq!(windows.last().unwrap().to, today);
        for window in &windows {
            assert!((window.to - window.from).num_days() < MAX_PERIOD_DAYS as i64);
        }
        for pair in windows.windows(2) {
            assert_eq!(pair[0].to.succ_opt(), Some(pair[1].from));
        }

        // Incremental: a week before the last synced day, never before the start date.
        assert_eq!(
            plan_windows(Some(day(2023, 1, 1)), Some(day(2026, 12, 1)), today),
            vec![Some(FlexPeriod {
                from: day(2026, 11, 24),
                to: today
            })]
        );
        assert_eq!(
            plan_windows(Some(day(2026, 11, 30)), Some(day(2026, 12, 1)), today)[0]
                .unwrap()
                .from,
            day(2026, 11, 30)
        );
        // Nothing to start from: the query's own period.
        assert_eq!(plan_windows(None, None, today), vec![None]);
    }

    fn trade(pairs: &[(&'static str, &'static str)]) -> FlexRecord {
        let base = [
            ("symbol", "AAPL"),
            ("currency", "USD"),
            ("dateTime", "20260115;100000"),
            ("tradePrice", "200"),
        ];
        FlexRecord::from_pairs(base.into_iter().chain(pairs.iter().copied()))
    }

    #[test]
    fn a_cancelled_trade_in_the_statement_is_not_imported() {
        let statement = FlexStatement {
            account_id: "U1".into(),
            trades: vec![
                trade(&[
                    ("quantity", "5"),
                    ("buySell", "BUY"),
                    ("tradeID", "70"),
                    ("transactionID", "71"),
                ]),
                trade(&[
                    ("quantity", "-5"),
                    ("buySell", "BUY (Ca.)"),
                    ("tradeID", "72"),
                    ("transactionID", "73"),
                    ("origTradeID", "70"),
                ]),
                trade(&[("quantity", "4"), ("buySell", "BUY"), ("tradeID", "74")]),
            ],
            ..Default::default()
        };
        let batch = map_statement(&statement, &link("U1", "a"), None);
        let ids: Vec<_> = batch
            .activities
            .iter()
            .filter_map(|activity| activity.id.as_deref())
            .collect();
        assert_eq!(ids, vec!["ibkr-U1-74"]);
        assert_eq!(batch.cancelled.len(), 1);
        assert_eq!(batch.cancelled[0].trade_id.as_deref(), Some("70"));
        assert!(batch.cancelled[0]
            .activity_ids
            .contains(&"ibkr-U1-71".to_string()));
        let labels: Vec<_> = batch
            .result
            .skipped
            .iter()
            .map(|s| (s.label.as_str(), s.count))
            .collect();
        assert_eq!(
            labels,
            vec![("Cancelled trade", 1), ("Trade cancellation", 1)]
        );
    }

    #[test]
    fn transaction_fees_already_in_a_trade_are_not_counted_twice() {
        let tax = |trade_id: &'static str, amount: &'static str| {
            FlexRecord::from_pairs([
                ("currency", "EUR"),
                ("date", "20260115"),
                ("taxDescription", "FTT"),
                ("taxAmount", amount),
                ("tradeID", trade_id),
            ])
        };
        let statement = FlexStatement {
            account_id: "U1".into(),
            trades: vec![
                trade(&[("quantity", "1"), ("tradeID", "1"), ("taxes", "-0.6")]),
                trade(&[("quantity", "1"), ("tradeID", "2"), ("taxes", "0")]),
            ],
            transaction_taxes: vec![
                tax("1", "-0.6"),
                tax("2", "-0.25"),
                // No trade has this ID: a tax of its own.
                tax("99", "-1"),
                // Unknown ID, but same instrument and day as the taxed trade 1.
                FlexRecord::from_pairs([
                    ("currency", "EUR"),
                    ("symbol", "AAPL"),
                    ("date", "20260115"),
                    ("taxDescription", "FTT"),
                    ("taxAmount", "-0.6"),
                    ("tradeId", "0"),
                ]),
                FlexRecord::from_pairs([
                    ("currency", "EUR"),
                    ("date", "20260116"),
                    ("taxAmount", "-0.1"),
                    ("transactionID", "555"),
                ]),
            ],
            ..Default::default()
        };
        let batch = map_statement(&statement, &link("U1", "a"), None);
        let taxes: Vec<_> = batch
            .activities
            .iter()
            .filter(|activity| activity.activity_type.as_deref() == Some("TAX"))
            .map(|activity| (activity.id.as_deref().unwrap(), activity.amount))
            .collect();
        assert_eq!(
            taxes,
            vec![
                ("ibkr-U1-2-FTT", Some(0.25)),
                ("ibkr-U1-99-FTT", Some(1.0)),
                ("ibkr-U1-555", Some(0.1))
            ]
        );
        // The trade with taxes carries them as its fee.
        assert_eq!(batch.activities[0].fee, Some(0.6));
        assert!(batch.result.skipped.is_empty());
    }

    #[test]
    fn reconciliation_is_unverified_without_its_sections() {
        let book = AccountBook::default();
        let cash = vec![FlexRecord::from_pairs([
            ("currency", "EUR"),
            ("endingCash", "0"),
        ])];
        assert_eq!(
            reconcile("U1", Some(&cash), None, Some(&book)).status,
            IbkrReconciliationStatus::Unverified
        );
        assert_eq!(
            reconcile("U1", None, Some(&[]), Some(&book)).status,
            IbkrReconciliationStatus::Unverified
        );
        assert_eq!(
            reconcile("U1", Some(&cash), Some(&[]), None).status,
            IbkrReconciliationStatus::Unverified
        );
        assert_eq!(
            reconcile("U1", Some(&cash), Some(&[]), Some(&book)).status,
            IbkrReconciliationStatus::Matched
        );
    }

    #[test]
    fn reconciliation_compares_cash_to_the_cent_without_float_errors() {
        // 0.1 + 0.2 in binary floating point is not 0.3; in decimals it is.
        let book = AccountBook {
            cash: [(
                "USD".to_string(),
                Decimal::new(1, 1) + Decimal::new(2, 1) + Decimal::new(1000, 0),
            )]
            .into_iter()
            .collect(),
            positions: [("AAPL260116C00200000".to_string(), Decimal::from(-1))]
                .into_iter()
                .collect(),
        };
        let cash = vec![FlexRecord::from_pairs([
            ("currency", "USD"),
            ("levelOfDetail", "Currency"),
            ("endingCash", "1,000.30"),
        ])];
        let positions = vec![FlexRecord::from_pairs([
            ("assetCategory", "OPT"),
            ("symbol", "AAPL  260116C00200000"),
            ("position", "-1"),
        ])];
        let reconciliation = reconcile("U1", Some(&cash), Some(&positions), Some(&book));
        assert_eq!(reconciliation.status, IbkrReconciliationStatus::Matched);
        assert_eq!(reconciliation.cash[0].difference, "0");
        assert!(reconciliation.positions.is_empty());
    }

    #[test]
    fn older_sync_results_read_without_reconciliation() {
        let result: IbkrFlexSyncResult = serde_json::from_str(
            r#"{"syncedAt":"2026-11-28T10:00:00Z","accounts":[{"ibkrAccountId":"U1","accountId":"a","activitiesUpserted":1,"assetsCreated":0,"needsReview":0,"beforeStartDate":0,"skipped":[],"error":null}],"unlinkedIbkrAccountIds":[],"error":null}"#,
        )
        .unwrap();
        assert!(result.reconciliation.is_empty());
        assert_eq!(result.accounts[0].activities_removed, 0);
        let json = serde_json::to_value(reconcile("U1", None, None, None)).unwrap();
        assert_eq!(json["status"], "unverified");
        assert_eq!(json["ibkrAccountId"], "U1");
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
        use crate::ibkr_flex::ledger::RemovedTrades;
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

        /// Records the cancellations it is asked to remove; reports `book` as
        /// Wealthfolio's figures.
        #[derive(Default)]
        struct FakeLedger {
            cancelled: Mutex<Vec<CancelledTrade>>,
            book: AccountBook,
        }

        #[async_trait]
        impl IbkrLedger for FakeLedger {
            async fn remove_cancelled_trades(
                &self,
                _: &str,
                cancelled: &[CancelledTrade],
            ) -> CoreResult<RemovedTrades> {
                self.cancelled.lock().unwrap().extend_from_slice(cancelled);
                Ok(RemovedTrades {
                    removed: cancelled.len(),
                    kept_user_modified: 0,
                })
            }
            async fn account_book(&self, _: &str) -> CoreResult<AccountBook> {
                Ok(self.book.clone())
            }
        }

        fn service(
            endpoint: FlexEndpoint,
            settings: Arc<MemorySettings>,
            token: Option<&str>,
        ) -> IbkrFlexService {
            service_with(endpoint, settings, token, Arc::new(FakeLedger::default()))
        }

        fn service_with(
            endpoint: FlexEndpoint,
            settings: Arc<MemorySettings>,
            token: Option<&str>,
            ledger: Arc<FakeLedger>,
        ) -> IbkrFlexService {
            let secrets = Arc::new(MemorySecrets::default());
            if let Some(token) = token {
                secrets
                    .set_secret(IBKR_FLEX_TOKEN_SECRET_KEY, token)
                    .unwrap();
            }
            IbkrFlexService::new(
                secrets,
                settings,
                Arc::new(Accounts),
                Arc::new(Importer),
                ledger,
            )
            .with_endpoint(endpoint)
        }

        /// The window of a long history, with a cancellation of a trade imported
        /// by an earlier sync, and the reconciliation sections.
        fn history_statement(from: &str, to: &str, last: bool, trade_day: &str) -> String {
            let body = if last {
                r#"<Trades>
  <Trade accountId="U1" currency="USD" assetCategory="STK" symbol="AAPL" transactionID="900" tradeID="800" dateTime="20261201;100000" quantity="-2" tradePrice="210" taxes="0" ibCommission="-1" ibCommissionCurrency="USD" buySell="SELL (Ca.)" origTradeID="700" origTransactionID="600" levelOfDetail="EXECUTION" />
</Trades>
<CashReport>
  <CashReportCurrency accountId="U1" currency="BASE_SUMMARY" levelOfDetail="BaseCurrency" endingCash="9214.37" />
  <CashReportCurrency accountId="U1" currency="EUR" levelOfDetail="Currency" endingCash="8500.12" />
  <CashReportCurrency accountId="U1" currency="USD" levelOfDetail="Currency" endingCash="780" />
</CashReport>
<OpenPositions>
  <OpenPosition accountId="U1" assetCategory="STK" symbol="AAPL" position="10" levelOfDetail="SUMMARY" />
  <OpenPosition accountId="U1" assetCategory="STK" symbol="AAPL" position="10" levelOfDetail="LOT" />
  <OpenPosition accountId="U1" assetCategory="STK" symbol="VWCE" position="3" levelOfDetail="SUMMARY" />
</OpenPositions>"#
                    .to_string()
            } else {
                format!(
                    r#"<Trades>
  <Trade accountId="U1" currency="USD" assetCategory="STK" symbol="AAPL" transactionID="100" tradeID="50" dateTime="{trade_day};100000" quantity="10" tradePrice="185" ibCommission="-1" ibCommissionCurrency="USD" buySell="BUY" levelOfDetail="EXECUTION" />
</Trades>"#
                )
            };
            format!(
                r#"<FlexQueryResponse queryName="wf" type="AF"><FlexStatements count="1"><FlexStatement accountId="U1" fromDate="{from}" toDate="{to}">{body}</FlexStatement></FlexStatements></FlexQueryResponse>"#
            )
        }

        #[tokio::test]
        async fn long_history_is_fetched_in_windows_then_reconciled() {
            let today = Utc::now().date_naive();
            let start = today.checked_sub_days(Days::new(500)).unwrap();
            let trade_day = today
                .checked_sub_days(Days::new(400))
                .unwrap()
                .format("%Y%m%d")
                .to_string();
            let settings = Arc::new(MemorySettings::default());
            settings.put(&StoredConfig {
                start_date: Some(start),
                ..configured(false)
            });
            let (endpoint, requests) = serve(
                |base| {
                    vec![
                        accepted(base),
                        history_statement("20240101", "20241230", false, &trade_day),
                        accepted(base),
                        history_statement("20241231", "20261204", true, &trade_day),
                    ]
                },
                Box::new(|_| {}),
            )
            .await;
            let ledger = Arc::new(FakeLedger {
                book: AccountBook {
                    cash: [
                        ("EUR".to_string(), Decimal::new(850012, 2)),
                        ("USD".to_string(), Decimal::new(77999, 2)),
                    ]
                    .into_iter()
                    .collect(),
                    positions: [("AAPL".to_string(), Decimal::from(10))]
                        .into_iter()
                        .collect(),
                },
                ..Default::default()
            });
            let service = service_with(endpoint, settings.clone(), Some("token"), ledger.clone());

            let result = service.sync().await.unwrap();
            // Two windows of at most 365 days: two requests and two downloads.
            assert_eq!(*requests.lock().unwrap(), 4);
            assert_eq!(result.accounts[0].activities_upserted, 1);
            assert_eq!(result.accounts[0].activities_removed, 1);

            // The cancelled trade was imported earlier: its IDs and trade ID are sent for removal.
            let cancelled = ledger.cancelled.lock().unwrap().clone();
            assert_eq!(cancelled.len(), 1);
            assert_eq!(cancelled[0].trade_id.as_deref(), Some("700"));
            assert!(cancelled[0]
                .activity_ids
                .contains(&"ibkr-U1-600".to_string()));

            let reconciliation = &result.reconciliation[0];
            assert_eq!(reconciliation.status, IbkrReconciliationStatus::Mismatched);
            assert_eq!(
                reconciliation.cash,
                vec![
                    IbkrCashReconciliation {
                        currency: "EUR".into(),
                        ibkr: "8500.12".into(),
                        wealthfolio: "8500.12".into(),
                        difference: "0".into(),
                    },
                    IbkrCashReconciliation {
                        currency: "USD".into(),
                        ibkr: "780".into(),
                        wealthfolio: "779.99".into(),
                        difference: "-0.01".into(),
                    },
                ]
            );
            assert_eq!(
                reconciliation.positions,
                vec![IbkrPositionReconciliation {
                    symbol: "VWCE".into(),
                    ibkr: "3".into(),
                    wealthfolio: "0".into(),
                    difference: "-3".into(),
                }]
            );

            // The next sync only reads the last days again.
            let stored = settings.config();
            let today = last_statement_day(today);
            assert_eq!(stored.synced_through, Some(today));
            assert_eq!(
                plan_windows(stored.start_date, stored.synced_through, today).len(),
                1
            );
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
