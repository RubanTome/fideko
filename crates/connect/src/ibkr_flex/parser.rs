//! Reads the XML documents returned by the IBKR Flex Web Service.
//!
//! Flex statements carry every field as an XML attribute (`<Trade symbol="AAPL" .../>`),
//! so each record is kept as a plain attribute map and interpreted by `mapping`.

use std::collections::HashMap;

use super::error::{IbkrFlexError, Result};

/// One Flex record (a `<Trade>` or `<CashTransaction>`): its attributes by name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FlexRecord {
    attributes: HashMap<String, String>,
}

impl FlexRecord {
    #[cfg(test)]
    pub fn from_pairs<'a>(pairs: impl IntoIterator<Item = (&'a str, &'a str)>) -> Self {
        Self {
            attributes: pairs
                .into_iter()
                .map(|(key, value)| (key.to_string(), value.to_string()))
                .collect(),
        }
    }

    /// The trimmed attribute value, or `None` when it is missing or blank.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.attributes
            .get(name)
            .map(|value| value.trim())
            .filter(|value| !value.is_empty())
    }

    fn from_node(node: roxmltree::Node<'_, '_>) -> Self {
        Self {
            attributes: node
                .attributes()
                .map(|attribute| (attribute.name().to_string(), attribute.value().to_string()))
                .collect(),
        }
    }
}

/// The statement of one IBKR account.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FlexStatement {
    pub account_id: String,
    pub from_date: Option<String>,
    pub to_date: Option<String>,
    pub trades: Vec<FlexRecord>,
    pub cash_transactions: Vec<FlexRecord>,
    /// `<CorporateActions>`: splits, mergers, spin-offs, symbol changes.
    pub corporate_actions: Vec<FlexRecord>,
    /// `<Transfers>`: securities and cash moved in or out of the account.
    pub transfers: Vec<FlexRecord>,
    /// `<TransactionTaxes>` (Transaction Fees in the Activity Statement).
    pub transaction_taxes: Vec<FlexRecord>,
    /// `<CashReport>` rows, or `None` when the query does not include the section.
    pub cash_report: Option<Vec<FlexRecord>>,
    /// `<OpenPositions>` rows, or `None` when the query does not include the section.
    pub open_positions: Option<Vec<FlexRecord>>,
}

/// Answer to a `SendRequest` call, or to a `GetStatement` call that is not ready.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FlexServiceResponse {
    /// The report is being generated; fetch it with this reference code.
    Accepted {
        reference_code: String,
        url: Option<String>,
    },
    /// IBKR refused or has not finished the request.
    Failed {
        code: Option<String>,
        message: Option<String>,
    },
}

/// What a `GetStatement` call returned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FlexDocument {
    Statements(Vec<FlexStatement>),
    Service(FlexServiceResponse),
}

fn parse_document(xml: &str) -> Result<roxmltree::Document<'_>> {
    roxmltree::Document::parse(xml).map_err(|_| IbkrFlexError::NotXml)
}

fn child_text<'a>(node: roxmltree::Node<'a, '_>, name: &str) -> Option<String> {
    node.children()
        .find(|child| child.has_tag_name(name))
        .and_then(|child| child.text())
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

fn parse_service_node(node: roxmltree::Node<'_, '_>) -> FlexServiceResponse {
    let status = child_text(node, "Status").unwrap_or_default();
    let reference_code = child_text(node, "ReferenceCode");
    match reference_code {
        Some(reference_code) if status.eq_ignore_ascii_case("Success") => {
            FlexServiceResponse::Accepted {
                reference_code,
                url: child_text(node, "Url"),
            }
        }
        _ => FlexServiceResponse::Failed {
            code: child_text(node, "ErrorCode"),
            message: child_text(node, "ErrorMessage"),
        },
    }
}

/// Parse the answer to a `SendRequest` call.
pub fn parse_service_response(xml: &str) -> Result<FlexServiceResponse> {
    let document = parse_document(xml)?;
    let root = document.root_element();
    if !root.has_tag_name("FlexStatementResponse") {
        return Err(IbkrFlexError::BadResponse);
    }
    Ok(parse_service_node(root))
}

/// Parse the answer to a `GetStatement` call.
pub fn parse_statement_document(xml: &str) -> Result<FlexDocument> {
    let document = parse_document(xml)?;
    let root = document.root_element();
    if root.has_tag_name("FlexStatementResponse") {
        return Ok(FlexDocument::Service(parse_service_node(root)));
    }
    if !root.has_tag_name("FlexQueryResponse") {
        return Err(IbkrFlexError::NotXml);
    }

    let statements = root
        .descendants()
        .filter(|node| node.has_tag_name("FlexStatement"))
        .filter_map(|node| {
            let account_id = node.attribute("accountId")?.trim().to_string();
            if account_id.is_empty() {
                return None;
            }
            let records = |section: &str, record: &str| -> Vec<FlexRecord> {
                node.children()
                    .filter(|child| child.has_tag_name(section))
                    .flat_map(|child| child.children())
                    .filter(|child| child.has_tag_name(record))
                    .map(FlexRecord::from_node)
                    .collect()
            };
            // Reconciliation needs to tell "section absent" from "section empty".
            let optional_records = |section: &str, record: &str| -> Option<Vec<FlexRecord>> {
                node.children()
                    .any(|child| child.has_tag_name(section))
                    .then(|| records(section, record))
            };
            Some(FlexStatement {
                from_date: node.attribute("fromDate").map(str::to_string),
                to_date: node.attribute("toDate").map(str::to_string),
                trades: records("Trades", "Trade"),
                cash_transactions: records("CashTransactions", "CashTransaction"),
                corporate_actions: records("CorporateActions", "CorporateAction"),
                transfers: records("Transfers", "Transfer"),
                transaction_taxes: records("TransactionTaxes", "TransactionTax"),
                cash_report: optional_records("CashReport", "CashReportCurrency"),
                open_positions: optional_records("OpenPositions", "OpenPosition"),
                account_id,
            })
        })
        .collect();

    Ok(FlexDocument::Statements(statements))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_accepted_request() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<FlexStatementResponse timestamp="28 November, 2026 10:00 AM EST">
  <Status>Success</Status>
  <ReferenceCode>1234567890</ReferenceCode>
  <Url>https://ndcdyn.interactivebrokers.com/AccountManagement/FlexWebService/GetStatement</Url>
</FlexStatementResponse>"#;
        assert_eq!(
            parse_service_response(xml).unwrap(),
            FlexServiceResponse::Accepted {
                reference_code: "1234567890".into(),
                url: Some(
                    "https://ndcdyn.interactivebrokers.com/AccountManagement/FlexWebService/GetStatement"
                        .into()
                ),
            }
        );
    }

    #[test]
    fn parses_refused_request() {
        let xml = r#"<FlexStatementResponse>
  <Status>Fail</Status>
  <ErrorCode>1012</ErrorCode>
  <ErrorMessage>Token has expired.</ErrorMessage>
</FlexStatementResponse>"#;
        assert_eq!(
            parse_service_response(xml).unwrap(),
            FlexServiceResponse::Failed {
                code: Some("1012".into()),
                message: Some("Token has expired.".into()),
            }
        );
    }

    #[test]
    fn rejects_non_xml_and_foreign_documents() {
        assert!(parse_service_response("<html>").is_err());
        assert!(parse_service_response("<Other/>").is_err());
        assert!(parse_statement_document("date,symbol\n").is_err());
    }

    #[test]
    fn parses_statements_per_account() {
        let xml = r#"<FlexQueryResponse queryName="wealthfolio" type="AF">
  <FlexStatements count="2">
    <FlexStatement accountId="U1111111" fromDate="20260101" toDate="20261127">
      <Trades>
        <Trade symbol="AAPL" tradeID="1" quantity="10" />
        <Trade symbol="MSFT" tradeID="2" quantity="-5" />
      </Trades>
      <CashTransactions>
        <CashTransaction type="Dividends" amount="12.5" symbol="AAPL" />
      </CashTransactions>
      <CorporateActions>
        <CorporateAction type="FS" symbol="NVDA" />
      </CorporateActions>
    </FlexStatement>
    <FlexStatement accountId="U2222222">
      <Trades />
    </FlexStatement>
  </FlexStatements>
</FlexQueryResponse>"#;
        let FlexDocument::Statements(statements) = parse_statement_document(xml).unwrap() else {
            panic!("expected statements");
        };
        assert_eq!(statements.len(), 2);
        let first = &statements[0];
        assert_eq!(first.account_id, "U1111111");
        assert_eq!(first.from_date.as_deref(), Some("20260101"));
        assert_eq!(first.trades.len(), 2);
        assert_eq!(first.trades[1].get("quantity"), Some("-5"));
        assert_eq!(first.cash_transactions[0].get("type"), Some("Dividends"));
        assert_eq!(first.corporate_actions[0].get("type"), Some("FS"));
        assert_eq!(first.cash_report, None);
        assert!(statements[1].trades.is_empty());
    }

    #[test]
    fn tells_an_empty_reconciliation_section_from_an_absent_one() {
        let xml = r#"<FlexQueryResponse><FlexStatements count="1">
    <FlexStatement accountId="U1" fromDate="20260101" toDate="20261127">
      <CashReport>
        <CashReportCurrency accountId="U1" currency="BASE_SUMMARY" levelOfDetail="BaseCurrency" endingCash="1000.5" />
        <CashReportCurrency accountId="U1" currency="EUR" levelOfDetail="Currency" endingCash="1000.5" />
      </CashReport>
      <OpenPositions />
      <TransactionTaxes>
        <TransactionTax accountId="U1" currency="EUR" taxAmount="-0.12" tradeID="5" />
      </TransactionTaxes>
      <Transfers>
        <Transfer accountId="U1" type="ACATS" direction="IN" symbol="AAPL" quantity="10" />
      </Transfers>
    </FlexStatement>
  </FlexStatements></FlexQueryResponse>"#;
        let FlexDocument::Statements(statements) = parse_statement_document(xml).unwrap() else {
            panic!("expected statements");
        };
        let statement = &statements[0];
        assert_eq!(statement.cash_report.as_ref().map(Vec::len), Some(2));
        assert_eq!(statement.open_positions, Some(Vec::new()));
        assert_eq!(
            statement.transaction_taxes[0].get("taxAmount"),
            Some("-0.12")
        );
        assert_eq!(statement.transfers[0].get("direction"), Some("IN"));
    }

    #[test]
    fn statement_poll_can_report_generation_in_progress() {
        let xml = r#"<FlexStatementResponse><Status>Warn</Status><ErrorCode>1019</ErrorCode>
<ErrorMessage>Statement generation in progress. Please try again shortly.</ErrorMessage></FlexStatementResponse>"#;
        assert_eq!(
            parse_statement_document(xml).unwrap(),
            FlexDocument::Service(FlexServiceResponse::Failed {
                code: Some("1019".into()),
                message: Some("Statement generation in progress. Please try again shortly.".into()),
            })
        );
    }

    #[test]
    fn blank_attributes_read_as_missing() {
        let record = FlexRecord::from_pairs([("symbol", "  "), ("currency", " USD ")]);
        assert_eq!(record.get("symbol"), None);
        assert_eq!(record.get("currency"), Some("USD"));
        assert_eq!(record.get("absent"), None);
    }
}
