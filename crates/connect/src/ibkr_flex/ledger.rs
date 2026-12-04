//! What the IBKR Flex sync needs from the local portfolio beyond importing
//! activities: removing trades IBKR cancelled after they were imported, and
//! reading the cash balances and positions Wealthfolio computed, to reconcile
//! them with IBKR's own figures.
//!
//! The reads go through the portfolio coordinator: the sync first runs a
//! recalculation job for the account (no market data sync, so no network call),
//! which the coordinator serializes with every other job, then reads the latest
//! holdings snapshot. The figures are therefore those of the activities just
//! imported, not of a stale projection.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{Days, Utc};
use rust_decimal::Decimal;
use wealthfolio_core::activities::ActivityServiceTrait;
use wealthfolio_core::assets::AssetServiceTrait;
use wealthfolio_core::portfolio::coordinator::{
    PortfolioCoordinator, PortfolioJobRequest, SilentObserver,
};
use wealthfolio_core::portfolio::snapshot::SnapshotServiceTrait;
use wealthfolio_core::quotes::MarketSyncMode;
use wealthfolio_core::utils::occ_symbol::normalize_option_symbol;
use wealthfolio_core::{Error as CoreError, Result as CoreResult};

use super::mapping::IBKR_FLEX_SOURCE_SYSTEM;

/// A trade IBKR cancelled: the activity IDs it may have been imported under, and
/// its IBKR trade ID, recorded on imported trades as their external reference.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CancelledTrade {
    pub activity_ids: Vec<String>,
    pub trade_id: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RemovedTrades {
    pub removed: usize,
    /// Activities the user edited: never removed by a sync.
    pub kept_user_modified: usize,
}

/// Cash balances by currency and quantities by position key, as Wealthfolio computes them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AccountBook {
    pub cash: BTreeMap<String, Decimal>,
    pub positions: BTreeMap<String, Decimal>,
}

#[async_trait]
pub trait IbkrLedger: Send + Sync {
    /// Remove the imported activities of trades IBKR cancelled.
    async fn remove_cancelled_trades(
        &self,
        account_id: &str,
        cancelled: &[CancelledTrade],
    ) -> CoreResult<RemovedTrades>;

    /// The account's current cash and positions, after bringing its projection up to date.
    async fn account_book(&self, account_id: &str) -> CoreResult<AccountBook>;
}

/// How a position is matched between IBKR and Wealthfolio: its symbol in upper
/// case, options in compact OCC form (`AAPL  260116C00200000` → `AAPL260116C00200000`).
pub fn position_key(symbol: &str) -> String {
    let symbol = symbol.trim();
    normalize_option_symbol(symbol)
        .unwrap_or_else(|| symbol.to_string())
        .to_ascii_uppercase()
}

pub struct PortfolioLedger {
    activities: Arc<dyn ActivityServiceTrait>,
    assets: Arc<dyn AssetServiceTrait>,
    snapshots: Arc<dyn SnapshotServiceTrait>,
    coordinator: Arc<PortfolioCoordinator>,
}

impl PortfolioLedger {
    pub fn new(
        activities: Arc<dyn ActivityServiceTrait>,
        assets: Arc<dyn AssetServiceTrait>,
        snapshots: Arc<dyn SnapshotServiceTrait>,
        coordinator: Arc<PortfolioCoordinator>,
    ) -> Self {
        Self {
            activities,
            assets,
            snapshots,
            coordinator,
        }
    }
}

#[async_trait]
impl IbkrLedger for PortfolioLedger {
    async fn remove_cancelled_trades(
        &self,
        account_id: &str,
        cancelled: &[CancelledTrade],
    ) -> CoreResult<RemovedTrades> {
        let mut outcome = RemovedTrades::default();
        if cancelled.is_empty() {
            return Ok(outcome);
        }
        let ids: HashSet<&str> = cancelled
            .iter()
            .flat_map(|trade| trade.activity_ids.iter().map(String::as_str))
            .collect();
        let trade_ids: HashSet<&str> = cancelled
            .iter()
            .filter_map(|trade| trade.trade_id.as_deref())
            .collect();
        let targets: Vec<_> = self
            .activities
            .get_activities_by_account_id(account_id)?
            .into_iter()
            .filter(|activity| activity.source_system.as_deref() == Some(IBKR_FLEX_SOURCE_SYSTEM))
            .filter(|activity| {
                ids.contains(activity.id.as_str())
                    || activity
                        .metadata
                        .as_ref()
                        .and_then(|metadata| metadata.get("external_reference_id"))
                        .and_then(|value| value.as_str())
                        .is_some_and(|trade_id| trade_ids.contains(trade_id))
            })
            .collect();
        for activity in targets {
            if activity.is_user_modified {
                outcome.kept_user_modified += 1;
                continue;
            }
            self.activities.delete_activity(activity.id).await?;
            outcome.removed += 1;
        }
        Ok(outcome)
    }

    async fn account_book(&self, account_id: &str) -> CoreResult<AccountBook> {
        let report = self
            .coordinator
            .run_job(
                PortfolioJobRequest {
                    account_ids: Some(vec![account_id.to_string()]),
                    market_sync: MarketSyncMode::None,
                    force_full: false,
                },
                &SilentObserver,
            )
            .await?;
        if report
            .failures
            .iter()
            .any(|failure| failure.account_id == account_id)
        {
            return Err(CoreError::Unexpected(
                "the account's portfolio could not be recalculated".into(),
            ));
        }

        // Tomorrow in UTC covers today in every time zone.
        let day = Utc::now()
            .date_naive()
            .checked_add_days(Days::new(1))
            .unwrap_or_else(|| Utc::now().date_naive());
        let Some(snapshot) = self
            .snapshots
            .get_latest_holdings_keyframe(account_id, day)?
        else {
            return Ok(AccountBook::default());
        };

        let positions: Vec<_> = snapshot
            .positions
            .values()
            .filter(|position| !position.quantity.is_zero())
            .collect();
        let asset_ids: Vec<String> = positions
            .iter()
            .map(|position| position.asset_id.clone())
            .collect();
        let symbols: HashMap<String, String> = if asset_ids.is_empty() {
            HashMap::new()
        } else {
            self.assets
                .get_assets_by_asset_ids(&asset_ids)
                .await?
                .into_iter()
                .filter_map(|asset| {
                    let symbol = asset.instrument_symbol.or(asset.display_code)?;
                    Some((asset.id, symbol))
                })
                .collect()
        };

        let mut book = AccountBook::default();
        for (currency, amount) in snapshot.cash_balances {
            *book.cash.entry(currency.to_ascii_uppercase()).or_default() += amount;
        }
        for position in positions {
            let key = symbols
                .get(&position.asset_id)
                .map(|symbol| position_key(symbol))
                .unwrap_or_else(|| position.asset_id.clone());
            *book.positions.entry(key).or_default() += position.quantity;
        }
        Ok(book)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn position_keys_ignore_case_and_option_padding() {
        assert_eq!(position_key(" vwce "), "VWCE");
        assert_eq!(
            position_key("AAPL  260116C00200000"),
            position_key("AAPL260116C00200000")
        );
    }
}
