//! Direct, read-only import from Interactive Brokers through the Flex Web Service.
//!
//! Unlike the Wealthfolio Connect broker sync, no intermediary is involved: the
//! app downloads the user's Flex statement straight from IBKR with a report-only
//! token, and imports it through the local broker sync service.

mod client;
mod error;
mod mapping;
mod parser;
mod service;

pub use error::IbkrFlexError;
pub use mapping::IBKR_FLEX_SOURCE_SYSTEM;
pub use service::{
    IbkrAccountLink, IbkrAccountSyncResult, IbkrFlexConfigUpdate, IbkrFlexConnectionTest,
    IbkrFlexService, IbkrFlexStatus, IbkrFlexSyncResult, IbkrScheduledSync, IbkrSkippedRecords,
    IBKR_FLEX_CONFIG_SETTING_KEY, IBKR_FLEX_SYNC_INITIAL_DELAY, IBKR_FLEX_SYNC_INTERVAL,
    IBKR_FLEX_TOKEN_SECRET_KEY,
};
