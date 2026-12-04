//! Converts IBKR Flex records into the broker activity model the local sync service imports.
//!
//! Amounts are read as decimals, so sums (commission plus taxes) are exact before
//! they reach the broker model. Records this version cannot import faithfully
//! (futures, unknown cash types, summary rows) are skipped and reported, never guessed.

use std::str::FromStr;

use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;

use super::parser::FlexRecord;
use crate::broker::{
    AccountUniversalActivity, AccountUniversalActivityCurrency, AccountUniversalActivityExchange,
    AccountUniversalActivityOptionSymbol, AccountUniversalActivitySymbol,
    AccountUniversalActivitySymbolType, FlowMetadata, MappingMetadata,
};
use wealthfolio_core::activities::{
    ACTIVITY_SUBTYPE_CONVERSION_IN, ACTIVITY_SUBTYPE_CONVERSION_OUT,
    ACTIVITY_SUBTYPE_DIVIDEND_IN_KIND, ACTIVITY_SUBTYPE_REFUND, ACTIVITY_TYPE_ADJUSTMENT,
    ACTIVITY_TYPE_BUY, ACTIVITY_TYPE_CREDIT, ACTIVITY_TYPE_DEPOSIT, ACTIVITY_TYPE_DIVIDEND,
    ACTIVITY_TYPE_FEE, ACTIVITY_TYPE_INTEREST, ACTIVITY_TYPE_SELL, ACTIVITY_TYPE_SPLIT,
    ACTIVITY_TYPE_TAX, ACTIVITY_TYPE_TRANSFER_IN, ACTIVITY_TYPE_TRANSFER_OUT,
    ACTIVITY_TYPE_WITHDRAWAL,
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

/// A decimal attribute, read exactly (`1,234.56`, `-0.5`, `1E-4`).
pub fn decimal(record: &FlexRecord, name: &str) -> Option<Decimal> {
    let value = record.get(name)?.replace(',', "");
    Decimal::from_str(&value)
        .or_else(|_| Decimal::from_scientific(&value))
        .ok()
}

fn nonzero_decimal(record: &FlexRecord, name: &str) -> Option<Decimal> {
    decimal(record, name).filter(|value| !value.is_zero())
}

fn float(value: Decimal) -> Option<f64> {
    value.to_f64().filter(|value| value.is_finite())
}

fn number(record: &FlexRecord, name: &str) -> Option<f64> {
    decimal(record, name).and_then(float)
}

/// Whether a `<Trade>` is IBKR's cancellation of an earlier trade (`buySell="SELL (Ca.)"`).
pub fn is_trade_cancellation(record: &FlexRecord) -> bool {
    record
        .get("buySell")
        .is_some_and(|side| side.to_ascii_uppercase().contains("CA."))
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
        &["dateTime", "tradeDate", "date", "reportDate", "settleDate"],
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

/// An extra activity derived from a record (a conversion leg, a commission charged
/// in another currency): its own ID and source record, suffixed to the record's.
#[allow(clippy::too_many_arguments)]
fn derived_activity(
    record: &FlexRecord,
    account_id: &str,
    id: &str,
    source_id: Option<&str>,
    suffix: &str,
    activity_type: &str,
    raw_type: &str,
    date: NaiveDateTime,
) -> AccountUniversalActivity {
    let mut activity = base_activity(
        record,
        account_id,
        format!("{id}-{suffix}"),
        source_id,
        activity_type,
        raw_type,
        date,
    );
    activity.provider_activity_id = source_id.map(|source| format!("{source}:{suffix}"));
    activity.source_record_id = source_id.map(|source| format!("{account_id}:{source}:{suffix}"));
    activity
}

/// A cash movement inside the account (a currency conversion leg): no effect on
/// net contributions.
fn internal_flow() -> Option<MappingMetadata> {
    Some(MappingMetadata {
        flow: Some(FlowMetadata {
            is_external: Some(false),
        }),
        ..Default::default()
    })
}

/// Map one `<Trade>` record: one activity, plus a fee when the commission is
/// charged in another currency. Currency conversions (`assetCategory="CASH"`)
/// become a pair of cash transfers.
pub fn map_trade(record: &FlexRecord, account_id: &str) -> Vec<MappedRecord> {
    // Executions are the individual fills; order, summary and closed-lot rows repeat them.
    if record
        .get("levelOfDetail")
        .is_some_and(|level| !level.eq_ignore_ascii_case("EXECUTION"))
    {
        return vec![skipped("Trade summary row")];
    }
    if is_trade_cancellation(record) {
        return vec![skipped("Trade cancellation")];
    }

    let category = record.get("assetCategory").unwrap_or("STK");
    if category.eq_ignore_ascii_case("CASH") {
        return map_currency_conversion(record, account_id);
    }
    let Some(symbol_type) = security_type(category) else {
        return vec![skipped(format!("Trade ({category})"))];
    };

    let side = record
        .get("buySell")
        .unwrap_or_default()
        .to_ascii_uppercase();
    let quantity = number(record, "quantity");
    let activity_type = if side.starts_with("BUY") {
        ACTIVITY_TYPE_BUY
    } else if side.starts_with("SELL") {
        ACTIVITY_TYPE_SELL
    } else {
        match quantity {
            Some(quantity) if quantity > 0.0 => ACTIVITY_TYPE_BUY,
            Some(quantity) if quantity < 0.0 => ACTIVITY_TYPE_SELL,
            _ => return vec![skipped("Trade without direction")],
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
        return vec![skipped("Incomplete trade")];
    };

    let mut activity = base_activity(
        record,
        account_id,
        id.clone(),
        source_id,
        activity_type,
        record.get("buySell").unwrap_or(activity_type),
        date,
    );
    activity.units = quantity.map(f64::abs);
    activity.price = number(record, "tradePrice").map(f64::abs);
    // Lets a later cancellation (`origTradeID`) find this trade once imported.
    activity.external_reference_id = record.get("tradeID").map(str::to_string);

    // IBKR signs charges negative. Taxes are in the trade currency; the commission
    // is in `ibCommissionCurrency`, which can differ.
    let trade_currency = record.get("currency");
    let commission = decimal(record, "ibCommission");
    let commission_currency = record.get("ibCommissionCurrency").or(trade_currency);
    let commission_in_trade_currency = match (commission_currency, trade_currency) {
        (Some(commission_currency), Some(trade_currency)) => {
            commission_currency.eq_ignore_ascii_case(trade_currency)
        }
        _ => true,
    };
    let charges = [
        commission.filter(|_| commission_in_trade_currency),
        decimal(record, "taxes"),
    ]
    .into_iter()
    .flatten()
    .fold(None, |total: Option<Decimal>, charge| {
        Some(total.unwrap_or_default() - charge)
    });
    if let Some(charges) = charges {
        // A net refund cannot be a fee: keep its size, but ask for review.
        activity.needs_review |= charges < Decimal::ZERO;
        activity.fee = float(charges.abs());
    }
    // The cash that moved, from IBKR's own `proceeds`: fractional shares settle
    // below the cent, so units × the rounded `tradePrice`, rounded to cents,
    // drifts from the account by fractions of a cent per trade.
    if let Some(proceeds) = nonzero_decimal(record, "proceeds") {
        let charges = charges.unwrap_or_default();
        let total = if activity_type == ACTIVITY_TYPE_BUY {
            proceeds.abs() + charges
        } else {
            proceeds.abs() - charges
        };
        activity.amount = float(total);
    }

    let mut mapped = Vec::with_capacity(2);
    if let (false, Some(commission)) = (
        commission_in_trade_currency,
        commission.filter(|value| !value.is_zero()),
    ) {
        let mut fee = derived_activity(
            record,
            account_id,
            &id,
            source_id,
            "commission",
            ACTIVITY_TYPE_FEE,
            "Commission",
            date,
        );
        fee.currency = currency(commission_currency);
        fee.amount = float(commission.abs());
        fee.needs_review = commission > Decimal::ZERO;
        mapped.push(MappedRecord::Activity(Box::new(fee)));
    }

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

    mapped.insert(0, MappedRecord::Activity(Box::new(activity)));
    mapped
}

/// A currency conversion (`EUR.USD`, quantity in the first currency, proceeds in
/// the second): the sold currency leaves, the bought one arrives, as a same-account
/// cash transfer pair that does not count as a contribution. The commission is a
/// fee in `ibCommissionCurrency`.
fn map_currency_conversion(record: &FlexRecord, account_id: &str) -> Vec<MappedRecord> {
    let Some((base, symbol_quote)) = record
        .get("symbol")
        .and_then(|symbol| symbol.split_once('.'))
    else {
        return vec![skipped("Incomplete currency conversion")];
    };
    let quote = record.get("currency").unwrap_or(symbol_quote);
    let Some(quantity) = nonzero_decimal(record, "quantity") else {
        return vec![skipped("Incomplete currency conversion")];
    };
    let proceeds = nonzero_decimal(record, "proceeds")
        .or_else(|| nonzero_decimal(record, "tradePrice").map(|price| -quantity * price));
    let source_id = ["transactionID", "tradeID"]
        .iter()
        .find_map(|field| record.get(field));
    let (Some(proceeds), Some(id), Some(date)) = (
        proceeds,
        record_identity(record, account_id, &["transactionID", "tradeID"]),
        record_datetime(record, &["dateTime", "tradeDate"]),
    ) else {
        return vec![skipped("Incomplete currency conversion")];
    };

    let ((sold, sold_amount), (bought, bought_amount)) = if quantity > Decimal::ZERO {
        ((quote, proceeds.abs()), (base, quantity.abs()))
    } else {
        ((base, quantity.abs()), (quote, proceeds.abs()))
    };
    let leg = |suffix: &str, activity_type: &str, code: &str, amount: Decimal| {
        let mut activity = derived_activity(
            record,
            account_id,
            &id,
            source_id,
            suffix,
            activity_type,
            "Currency conversion",
            date,
        );
        activity.currency = currency(Some(code));
        activity.amount = float(amount);
        activity.source_group_id = Some(id.clone());
        activity.mapping_metadata = internal_flow();
        MappedRecord::Activity(Box::new(activity))
    };
    let mut mapped = vec![
        leg("out", ACTIVITY_TYPE_TRANSFER_OUT, sold, sold_amount),
        leg("in", ACTIVITY_TYPE_TRANSFER_IN, bought, bought_amount),
    ];

    if let Some(commission) = nonzero_decimal(record, "ibCommission") {
        let mut fee = derived_activity(
            record,
            account_id,
            &id,
            source_id,
            "commission",
            ACTIVITY_TYPE_FEE,
            "Commission",
            date,
        );
        fee.currency = currency(record.get("ibCommissionCurrency").or(Some(quote)));
        fee.amount = float(commission.abs());
        fee.needs_review = commission > Decimal::ZERO;
        mapped.push(MappedRecord::Activity(Box::new(fee)));
    }
    if let Some(taxes) = nonzero_decimal(record, "taxes") {
        let mut tax = derived_activity(
            record,
            account_id,
            &id,
            source_id,
            "tax",
            ACTIVITY_TYPE_TAX,
            "Transaction tax",
            date,
        );
        tax.currency = currency(Some(quote));
        tax.amount = float(taxes.abs());
        tax.needs_review = taxes > Decimal::ZERO;
        mapped.push(MappedRecord::Activity(Box::new(tax)));
    }
    mapped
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

    // A sign opposite to the usual direction is a reversal or refund. Importing it
    // with the usual type would move cash the wrong way: a refunded fee becomes a
    // credit, a reversed dividend or interest a fee. Both are left for review.
    let reversed = match activity_type {
        ACTIVITY_TYPE_DIVIDEND | ACTIVITY_TYPE_INTEREST => amount < 0.0,
        ACTIVITY_TYPE_TAX | ACTIVITY_TYPE_FEE => amount > 0.0,
        _ => false,
    };
    let (activity_type, subtype) = match activity_type {
        ACTIVITY_TYPE_TAX | ACTIVITY_TYPE_FEE if reversed => {
            (ACTIVITY_TYPE_CREDIT, Some(ACTIVITY_SUBTYPE_REFUND))
        }
        ACTIVITY_TYPE_DIVIDEND | ACTIVITY_TYPE_INTEREST if reversed => (ACTIVITY_TYPE_FEE, None),
        other => (other, None),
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
    activity.subtype = subtype.map(str::to_string);
    if with_symbol {
        activity.symbol = security_symbol(record);
    }

    if reversed || (with_symbol && activity.symbol.is_none()) {
        activity.needs_review = true;
    }

    MappedRecord::Activity(Box::new(activity))
}

fn is_summary_row(record: &FlexRecord) -> bool {
    record
        .get("levelOfDetail")
        .is_some_and(|level| level.eq_ignore_ascii_case("SUMMARY"))
}

/// Map one `<TransactionTax>` (Transaction Fees) record as a tax. The caller drops
/// the rows already counted in their trade's `taxes`.
pub fn map_transaction_tax(record: &FlexRecord, account_id: &str) -> MappedRecord {
    if is_summary_row(record) {
        return skipped("Transaction tax summary row");
    }
    let Some(amount) =
        nonzero_decimal(record, "taxAmount").or_else(|| nonzero_decimal(record, "amount"))
    else {
        return skipped("Transaction tax without amount");
    };
    // Without its own transaction ID, a tax is identified by its trade and kind.
    let source_id = record.get("transactionID").map(str::to_string).or_else(|| {
        let trade_id = tax_trade_id(record)?;
        let kind: String = record
            .get("taxDescription")
            .or(record.get("code"))
            .unwrap_or("tax")
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .collect();
        Some(format!("{trade_id}-{kind}"))
    });
    let (Some(source_id), Some(date)) = (
        source_id,
        record_datetime(
            record,
            &["dateTime", "date", "tradeDate", "reportDate", "settleDate"],
        ),
    ) else {
        return skipped("Incomplete transaction tax");
    };
    let mut activity = base_activity(
        record,
        account_id,
        format!("ibkr-{account_id}-{source_id}"),
        Some(&source_id),
        ACTIVITY_TYPE_TAX,
        record.get("taxDescription").unwrap_or("Transaction tax"),
        date,
    );
    activity.amount = float(amount.abs());
    activity.needs_review = amount > Decimal::ZERO;
    MappedRecord::Activity(Box::new(activity))
}

/// The trade a `<TransactionTax>` belongs to: IBKR spells it `tradeId` in this
/// section, unlike `tradeID` in `<Trade>`.
pub fn tax_trade_id(record: &FlexRecord) -> Option<&str> {
    record.get("tradeId").or_else(|| record.get("tradeID"))
}

/// Map one `<Transfer>` record (ACATS, ATON, FOP, internal…): securities or cash
/// arriving or leaving, as `TRANSFER_IN` / `TRANSFER_OUT`.
pub fn map_transfer(record: &FlexRecord, account_id: &str) -> MappedRecord {
    if is_summary_row(record) {
        return skipped("Transfer summary row");
    }
    let category = record.get("assetCategory").unwrap_or("STK");
    let is_cash = category.eq_ignore_ascii_case("CASH")
        || record
            .get("symbol")
            .is_none_or(|symbol| symbol.chars().all(|c| c == '-'));
    let quantity = nonzero_decimal(record, "quantity");
    let cash_amount = ["cashTransfer", "amount", "quantity", "positionAmount"]
        .iter()
        .find_map(|field| nonzero_decimal(record, field));
    let signed = if is_cash { cash_amount } else { quantity };

    let direction = record
        .get("direction")
        .map(str::to_ascii_uppercase)
        .and_then(|direction| {
            if direction.starts_with("IN") {
                Some(true)
            } else if direction.starts_with("OUT") {
                Some(false)
            } else {
                None
            }
        })
        .or_else(|| signed.map(|value| value > Decimal::ZERO));
    let (Some(incoming), Some(signed)) = (direction, signed) else {
        return skipped("Transfer without quantity");
    };
    let activity_type = if incoming {
        ACTIVITY_TYPE_TRANSFER_IN
    } else {
        ACTIVITY_TYPE_TRANSFER_OUT
    };

    let source_id = record.get("transactionID");
    let (Some(id), Some(date)) = (
        record_identity(record, account_id, &["transactionID"]),
        record_datetime(record, &["dateTime", "date", "reportDate", "settleDate"]),
    ) else {
        return skipped("Incomplete transfer");
    };
    let mut activity = base_activity(
        record,
        account_id,
        id,
        source_id,
        activity_type,
        record.get("type").unwrap_or("Transfer"),
        date,
    );
    if is_cash {
        activity.amount = float(signed.abs());
        return MappedRecord::Activity(Box::new(activity));
    }

    if security_type(category).is_none() {
        return skipped(format!("Transfer ({category})"));
    }
    let Some(symbol) = security_symbol(record) else {
        return skipped("Incomplete transfer");
    };
    activity.units = float(signed.abs());
    activity.price = nonzero_decimal(record, "transferPrice")
        .or_else(|| nonzero_decimal(record, "positionAmount").map(|amount| amount / signed))
        .and_then(|price| float(price.abs()));
    activity.symbol = Some(symbol);
    MappedRecord::Activity(Box::new(activity))
}

/// The ratio of a split described as `… SPLIT 4 FOR 1 …` (new shares for old).
fn split_ratio_from_description(description: &str) -> Option<Decimal> {
    let tokens: Vec<&str> = description
        .split(|c: char| c.is_whitespace() || matches!(c, '(' | ')' | ','))
        .filter(|token| !token.is_empty())
        .collect();
    tokens.windows(3).find_map(|window| {
        if !window[1].eq_ignore_ascii_case("FOR") {
            return None;
        }
        let new = Decimal::from_str(window[0]).ok()?;
        let old = Decimal::from_str(window[2]).ok()?;
        (new > Decimal::ZERO && old > Decimal::ZERO).then(|| new / old)
    })
}

fn is_split_type(record: &FlexRecord) -> bool {
    record
        .get("type")
        .is_some_and(|kind| kind.eq_ignore_ascii_case("FS") || kind.eq_ignore_ascii_case("RS"))
}

/// Map the `<CorporateAction>` rows of one action (same `actionID`).
///
/// A forward or reverse split (`FS`, `RS`) on one symbol becomes a `SPLIT` whose
/// amount is the ratio — from the quantities when IBKR lists the old and new
/// shares, otherwise from the description. Other actions keep IBKR's quantities
/// and amounts and are marked for review: one security leaving and another
/// arriving is a conversion that carries the cost basis over; a lone security
/// row is a transfer, or a sale/purchase when cash is paid; a cash-only row is a
/// credit or a fee.
pub fn map_corporate_action(
    records: &[&FlexRecord],
    account_id: &str,
    action_key: &str,
) -> Vec<MappedRecord> {
    let rows: Vec<&FlexRecord> = records
        .iter()
        .copied()
        .filter(|record| !is_summary_row(record))
        .collect();
    let Some(first) = rows.first() else {
        return Vec::new();
    };
    let date_fields = ["dateTime", "date", "reportDate"];

    if rows.iter().any(|record| is_split_type(record)) {
        let symbols: Vec<&str> = rows
            .iter()
            .filter_map(|record| record.get("symbol"))
            .collect();
        let one_symbol = symbols.len() == rows.len()
            && symbols
                .iter()
                .all(|symbol| symbol.eq_ignore_ascii_case(symbols[0]));
        let quantities: Vec<Decimal> = rows
            .iter()
            .filter_map(|record| nonzero_decimal(record, "quantity"))
            .collect();
        let added: Decimal = quantities.iter().filter(|q| **q > Decimal::ZERO).sum();
        let removed: Decimal = quantities.iter().filter(|q| **q < Decimal::ZERO).sum();
        let ratio = if added > Decimal::ZERO && removed < Decimal::ZERO {
            Some(added / -removed)
        } else {
            rows.iter()
                .find_map(|record| record.get("description"))
                .and_then(split_ratio_from_description)
        };
        let source_id = format!("ca-{action_key}");
        if let (true, Some(ratio), Some(symbol), Some(date)) = (
            one_symbol,
            ratio,
            security_symbol(first),
            record_datetime(first, &date_fields),
        ) {
            let mut activity = base_activity(
                first,
                account_id,
                format!("ibkr-{account_id}-{source_id}"),
                Some(&source_id),
                ACTIVITY_TYPE_SPLIT,
                first.get("type").unwrap_or("Split"),
                date,
            );
            activity.amount = float(ratio);
            activity.symbol = Some(symbol);
            return vec![MappedRecord::Activity(Box::new(activity))];
        }
    }

    let row_source_id = |record: &FlexRecord, index: usize| {
        record
            .get("transactionID")
            .map(str::to_string)
            .unwrap_or_else(|| format!("ca-{action_key}-{index}"))
    };
    let quantity = |record: &FlexRecord| nonzero_decimal(record, "quantity");
    let proceeds = |record: &FlexRecord| nonzero_decimal(record, "proceeds");

    // One security leaves and another arrives, with no cash: a conversion.
    if let [a, b] = rows.as_slice() {
        let pair = match (quantity(a), quantity(b)) {
            (Some(qa), Some(qb)) if qa < Decimal::ZERO && qb > Decimal::ZERO => Some((a, b)),
            (Some(qa), Some(qb)) if qa > Decimal::ZERO && qb < Decimal::ZERO => Some((b, a)),
            _ => None,
        };
        if let Some((leaving, arriving)) = pair {
            let distinct = leaving.get("symbol").is_some()
                && !leaving
                    .get("symbol")
                    .zip(arriving.get("symbol"))
                    .is_some_and(|(l, r)| l.eq_ignore_ascii_case(r));
            if distinct && proceeds(leaving).is_none() && proceeds(arriving).is_none() {
                let group = format!("ibkr-{account_id}-ca-{action_key}");
                let legs = [
                    (*leaving, 0, ACTIVITY_SUBTYPE_CONVERSION_OUT),
                    (*arriving, 1, ACTIVITY_SUBTYPE_CONVERSION_IN),
                ]
                .into_iter()
                .map(|(record, index, subtype)| {
                    let source_id = row_source_id(record, index);
                    let (Some(symbol), Some(date), Some(units)) = (
                        security_symbol(record),
                        record_datetime(record, &date_fields),
                        quantity(record),
                    ) else {
                        return None;
                    };
                    let mut activity = base_activity(
                        record,
                        account_id,
                        format!("ibkr-{account_id}-{source_id}"),
                        Some(&source_id),
                        ACTIVITY_TYPE_ADJUSTMENT,
                        record.get("type").unwrap_or("Corporate action"),
                        date,
                    );
                    activity.subtype = Some(subtype.to_string());
                    activity.units = float(units.abs());
                    activity.symbol = Some(symbol);
                    activity.source_group_id = Some(group.clone());
                    activity.needs_review = true;
                    Some(MappedRecord::Activity(Box::new(activity)))
                })
                .collect::<Option<Vec<_>>>();
                if let Some(legs) = legs {
                    return legs;
                }
            }
        }
    }

    rows.iter()
        .enumerate()
        .map(|(index, record)| {
            let source_id = row_source_id(record, index);
            let Some(date) = record_datetime(record, &date_fields) else {
                return skipped("Incomplete corporate action");
            };
            let units = quantity(record);
            let cash = proceeds(record).or_else(|| nonzero_decimal(record, "amount"));
            let value = nonzero_decimal(record, "value");
            // A stock dividend (`SD`) pays the dividend in shares: income at IBKR's
            // value, not a transfer, which would count as money entering the account.
            let stock_dividend = record
                .get("type")
                .is_some_and(|kind| kind.eq_ignore_ascii_case("SD"));
            let activity_type = match (units, cash) {
                (Some(units), None)
                    if stock_dividend && units > Decimal::ZERO && value.is_some() =>
                {
                    ACTIVITY_TYPE_DIVIDEND
                }
                (Some(units), Some(cash)) if units < Decimal::ZERO && cash > Decimal::ZERO => {
                    ACTIVITY_TYPE_SELL
                }
                (Some(units), Some(cash)) if units > Decimal::ZERO && cash < Decimal::ZERO => {
                    ACTIVITY_TYPE_BUY
                }
                (Some(units), _) if units > Decimal::ZERO => ACTIVITY_TYPE_TRANSFER_IN,
                (Some(_), _) => ACTIVITY_TYPE_TRANSFER_OUT,
                (None, Some(cash)) if cash > Decimal::ZERO => ACTIVITY_TYPE_CREDIT,
                (None, Some(_)) => ACTIVITY_TYPE_FEE,
                (None, None) => return skipped("Corporate action without quantity"),
            };
            let mut activity = base_activity(
                record,
                account_id,
                format!("ibkr-{account_id}-{source_id}"),
                Some(&source_id),
                activity_type,
                record.get("type").unwrap_or("Corporate action"),
                date,
            );
            activity.needs_review = activity_type != ACTIVITY_TYPE_DIVIDEND;
            if activity_type == ACTIVITY_TYPE_DIVIDEND {
                activity.subtype = Some(ACTIVITY_SUBTYPE_DIVIDEND_IN_KIND.to_string());
                activity.amount = value.and_then(|value| float(value.abs()));
            }
            match units {
                Some(units) => {
                    let Some(symbol) = security_symbol(record) else {
                        return skipped("Incomplete corporate action");
                    };
                    activity.units = float(units.abs());
                    // Cash paid or received prices the units; otherwise IBKR's value does.
                    activity.price = cash
                        .or_else(|| nonzero_decimal(record, "value"))
                        .and_then(|amount| float((amount / units).abs()));
                    activity.symbol = Some(symbol);
                }
                None => activity.amount = cash.and_then(|cash| float(cash.abs())),
            }
            MappedRecord::Activity(Box::new(activity))
        })
        .collect()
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

    fn one(mut mapped: Vec<MappedRecord>) -> MappedRecord {
        assert_eq!(mapped.len(), 1, "{mapped:?}");
        mapped.remove(0)
    }

    fn activities(mapped: Vec<MappedRecord>) -> Vec<AccountUniversalActivity> {
        mapped.into_iter().map(activity).collect()
    }

    fn currency_of(activity: &AccountUniversalActivity) -> Option<&str> {
        activity.currency.as_ref().and_then(|c| c.code.as_deref())
    }

    /// The `<Trade>` records of a realistic Flex XML fragment.
    fn trades(xml: &str) -> Vec<FlexRecord> {
        let document = format!(
            r#"<FlexQueryResponse><FlexStatements count="1"><FlexStatement accountId="U1"><Trades>{xml}</Trades></FlexStatement></FlexStatements></FlexQueryResponse>"#
        );
        match super::super::parser::parse_statement_document(&document).unwrap() {
            super::super::parser::FlexDocument::Statements(mut statements) => {
                statements.remove(0).trades
            }
            other => panic!("expected a statement, got {other:?}"),
        }
    }

    #[test]
    fn currency_conversion_moves_both_currencies_and_charges_its_commission() {
        // Bought 10,000 EUR for 10,856.30 USD; commission 2 USD.
        let records = trades(
            r#"<Trade accountId="U1" currency="USD" assetCategory="CASH" symbol="EUR.USD" description="EUR.USD" conid="12087792" transactionID="501" tradeID="401" dateTime="20260302;101500" tradeDate="20260302" quantity="10000" tradePrice="1.08563" proceeds="-10856.3" taxes="0" ibCommission="-2" ibCommissionCurrency="USD" buySell="BUY" levelOfDetail="EXECUTION" />"#,
        );
        let mapped = activities(map_trade(&records[0], "U1"));
        assert_eq!(mapped.len(), 3);
        let (out, into, fee) = (&mapped[0], &mapped[1], &mapped[2]);

        assert_eq!(
            out.activity_type.as_deref(),
            Some(ACTIVITY_TYPE_TRANSFER_OUT)
        );
        assert_eq!(currency_of(out), Some("USD"));
        assert_eq!(out.amount, Some(10856.3));
        assert_eq!(
            into.activity_type.as_deref(),
            Some(ACTIVITY_TYPE_TRANSFER_IN)
        );
        assert_eq!(currency_of(into), Some("EUR"));
        assert_eq!(into.amount, Some(10000.0));
        for leg in [out, into] {
            assert!(leg.symbol.is_none());
            assert_eq!(leg.source_group_id.as_deref(), Some("ibkr-U1-501"));
            let flow = leg.mapping_metadata.as_ref().and_then(|m| m.flow.as_ref());
            assert_eq!(flow.and_then(|f| f.is_external), Some(false));
        }
        assert_ne!(out.id, into.id);
        assert_ne!(out.source_record_id, into.source_record_id);

        assert_eq!(fee.activity_type.as_deref(), Some(ACTIVITY_TYPE_FEE));
        assert_eq!(currency_of(fee), Some("USD"));
        assert_eq!(fee.amount, Some(2.0));
        assert_eq!(fee.id.as_deref(), Some("ibkr-U1-501-commission"));
    }

    #[test]
    fn selling_the_first_currency_reverses_the_legs() {
        let records = trades(
            r#"<Trade currency="CHF" assetCategory="CASH" symbol="USD.CHF" transactionID="9" dateTime="20260401;090000" quantity="-2500" tradePrice="0.8812" proceeds="2203" ibCommission="-1.73" ibCommissionCurrency="EUR" buySell="SELL" />"#,
        );
        let mapped = activities(map_trade(&records[0], "U1"));
        assert_eq!(currency_of(&mapped[0]), Some("USD"));
        assert_eq!(mapped[0].amount, Some(2500.0));
        assert_eq!(currency_of(&mapped[1]), Some("CHF"));
        assert_eq!(mapped[1].amount, Some(2203.0));
        assert_eq!(currency_of(&mapped[2]), Some("EUR"));
        assert_eq!(mapped[2].amount, Some(1.73));
    }

    #[test]
    fn trade_taxes_join_the_commission_in_the_trade_currency() {
        // French FTT on a Paris buy: commission 3 EUR, tax 2.41 EUR.
        let records = trades(
            r#"<Trade currency="EUR" assetCategory="STK" symbol="MC" listingExchange="SBF" transactionID="77" tradeID="66" dateTime="20260210;100000" quantity="1" tradePrice="803.5" proceeds="-803.5" taxes="-2.41" ibCommission="-3" ibCommissionCurrency="EUR" buySell="BUY" levelOfDetail="EXECUTION" />"#,
        );
        let mapped = activity(one(map_trade(&records[0], "U1")));
        assert_eq!(mapped.fee, Some(5.41));
        assert_eq!(mapped.external_reference_id.as_deref(), Some("66"));
        assert!(!mapped.needs_review);
    }

    #[test]
    fn a_commission_in_another_currency_is_a_separate_fee() {
        let records = trades(
            r#"<Trade currency="GBP" assetCategory="STK" symbol="VOD" listingExchange="LSE" transactionID="80" dateTime="20260211;100000" quantity="1000" tradePrice="0.7" taxes="-3.5" ibCommission="-4" ibCommissionCurrency="USD" buySell="BUY" />"#,
        );
        let mapped = activities(map_trade(&records[0], "U1"));
        assert_eq!(mapped.len(), 2);
        assert_eq!(mapped[0].activity_type.as_deref(), Some(ACTIVITY_TYPE_BUY));
        // Only the stamp duty stays on the trade, in GBP.
        assert_eq!(mapped[0].fee, Some(3.5));
        assert_eq!(mapped[1].activity_type.as_deref(), Some(ACTIVITY_TYPE_FEE));
        assert_eq!(currency_of(&mapped[1]), Some("USD"));
        assert_eq!(mapped[1].amount, Some(4.0));
        assert_eq!(
            mapped[1].source_record_id.as_deref(),
            Some("U1:80:commission")
        );
    }

    #[test]
    fn maps_transaction_tax_rows() {
        let tax = FlexRecord::from_pairs([
            ("currency", "EUR"),
            ("symbol", "MC"),
            ("date", "20260210"),
            ("taxDescription", "French Daily Trade Charge Tax"),
            ("taxAmount", "-2.41"),
            // IBKR spells it `tradeId` in this section.
            ("tradeId", "66"),
        ]);
        let mapped = activity(map_transaction_tax(&tax, "U1"));
        assert_eq!(mapped.activity_type.as_deref(), Some(ACTIVITY_TYPE_TAX));
        assert_eq!(mapped.amount, Some(2.41));
        assert_eq!(
            mapped.id.as_deref(),
            Some("ibkr-U1-66-FrenchDailyTradeChargeTax")
        );
    }

    fn corporate_actions(xml: &str) -> Vec<FlexRecord> {
        let document = format!(
            r#"<FlexQueryResponse><FlexStatements count="1"><FlexStatement accountId="U1"><CorporateActions>{xml}</CorporateActions></FlexStatement></FlexStatements></FlexQueryResponse>"#
        );
        match super::super::parser::parse_statement_document(&document).unwrap() {
            super::super::parser::FlexDocument::Statements(mut statements) => {
                statements.remove(0).corporate_actions
            }
            other => panic!("expected a statement, got {other:?}"),
        }
    }

    #[test]
    fn forward_split_reads_its_ratio_from_the_description() {
        let records = corporate_actions(
            r#"<CorporateAction accountId="U1" currency="USD" assetCategory="STK" symbol="NVDA" conid="4815747" listingExchange="NASDAQ" description="NVDA(US67066G1040) SPLIT 10 FOR 1 (NVDA, NVIDIA CORP, US67066G1040)" dateTime="20240607;202500" reportDate="20240610" quantity="90" amount="0" proceeds="0" value="10945.8" type="FS" actionID="135209382" transactionID="2710000001" levelOfDetail="DETAIL" />"#,
        );
        let refs: Vec<&FlexRecord> = records.iter().collect();
        let mapped = activity(one(map_corporate_action(&refs, "U1", "135209382")));
        assert_eq!(mapped.activity_type.as_deref(), Some(ACTIVITY_TYPE_SPLIT));
        assert_eq!(mapped.amount, Some(10.0));
        assert_eq!(mapped.units, None);
        assert_eq!(
            mapped.symbol.and_then(|s| s.symbol).as_deref(),
            Some("NVDA")
        );
        assert_eq!(mapped.id.as_deref(), Some("ibkr-U1-ca-135209382"));
    }

    #[test]
    fn reverse_split_reads_its_ratio_from_the_quantities() {
        let records = corporate_actions(
            r#"<CorporateAction currency="USD" assetCategory="STK" symbol="XYZ" description="XYZ(US0000000001) SPLIT 1 FOR 20 (XYZ, XYZ INC, US0000000002)" dateTime="20260115;202500" quantity="-200" type="RS" actionID="88" transactionID="1" />
<CorporateAction currency="USD" assetCategory="STK" symbol="XYZ" description="XYZ(US0000000002) SPLIT 1 FOR 20 (XYZ, XYZ INC, US0000000002)" dateTime="20260115;202500" quantity="10" type="RS" actionID="88" transactionID="2" />"#,
        );
        let refs: Vec<&FlexRecord> = records.iter().collect();
        let mapped = activity(one(map_corporate_action(&refs, "U1", "88")));
        assert_eq!(mapped.activity_type.as_deref(), Some(ACTIVITY_TYPE_SPLIT));
        assert_eq!(mapped.amount, Some(0.05));
    }

    #[test]
    fn symbol_change_is_a_conversion_for_review() {
        let records = corporate_actions(
            r#"<CorporateAction currency="USD" assetCategory="STK" symbol="FB" description="FB(US30303M1027) CUSIP/ISIN CHANGE TO (US30303M1027) (META, META PLATFORMS INC, US30303M1027)" dateTime="20220609;202500" quantity="-15" value="-2900" type="IC" actionID="7" transactionID="11" />
<CorporateAction currency="USD" assetCategory="STK" symbol="META" description="FB(US30303M1027) CUSIP/ISIN CHANGE TO (US30303M1027) (META, META PLATFORMS INC, US30303M1027)" dateTime="20220609;202500" quantity="15" value="2900" type="IC" actionID="7" transactionID="12" />"#,
        );
        let refs: Vec<&FlexRecord> = records.iter().collect();
        let mapped = activities(map_corporate_action(&refs, "U1", "7"));
        assert_eq!(mapped.len(), 2);
        assert_eq!(
            mapped[0].activity_type.as_deref(),
            Some(ACTIVITY_TYPE_ADJUSTMENT)
        );
        assert_eq!(
            mapped[0].subtype.as_deref(),
            Some(ACTIVITY_SUBTYPE_CONVERSION_OUT)
        );
        assert_eq!(mapped[0].units, Some(15.0));
        assert_eq!(
            mapped[1].subtype.as_deref(),
            Some(ACTIVITY_SUBTYPE_CONVERSION_IN)
        );
        assert_eq!(
            mapped[1].symbol.as_ref().and_then(|s| s.symbol.as_deref()),
            Some("META")
        );
        assert_eq!(mapped[0].source_group_id, mapped[1].source_group_id);
        assert!(mapped.iter().all(|a| a.needs_review));
    }

    #[test]
    fn cash_merger_and_spin_off_keep_ibkr_quantities_and_amounts() {
        let records = corporate_actions(
            r#"<CorporateAction currency="USD" assetCategory="STK" symbol="ATVI" description="ATVI(US00507V1098) MERGED(Acquisition) FOR USD 95.00 PER SHARE" dateTime="20231013;202500" quantity="-20" proceeds="1900" type="TC" actionID="9" transactionID="21" />"#,
        );
        let refs: Vec<&FlexRecord> = records.iter().collect();
        let sale = activity(one(map_corporate_action(&refs, "U1", "9")));
        assert_eq!(sale.activity_type.as_deref(), Some(ACTIVITY_TYPE_SELL));
        assert_eq!(sale.units, Some(20.0));
        assert_eq!(sale.price, Some(95.0));
        assert!(sale.needs_review);

        let records = corporate_actions(
            r#"<CorporateAction currency="USD" assetCategory="STK" symbol="GEHC" description="GE(US3696043013) SPIN-OFF 1 FOR 3 (GEHC, GE HEALTHCARE TECHNOLOGIES INC, US36266G1076)" dateTime="20230103;202500" quantity="5" value="290" type="SO" actionID="10" transactionID="22" />"#,
        );
        let refs: Vec<&FlexRecord> = records.iter().collect();
        let spin_off = activity(one(map_corporate_action(&refs, "U1", "10")));
        assert_eq!(
            spin_off.activity_type.as_deref(),
            Some(ACTIVITY_TYPE_TRANSFER_IN)
        );
        assert_eq!(spin_off.units, Some(5.0));
        assert_eq!(spin_off.price, Some(58.0));
        assert!(spin_off.needs_review);
    }

    #[test]
    fn stock_dividend_is_income_in_shares_not_a_transfer() {
        let records = corporate_actions(
            r#"<CorporateAction accountId="U1" currency="EUR" assetCategory="STK" symbol="AI" conid="29612135" listingExchange="SBF" description="AI(FR0000120073) STOCK DIVIDEND 1 FOR 10 (AI, AIR LIQUIDE SA, FR0000120073)" dateTime="20260605;202500" reportDate="20260608" quantity="0.0587" amount="0" proceeds="0" value="9.707806" type="SD" actionID="7001" transactionID="7002" levelOfDetail="DETAIL" />"#,
        );
        let refs: Vec<&FlexRecord> = records.iter().collect();
        let mapped = activity(one(map_corporate_action(&refs, "U1", "7001")));
        assert_eq!(
            mapped.activity_type.as_deref(),
            Some(ACTIVITY_TYPE_DIVIDEND)
        );
        assert_eq!(
            mapped.subtype.as_deref(),
            Some(ACTIVITY_SUBTYPE_DIVIDEND_IN_KIND)
        );
        assert_eq!(mapped.units, Some(0.0587));
        assert_eq!(mapped.amount, Some(9.707806));
        assert_eq!(mapped.price, Some(165.38));
        assert!(!mapped.needs_review);
    }

    #[test]
    fn maps_security_and_cash_transfers() {
        let security = FlexRecord::from_pairs([
            ("type", "ACATS"),
            ("direction", "IN"),
            ("assetCategory", "STK"),
            ("symbol", "AAPL"),
            ("currency", "USD"),
            ("date", "20260105"),
            ("quantity", "10"),
            ("transferPrice", "0"),
            ("positionAmount", "1850.5"),
            ("transactionID", "31"),
        ]);
        let mapped = activity(map_transfer(&security, "U1"));
        assert_eq!(
            mapped.activity_type.as_deref(),
            Some(ACTIVITY_TYPE_TRANSFER_IN)
        );
        assert_eq!(mapped.units, Some(10.0));
        assert_eq!(mapped.price, Some(185.05));
        assert!(mapped.symbol.is_some());

        let cash = FlexRecord::from_pairs([
            ("type", "INTERNAL"),
            ("direction", "OUT"),
            ("assetCategory", "CASH"),
            ("symbol", "--"),
            ("currency", "EUR"),
            ("date", "20260106"),
            ("cashTransfer", "-500"),
            ("transactionID", "32"),
        ]);
        let mapped = activity(map_transfer(&cash, "U1"));
        assert_eq!(
            mapped.activity_type.as_deref(),
            Some(ACTIVITY_TYPE_TRANSFER_OUT)
        );
        assert_eq!(mapped.amount, Some(500.0));
        assert!(mapped.symbol.is_none());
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
        let mapped = activity(one(map_trade(&record, "U1111111")));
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
    fn fractional_trade_cash_comes_from_ibkr_proceeds_not_rounded_price() {
        // 0.6103 × 77.04 = 47.017512, which a cent-rounded total would make 47.02.
        let buy = FlexRecord::from_pairs([
            ("symbol", "CIBR"),
            ("currency", "USD"),
            ("dateTime", "20251010;153000"),
            ("quantity", "0.6103"),
            ("tradePrice", "77.04"),
            ("proceeds", "-47.017512"),
            ("ibCommission", "-0.470188547"),
            ("ibCommissionCurrency", "USD"),
            ("buySell", "BUY"),
            ("transactionID", "1"),
        ]);
        let mapped = activity(one(map_trade(&buy, "U1")));
        assert_eq!(mapped.amount, Some(47.487700547));
        assert_eq!(mapped.fee, Some(0.470188547));

        let sell = FlexRecord::from_pairs([
            ("symbol", "CIBR"),
            ("currency", "USD"),
            ("dateTime", "20251011;153000"),
            ("quantity", "-0.6103"),
            ("tradePrice", "78"),
            ("proceeds", "47.6034"),
            ("ibCommission", "-0.35"),
            ("buySell", "SELL"),
            ("transactionID", "2"),
        ]);
        let mapped = activity(one(map_trade(&sell, "U1")));
        assert_eq!(mapped.amount, Some(47.2534));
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
        let mapped = activity(one(map_trade(&record, "U1")));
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
        let mapped = activity(one(map_trade(&record, "U1")));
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
        // A conversion without its price or proceeds cannot be booked exactly.
        assert_eq!(
            skipped_label(one(map_trade(&fx, "U1"))),
            "Incomplete currency conversion"
        );
        let future = FlexRecord::from_pairs(base.into_iter().chain([("assetCategory", "FUT")]));
        assert_eq!(skipped_label(one(map_trade(&future, "U1"))), "Trade (FUT)");

        let summary = FlexRecord::from_pairs(base.into_iter().chain([("levelOfDetail", "ORDER")]));
        assert_eq!(
            skipped_label(one(map_trade(&summary, "U1"))),
            "Trade summary row"
        );

        let cancel = FlexRecord::from_pairs(base.into_iter().chain([("buySell", "SELL (Ca.)")]));
        assert_eq!(
            skipped_label(one(map_trade(&cancel, "U1"))),
            "Trade cancellation"
        );

        let no_id = FlexRecord::from_pairs([("symbol", "AAPL"), ("tradeDate", "20260101")]);
        assert_eq!(
            skipped_label(one(map_trade(&no_id, "U1"))),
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
        // A refunded fee brings cash back: a credit, not a second fee.
        assert_eq!(
            fee_refund.activity_type.as_deref(),
            Some(ACTIVITY_TYPE_CREDIT)
        );
        assert_eq!(fee_refund.subtype.as_deref(), Some(ACTIVITY_SUBTYPE_REFUND));
        assert_eq!(fee_refund.amount, Some(3.0));
        assert!(fee_refund.needs_review);

        let tax_refund = activity(map_cash_transaction(
            &record("Withholding Tax", "0.5"),
            "U1",
        ));
        assert_eq!(
            tax_refund.activity_type.as_deref(),
            Some(ACTIVITY_TYPE_CREDIT)
        );

        // A reversed dividend takes cash away: a fee, not a second dividend.
        let dividend_reversal = activity(map_cash_transaction(&record("Dividends", "-4"), "U1"));
        assert_eq!(
            dividend_reversal.activity_type.as_deref(),
            Some(ACTIVITY_TYPE_FEE)
        );
        assert_eq!(dividend_reversal.amount, Some(4.0));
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
