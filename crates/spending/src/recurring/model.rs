use chrono::{Months, NaiveDate};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecurringPayment {
    pub id: String,
    pub name: String,
    pub account_id: String,
    pub is_income: bool,
    /// In the account's currency.
    pub amount: Decimal,
    pub taxonomy_id: Option<String>,
    pub category_id: Option<String>,
    pub person_ids: Vec<String>,
    pub interval_months: u32,
    /// Due dates are counted from this day.
    pub anchor_date: NaiveDate,
    /// `None` once the last payment is recorded.
    pub next_due_date: Option<NaiveDate>,
    pub end_date: Option<NaiveDate>,
    /// Recorded by itself on its date; otherwise the user confirms the amount.
    pub auto_record: bool,
}

impl RecurringPayment {
    /// The first due date after `date`, or `None` past the end date.
    pub fn due_date_after(&self, date: NaiveDate) -> Option<NaiveDate> {
        // Counting from the anchor, not from the previous date, brings a payment of
        // the 31st back to the 31st after February.
        (0u32..)
            .map_while(|n| {
                let months = n.checked_mul(self.interval_months.max(1))?;
                self.anchor_date.checked_add_months(Months::new(months))
            })
            .find(|due| *due > date)
            .filter(|due| self.end_date.is_none_or(|end| *due <= end))
    }

    /// Due dates not recorded yet, up to `until` included.
    pub fn due_dates_until(&self, until: NaiveDate) -> impl Iterator<Item = NaiveDate> + '_ {
        std::iter::successors(self.next_due_date, |date| self.due_date_after(*date))
            .take_while(move |date| *date <= until)
    }
}

/// What the user declares, for a new payment or to replace an existing one.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecurringPaymentInput {
    pub name: String,
    pub account_id: String,
    pub is_income: bool,
    pub amount: Decimal,
    pub taxonomy_id: Option<String>,
    pub category_id: Option<String>,
    #[serde(default)]
    pub person_ids: Vec<String>,
    pub interval_months: u32,
    pub next_due_date: NaiveDate,
    /// The first payment, when it is already recorded and `next_due_date` follows it.
    #[serde(default)]
    pub anchor_date: Option<NaiveDate>,
    pub end_date: Option<NaiveDate>,
    pub auto_record: bool,
}

/// A due date not recorded yet, in the base currency.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedPayment {
    pub payment_id: String,
    pub date: NaiveDate,
    pub is_income: bool,
    pub taxonomy_id: Option<String>,
    pub category_id: Option<String>,
    pub amount: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordedPayments {
    pub recorded: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn payment(anchor: &str, interval_months: u32) -> RecurringPayment {
        RecurringPayment {
            id: "p".into(),
            name: "Phone".into(),
            account_id: "bank".into(),
            is_income: false,
            amount: Decimal::TEN,
            taxonomy_id: None,
            category_id: None,
            person_ids: Vec::new(),
            interval_months,
            anchor_date: day(anchor),
            next_due_date: Some(day(anchor)),
            end_date: None,
            auto_record: true,
        }
    }

    #[test]
    fn a_payment_of_the_31st_comes_back_to_the_31st() {
        let dates: Vec<_> = payment("2027-01-31", 1)
            .due_dates_until(day("2027-04-30"))
            .collect();
        assert_eq!(
            dates,
            ["2027-01-31", "2027-02-28", "2027-03-31", "2027-04-30"].map(day)
        );
    }

    #[test]
    fn due_dates_stop_at_the_end_date() {
        let mut quarterly = payment("2027-01-15", 3);
        quarterly.end_date = Some(day("2027-07-15"));
        let dates: Vec<_> = quarterly.due_dates_until(day("2028-12-31")).collect();
        assert_eq!(dates, ["2027-01-15", "2027-04-15", "2027-07-15"].map(day));
        assert_eq!(quarterly.due_date_after(day("2027-07-15")), None);
    }
}
