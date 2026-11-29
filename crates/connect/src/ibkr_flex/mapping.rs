//! Converts IBKR Flex records into the broker activity model the local sync service imports.
//!
//! Records this version cannot import faithfully (FX conversions, futures, trade
//! cancellations, unknown cash types, summary rows) are skipped and reported, never guessed.

use chrono::{NaiveDate, NaiveDateTime, NaiveTime};

use super::parser::FlexRecord;
use crate::broker::{
    AccountUniversalActivity, AccountUniversalActivityCurrency, AccountUniversalActivityExchange,
    AccountUniversalActivityOptionSymbol, AccountUniversalActivitySymbol,
    AccountUniversalActivitySymbolType,
};
use wealthfolio_core::activities::{
    ACTIVITY_TYPE_BUY, ACTIVITY_TYPE_DEPOSIT, ACTIVITY_TYPE_DIVIDEND, ACTIVITY_TYPE_FEE,
    ACTIVITY_TYPE_INTEREST, ACTIVITY_TYPE_SELL, ACTIVITY_TYPE_TAX, ACTIVITY_TYPE_WITHDRAWAL,
};

/// Source system recorded on every activity imported from IBKR Flex statements.
pub const IBKR_FLEX_SOURCE_SYSTEM: &str = "IBKR_FLEX";

/// The outcome of mapping one Flex record.
#[derive(Debug, Clone)]
pub enum MappedRecord {
    Activity(Box<AccountUniversalActivity>),
    /// Not imported; the label says what kind of record it was.
    Skipped(String),
}

fn skipped(label: impl Into<String>) -> MappedRecord {
    MappedRecord::Skipped(label.into())
}

fn number(record: &FlexRecord, name: &str) -> Option<f64> {
    record
        .get(name)
        .and_then(|value| value.replace(',', "").parse::<f64>().ok())
        .filter(|value| value.is_finite())
}

/// Parse the unambiguous date formats a Flex Query can be configured with.
/// Day/month orderings (`01/02/2026`) are rejected rather than guessed.
fn parse_date(value: &str) -> Option<NaiveDate> {
    ["%Y%m%d", "%Y-%m-%d"]
        .iter()
        .find_map(|format| NaiveDate::parse_from_str(value, format).ok())
}

fn parse_time(value: &str) -> Option<NaiveTime> {
    ["%H%M%S", "%H:%M:%S"]
        .iter()
        .find_map(|format| NaiveTime::parse_from_str(value, format).ok())
}

/// Parse a Flex date or date-time (`20260115`, `20260115;093000`, `2026-01-15, 09:30:00`).
pub fn parse_flex_datetime(value: &str) -> Option<NaiveDateTime> {
    let value = value.trim();
    let (date, time) = match value.split_once([';', ',', ' ']) {
        Some((date, time)) => (date.trim(), Some(time.trim())),
        None => (value, None),
    };
    let date = parse_date(date)?;
    // Without a time, noon keeps the calendar day stable in every display time zone.
    let time = match time.filter(|time| !time.is_empty()) {
        Some(time) => parse_time(time)?,
        None => NaiveTime::from_hms_opt(12, 0, 0)?,
    };
    Some(date.and_time(time))
}

/// The activity date of a record, as RFC 3339 for the sync service.
fn record_datetime(record: &FlexRecord, fields: &[&str]) -> Option<NaiveDateTime> {
    fields
        .iter()
        .find_map(|field| record.get(field).and_then(parse_flex_datetime))
}

fn rfc3339(datetime: NaiveDateTime) -> String {
    datetime.and_utc().to_rfc3339()
}

/// The trade date of a record, compared against the configured sync start date.
pub fn record_date(record: &FlexRecord) -> Option<NaiveDate> {
    record_datetime(
        record,
        &["dateTime", "tradeDate", "reportDate", "settleDate"],
    )
    .map(|datetime| datetime.date())
}

/// IBKR listing-exchange codes for the venues whose MIC is unambiguous.
/// Unknown venues are left unset so asset resolution falls back to symbol and currency.
fn exchange_mic(code: &str) -> Option<&'static str> {
    Some(match code.trim().to_ascii_uppercase().as_str() {
        "NASDAQ" | "ISLAND" => "XNAS",
        "NYSE" => "XNYS",
        "ARCA" | "NYSEARCA" => "ARCX",
        "AMEX" | "NYSEAMER" => "XASE",
        "BATS" => "BATS",
        "IBIS" | "IBIS2" => "XETR",
        "FWB" | "FWB2" => "XFRA",
        "LSE" | "LSEETF" => "XLON",
        "AEB" => "XAMS",
        "SBF" => "XPAR",
        "ENEXT.BE" => "XBRU",
        "BVME" | "BVME.ETF" => "XMIL",
        "EBS" => "XSWX",
        "BM" => "XMAD",
        "SFB" => "XSTO",
        "OSE" => "XOSL",
        "CPH" => "XCSE",
        "HEX" => "XHEL",
        "WSE" => "XWAR",
        "TSE" => "XTSE",
        "VENTURE" => "XTSX",
        "ASX" => "XASX",
        "SEHK" => "XHKG",
        _ => return None,
    })
}

fn currency(code: Option<&str>) -> Option<AccountUniversalActivityCurrency> {
    code.map(|code| AccountUniversalActivityCurrency {
        code: Some(code.to_string()),
        ..Default::default()
    })
}

/// Asset categories imported as securities, with the symbol type the sync service expects.
fn security_type(asset_category: &str) -> Option<&'static str> {
    match asset_category.to_ascii_uppercase().as_str() {
        "STK" | "FUND" => Some("EQUITY"),
        "BOND" => Some("BOND"),
        "OPT" => Some("OPTION"),
        "CRYPTO" => Some("CRYPTO"),
        _ => None,
    }
}

fn security_symbol(record: &FlexRecord) -> Option<AccountUniversalActivitySymbol> {
    let symbol = record.get("symbol")?;
    let symbol_type = record
        .get("assetCategory")
        .and_then(security_type)
        .unwrap_or("EQUITY");
    let exchange = record
        .get("listingExchange")
        .and_then(exchange_mic)
        .map(|mic| AccountUniversalActivityExchange {
            mic_code: Some(mic.to_string()),
            ..Default::default()
        });
    Some(AccountUniversalActivitySymbol {
        id: record.get("conid").map(str::to_string),
        symbol: Some(symbol.to_string()),
        raw_symbol: Some(symbol.to_string()),
        description: record.get("description").map(str::to_string),
        symbol_type: Some(AccountUniversalActivitySymbolType {
            code: Some(symbol_type.to_string()),
            ..Default::default()
        }),
        exchange,
        currency: currency(record.get("currency")),
        figi_code: None,
    })
}

/// Stable identity of a record: its IBKR transaction ID, scoped to the account.
fn record_identity(record: &FlexRecord, account_id: &str, id_fields: &[&str]) -> Option<String> {
    let source_id = id_fields.iter().find_map(|field| record.get(field))?;
    Some(format!("ibkr-{account_id}-{source_id}"))
}

fn base_activity(
    record: &FlexRecord,
    account_id: &str,
    id: String,
    source_record_id: Option<&str>,
    activity_type: &str,
    raw_type: &str,
    date: NaiveDateTime,
) -> AccountUniversalActivity {
    AccountUniversalActivity {
        id: Some(id),
        provider_activity_id: source_record_id.map(str::to_string),
        currency: currency(record.get("currency")),
        activity_type: Some(activity_type.to_string()),
        raw_type: Some(raw_type.to_string()),
        description: record.get("description").map(str::to_string),
        trade_date: Some(rfc3339(date)),
        institution: Some("Interactive Brokers".to_string()),
        provider_type: Some(IBKR_FLEX_SOURCE_SYSTEM.to_string()),
        source_system: Some(IBKR_FLEX_SOURCE_SYSTEM.to_string()),
        source_record_id: source_record_id.map(|id| format!("{account_id}:{id}")),
        ..Default::default()
    }
}

/// Map one `<Trade>` record.
pub fn map_trade(record: &FlexRecord, account_id: &str) -> MappedRecord {
    // Executions are the individual fills; order, summary and closed-lot rows repeat them.
    if record
        .get("levelOfDetail")
        .is_some_and(|level| !level.eq_ignore_ascii_case("EXECUTION"))
    {
        return skipped("Trade summary row");
    }

    let category = record.get("assetCategory").unwrap_or("STK");
    let Some(symbol_type) = security_type(category) else {
        return skipped(format!("Trade ({category})"));
    };

    let side = record
        .get("buySell")
        .unwrap_or_default()
        .to_ascii_uppercase();
    if side.contains("CA.") {
        return skipped("Trade cancellation");
    }
    let quantity = number(record, "quantity");
    let activity_type = if side.starts_with("BUY") {
        ACTIVITY_TYPE_BUY
    } else if side.starts_with("SELL") {
        ACTIVITY_TYPE_SELL
    } else {
        match quantity {
            Some(quantity) if quantity > 0.0 => ACTIVITY_TYPE_BUY,
            Some(quantity) if quantity < 0.0 => ACTIVITY_TYPE_SELL,
            _ => return skipped("Trade without direction"),
        }
    };

    let source_id = ["transactionID", "tradeID"]
        .iter()
        .find_map(|field| record.get(field));
    let (Some(id), Some(date), Some(symbol)) = (
        record_identity(record, account_id, &["transactionID", "tradeID"]),
        record_datetime(record, &["dateTime", "tradeDate"]),
        security_symbol(record),
    ) else {
        return skipped("Incomplete trade");
    };

    let mut activity = base_activity(
        record,
        account_id,
        id,
        source_id,
        activity_type,
        record.get("buySell").unwrap_or(activity_type),
        date,
    );
    activity.units = quantity.map(f64::abs);
    activity.price = number(record, "tradePrice").map(f64::abs);
    activity.fee = number(record, "ibCommission").map(f64::abs);
    activity.settlement_date = record
        .get("settleDateTarget")
        .and_then(parse_flex_datetime)
        .map(rfc3339);

    if symbol_type == "OPTION" {
        let option_type =
            record
                .get("putCall")
                .map(|kind| match kind.to_ascii_uppercase().as_str() {
                    "C" | "CALL" => "CALL".to_string(),
                    "P" | "PUT" => "PUT".to_string(),
                    other => other.to_string(),
                });
        activity.option_symbol = Some(AccountUniversalActivityOptionSymbol {
            ticker: symbol.symbol.clone(),
            option_type: option_type.clone(),
            strike_price: number(record, "strike"),
            expiration_date: record
                .get("expiry")
                .and_then(parse_flex_datetime)
                .map(|datetime| datetime.date().to_string()),
            ..Default::default()
        });
        activity.option_type = option_type;
    }
    activity.symbol = Some(symbol);

    MappedRecord::Activity(Box::new(activity))
}

/// Map one `<CashTransaction>` record (dividends, withholding tax, interest, fees, cash flows).
pub fn map_cash_transaction(record: &FlexRecord, account_id: &str) -> MappedRecord {
    if record
        .get("levelOfDetail")
        .is_some_and(|level| !level.eq_ignore_ascii_case("DETAIL"))
    {
        return skipped("Cash summary row");
    }

    let raw_type = record.get("type").unwrap_or("Unknown");
    let Some(amount) = number(record, "amount").filter(|amount| *amount != 0.0) else {
        return skipped(format!("{raw_type} without amount"));
    };
    let normalized = raw_type.to_ascii_lowercase();
    let (activity_type, with_symbol) = match normalized.as_str() {
        "dividends" | "payment in lieu of dividends" => (ACTIVITY_TYPE_DIVIDEND, true),
        "withholding tax" | "871(m) withholding" => (ACTIVITY_TYPE_TAX, true),
        "broker interest received" | "bond interest received" => (ACTIVITY_TYPE_INTEREST, false),
        "broker interest paid"
        | "bond interest paid"
        | "other fees"
        | "advisor fees"
        | "commission adjustments"
        | "broker fees" => (ACTIVITY_TYPE_FEE, false),
        "deposits/withdrawals" | "deposits & withdrawals" => {
            if amount > 0.0 {
                (ACTIVITY_TYPE_DEPOSIT, false)
            } else {
                (ACTIVITY_TYPE_WITHDRAWAL, false)
            }
        }
        _ => return skipped(raw_type),
    };

    let source_id = ["transactionID"].iter().find_map(|field| record.get(field));
    let (Some(id), Some(date)) = (
        record_identity(record, account_id, &["transactionID"]),
        record_datetime(record, &["dateTime", "settleDate", "reportDate"]),
    ) else {
        return skipped(format!("Incomplete {raw_type}"));
    };

    let mut activity = base_activity(
        record,
        account_id,
        id,
        source_id,
        activity_type,
        raw_type,
        date,
    );
    activity.amount = Some(amount.abs());
    if with_symbol {
        activity.symbol = security_symbol(record);
    }

    // A sign opposite to the usual direction is a reversal or refund: import it, but ask for review.
    let reversed = match activity_type {
        ACTIVITY_TYPE_DIVIDEND | ACTIVITY_TYPE_INTEREST => amount < 0.0,
        ACTIVITY_TYPE_TAX | ACTIVITY_TYPE_FEE => amount > 0.0,
        _ => false,
    };
    if reversed || (with_symbol && activity.symbol.is_none()) {
        activity.needs_review = true;
    }

    MappedRecord::Activity(Box::new(activity))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn activity(mapped: MappedRecord) -> AccountUniversalActivity {
        match mapped {
            MappedRecord::Activity(activity) => *activity,
            MappedRecord::Skipped(label) => panic!("unexpectedly skipped: {label}"),
        }
    }

    fn skipped_label(mapped: MappedRecord) -> String {
        match mapped {
            MappedRecord::Skipped(label) => label,
            MappedRecord::Activity(_) => panic!("expected the record to be skipped"),
        }
    }

    #[test]
    fn parses_flex_date_formats() {
        let expected = NaiveDate::from_ymd_opt(2026, 1, 15)
            .unwrap()
            .and_hms_opt(9, 30, 0)
            .unwrap();
        assert_eq!(parse_flex_datetime("20260115;093000"), Some(expected));
        assert_eq!(parse_flex_datetime("2026-01-15, 09:30:00"), Some(expected));
        assert_eq!(parse_flex_datetime("2026-01-15;09:30:00"), Some(expected));
        assert_eq!(
            parse_flex_datetime("20260115"),
            NaiveDate::from_ymd_opt(2026, 1, 15)
                .unwrap()
                .and_hms_opt(12, 0, 0)
        );
        assert_eq!(parse_flex_datetime("not a date"), None);
    }

    #[test]
    fn maps_stock_buy_execution() {
        let record = FlexRecord::from_pairs([
            ("accountId", "U1111111"),
            ("assetCategory", "STK"),
            ("symbol", "VWCE"),
            ("description", "VANGUARD FTSE ALL-WORLD"),
            ("conid", "128831206"),
            ("listingExchange", "IBIS2"),
            ("currency", "EUR"),
            ("dateTime", "20260115;093000"),
            ("quantity", "3"),
            ("tradePrice", "120.5"),
            ("ibCommission", "-1.25"),
            ("buySell", "BUY"),
            ("transactionID", "987654"),
            ("levelOfDetail", "EXECUTION"),
        ]);
        let mapped = activity(map_trade(&record, "U1111111"));
        assert_eq!(mapped.id.as_deref(), Some("ibkr-U1111111-987654"));
        assert_eq!(mapped.activity_type.as_deref(), Some(ACTIVITY_TYPE_BUY));
        assert_eq!(mapped.units, Some(3.0));
        assert_eq!(mapped.price, Some(120.5));
        assert_eq!(mapped.fee, Some(1.25));
        assert_eq!(mapped.amount, None);
        assert_eq!(
            mapped.trade_date.as_deref(),
            Some("2026-01-15T09:30:00+00:00")
        );
        assert_eq!(
            mapped.source_system.as_deref(),
            Some(IBKR_FLEX_SOURCE_SYSTEM)
        );
        assert_eq!(mapped.source_record_id.as_deref(), Some("U1111111:987654"));
        let symbol = mapped.symbol.unwrap();
        assert_eq!(symbol.symbol.as_deref(), Some("VWCE"));
        assert_eq!(
            symbol
                .exchange
                .and_then(|exchange| exchange.mic_code)
                .as_deref(),
            Some("XETR")
        );
        assert_eq!(symbol.currency.and_then(|c| c.code).as_deref(), Some("EUR"));
    }

    #[test]
    fn maps_sell_from_negative_quantity_and_keeps_units_positive() {
        let record = FlexRecord::from_pairs([
            ("symbol", "AAPL"),
            ("currency", "USD"),
            ("tradeDate", "20260110"),
            ("quantity", "-2"),
            ("tradePrice", "200"),
            ("tradeID", "55"),
        ]);
        let mapped = activity(map_trade(&record, "U1"));
        assert_eq!(mapped.activity_type.as_deref(), Some(ACTIVITY_TYPE_SELL));
        assert_eq!(mapped.units, Some(2.0));
        assert_eq!(mapped.id.as_deref(), Some("ibkr-U1-55"));
    }

    #[test]
    fn maps_option_trade() {
        let record = FlexRecord::from_pairs([
            ("assetCategory", "OPT"),
            ("symbol", "AAPL  260116C00200000"),
            ("currency", "USD"),
            ("dateTime", "20260105;150000"),
            ("quantity", "1"),
            ("tradePrice", "3.2"),
            ("putCall", "C"),
            ("strike", "200"),
            ("expiry", "20260116"),
            ("buySell", "BUY"),
            ("transactionID", "77"),
        ]);
        let mapped = activity(map_trade(&record, "U1"));
        assert_eq!(mapped.option_type.as_deref(), Some("CALL"));
        let option = mapped.option_symbol.unwrap();
        assert_eq!(option.ticker.as_deref(), Some("AAPL  260116C00200000"));
        assert_eq!(option.strike_price, Some(200.0));
        assert_eq!(option.expiration_date.as_deref(), Some("2026-01-16"));
    }

    #[test]
    fn skips_rows_it_cannot_import_faithfully() {
        let base = [
            ("symbol", "EUR.USD"),
            ("dateTime", "20260105;150000"),
            ("quantity", "100"),
            ("transactionID", "1"),
        ];
        let fx = FlexRecord::from_pairs(base.into_iter().chain([("assetCategory", "CASH")]));
        assert_eq!(skipped_label(map_trade(&fx, "U1")), "Trade (CASH)");

        let summary = FlexRecord::from_pairs(base.into_iter().chain([("levelOfDetail", "ORDER")]));
        assert_eq!(
            skipped_label(map_trade(&summary, "U1")),
            "Trade summary row"
        );

        let cancel = FlexRecord::from_pairs(base.into_iter().chain([("buySell", "SELL (Ca.)")]));
        assert_eq!(
            skipped_label(map_trade(&cancel, "U1")),
            "Trade cancellation"
        );

        let no_id = FlexRecord::from_pairs([("symbol", "AAPL"), ("tradeDate", "20260101")]);
        assert_eq!(
            skipped_label(map_trade(&no_id, "U1")),
            "Trade without direction"
        );
    }

    #[test]
    fn maps_dividend_and_withholding_tax_with_their_security() {
        let dividend = FlexRecord::from_pairs([
            ("type", "Dividends"),
            ("symbol", "VWRL"),
            ("listingExchange", "AEB"),
            ("currency", "USD"),
            ("amount", "15.32"),
            ("dateTime", "20260320"),
            ("transactionID", "111"),
            ("levelOfDetail", "DETAIL"),
        ]);
        let mapped = activity(map_cash_transaction(&dividend, "U1"));
        assert_eq!(
            mapped.activity_type.as_deref(),
            Some(ACTIVITY_TYPE_DIVIDEND)
        );
        assert_eq!(mapped.amount, Some(15.32));
        assert!(!mapped.needs_review);
        assert_eq!(
            mapped.symbol.and_then(|s| s.symbol).as_deref(),
            Some("VWRL")
        );

        let tax = FlexRecord::from_pairs([
            ("type", "Withholding Tax"),
            ("symbol", "VWRL"),
            ("currency", "USD"),
            ("amount", "-2.30"),
            ("dateTime", "20260320"),
            ("transactionID", "112"),
        ]);
        let mapped = activity(map_cash_transaction(&tax, "U1"));
        assert_eq!(mapped.activity_type.as_deref(), Some(ACTIVITY_TYPE_TAX));
        assert_eq!(mapped.amount, Some(2.3));
        assert!(!mapped.needs_review);
    }

    #[test]
    fn maps_cash_flows_by_sign_and_flags_reversals() {
        let record = |kind: &'static str, amount: &'static str| {
            FlexRecord::from_pairs([
                ("type", kind),
                ("currency", "EUR"),
                ("amount", amount),
                ("dateTime", "20260201"),
                ("transactionID", "9"),
            ])
        };
        let deposit = activity(map_cash_transaction(
            &record("Deposits/Withdrawals", "500"),
            "U1",
        ));
        assert_eq!(
            deposit.activity_type.as_deref(),
            Some(ACTIVITY_TYPE_DEPOSIT)
        );
        assert!(deposit.symbol.is_none());

        let withdrawal = activity(map_cash_transaction(
            &record("Deposits/Withdrawals", "-200"),
            "U1",
        ));
        assert_eq!(
            withdrawal.activity_type.as_deref(),
            Some(ACTIVITY_TYPE_WITHDRAWAL)
        );
        assert_eq!(withdrawal.amount, Some(200.0));

        let interest = activity(map_cash_transaction(
            &record("Broker Interest Received", "1.10"),
            "U1",
        ));
        assert_eq!(
            interest.activity_type.as_deref(),
            Some(ACTIVITY_TYPE_INTEREST)
        );

        let fee_refund = activity(map_cash_transaction(&record("Other Fees", "3"), "U1"));
        assert_eq!(fee_refund.activity_type.as_deref(), Some(ACTIVITY_TYPE_FEE));
        assert!(fee_refund.needs_review);

        let dividend_reversal = activity(map_cash_transaction(&record("Dividends", "-4"), "U1"));
        assert!(dividend_reversal.needs_review);
    }

    #[test]
    fn skips_unknown_and_summary_cash_rows() {
        let unknown = FlexRecord::from_pairs([
            ("type", "Price Adjustments"),
            ("amount", "1"),
            ("dateTime", "20260201"),
            ("transactionID", "1"),
        ]);
        assert_eq!(
            skipped_label(map_cash_transaction(&unknown, "U1")),
            "Price Adjustments"
        );
        let summary = FlexRecord::from_pairs([
            ("type", "Dividends"),
            ("amount", "1"),
            ("levelOfDetail", "SUMMARY"),
        ]);
        assert_eq!(
            skipped_label(map_cash_transaction(&summary, "U1")),
            "Cash summary row"
        );
    }

    #[test]
    fn record_date_reads_the_trade_day() {
        let record = FlexRecord::from_pairs([("dateTime", "20260115;235959")]);
        assert_eq!(record_date(&record), NaiveDate::from_ymd_opt(2026, 1, 15));
    }
}
