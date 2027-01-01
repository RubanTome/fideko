use std::sync::Arc;

use anyhow::Result;
use chrono::{Months, NaiveDate};
use rust_decimal::Decimal;
use wealthfolio_core::accounts::AccountRepositoryTrait;
use wealthfolio_core::fx::FxServiceTrait;
use wealthfolio_core::utils::time_utils::{parse_user_timezone_or_default, user_today};

use super::model::{PlannedPayment, RecordedPayments, RecurringPayment, RecurringPaymentInput};
use super::traits::{PaymentRecorder, RecurringPaymentsRepositoryTrait};
use crate::activity_classification::decimal_to_f64;
use crate::error::SpendingError;
use crate::settings::SpendingSettingsService;

/// A first payment further back would fill the accounts with old entries.
const MAX_MONTHS_BACK: u32 = 12;

pub struct RecurringPaymentsService {
    repo: Arc<dyn RecurringPaymentsRepositoryTrait>,
    recorder: Arc<dyn PaymentRecorder>,
    accounts: Arc<dyn AccountRepositoryTrait>,
    settings: Arc<SpendingSettingsService>,
    fx: Arc<dyn FxServiceTrait>,
    /// Two open windows ask to record at the same time.
    recording: tokio::sync::Mutex<()>,
}

impl RecurringPaymentsService {
    pub fn new(
        repo: Arc<dyn RecurringPaymentsRepositoryTrait>,
        recorder: Arc<dyn PaymentRecorder>,
        accounts: Arc<dyn AccountRepositoryTrait>,
        settings: Arc<SpendingSettingsService>,
        fx: Arc<dyn FxServiceTrait>,
    ) -> Self {
        Self {
            repo,
            recorder,
            accounts,
            settings,
            fx,
            recording: tokio::sync::Mutex::new(()),
        }
    }

    pub async fn list(&self) -> Result<Vec<RecurringPayment>> {
        self.repo.list().await
    }

    pub async fn create(
        &self,
        input: RecurringPaymentInput,
        timezone: &str,
    ) -> Result<RecurringPayment> {
        let account_ids = self.settings.get().await?.account_ids;
        let input = validate(input, &account_ids, today(timezone))?;
        let anchor = input.anchor_date.unwrap_or(input.next_due_date);
        self.repo
            .save(from_input(uuid::Uuid::new_v4().to_string(), input, anchor))
            .await
    }

    pub async fn update(
        &self,
        id: &str,
        input: RecurringPaymentInput,
        timezone: &str,
    ) -> Result<RecurringPayment> {
        let _guard = self.recording.lock().await;
        let existing = self.find(id).await?;
        let account_ids = self.settings.get().await?.account_ids;
        let input = validate(input, &account_ids, today(timezone))?;
        let same_schedule = existing.next_due_date == Some(input.next_due_date)
            && existing.interval_months == input.interval_months;
        let anchor = if same_schedule {
            existing.anchor_date
        } else {
            input.next_due_date
        };
        self.repo.save(from_input(existing.id, input, anchor)).await
    }

    pub async fn delete(&self, id: &str) -> Result<()> {
        let _guard = self.recording.lock().await;
        self.repo.delete(id).await
    }

    /// Records every automatic payment that is due, missed dates included.
    pub async fn record_due(&self, timezone: &str) -> Result<RecordedPayments> {
        let _guard = self.recording.lock().await;
        let settings = self.settings.get().await?;
        if !settings.enabled {
            return Ok(RecordedPayments::default());
        }
        let today = today(timezone);
        let mut recorded = 0;
        for mut payment in self.repo.list().await? {
            if !payment.auto_record || !settings.account_ids.contains(&payment.account_id) {
                continue;
            }
            while let Some(due) = payment.next_due_date.filter(|due| *due <= today) {
                // One payment that fails must not hold back the others.
                match self.record_and_advance(payment.clone(), due, None).await {
                    Ok(next) => payment = next,
                    Err(e) => {
                        log::warn!("Recurring payment not recorded: {e}");
                        break;
                    }
                }
                recorded += 1;
            }
        }
        Ok(RecordedPayments { recorded })
    }

    /// Records the payment due on `due_date`, with the amount the user confirmed.
    pub async fn confirm(
        &self,
        id: &str,
        due_date: NaiveDate,
        amount: Decimal,
        timezone: &str,
    ) -> Result<RecurringPayment> {
        let _guard = self.recording.lock().await;
        ensure_positive(amount)?;
        if due_date > today(timezone) {
            return Err(invalid("This payment is not due yet"));
        }
        let payment = self.find_due(id, due_date).await?;
        self.record_and_advance(payment, due_date, Some(amount))
            .await
    }

    /// Moves on to the next due date without recording this one.
    pub async fn skip(&self, id: &str, due_date: NaiveDate) -> Result<RecurringPayment> {
        let _guard = self.recording.lock().await;
        let payment = self.find_due(id, due_date).await?;
        self.advance(payment, due_date).await
    }

    /// Payments still to come between two dates, in `base_currency`. One without an
    /// exchange rate is left out, as in the reports.
    pub async fn planned(
        &self,
        start: NaiveDate,
        end: NaiveDate,
        base_currency: &str,
        timezone: &str,
    ) -> Result<Vec<PlannedPayment>> {
        let settings = self.settings.get().await?;
        let today = today(timezone);
        let mut planned = Vec::new();
        for payment in self.repo.list().await? {
            if !settings.account_ids.contains(&payment.account_id) {
                continue;
            }
            let account = self.accounts.get_by_id(&payment.account_id)?;
            let Some(amount) = crate::fx::convert(
                self.fx.as_ref(),
                payment.amount,
                &account.currency,
                base_currency,
                today,
            ) else {
                continue;
            };
            planned.extend(
                payment
                    .due_dates_until(end)
                    .filter(|date| *date >= start)
                    .map(|date| PlannedPayment {
                        payment_id: payment.id.clone(),
                        date,
                        is_income: payment.is_income,
                        taxonomy_id: payment.taxonomy_id.clone(),
                        category_id: payment.category_id.clone(),
                        amount: decimal_to_f64(amount),
                    }),
            );
        }
        planned.sort_by_key(|payment| payment.date);
        Ok(planned)
    }

    async fn record_and_advance(
        &self,
        payment: RecurringPayment,
        due: NaiveDate,
        amount: Option<Decimal>,
    ) -> Result<RecurringPayment> {
        self.recorder
            .record(&payment, due, amount.unwrap_or(payment.amount))
            .await?;
        self.advance(payment, due).await
    }

    async fn advance(
        &self,
        mut payment: RecurringPayment,
        due: NaiveDate,
    ) -> Result<RecurringPayment> {
        payment.next_due_date = payment.due_date_after(due);
        self.repo.save(payment).await
    }

    async fn find(&self, id: &str) -> Result<RecurringPayment> {
        self.repo.get(id).await?.ok_or_else(|| {
            SpendingError::NotFound {
                entity: "Recurring payment",
                id: id.to_string(),
            }
            .into()
        })
    }

    /// The caller names the date it saw, so a second click cannot act on the next one.
    async fn find_due(&self, id: &str, due_date: NaiveDate) -> Result<RecurringPayment> {
        let payment = self.find(id).await?;
        if payment.next_due_date != Some(due_date) {
            return Err(invalid("This payment was already handled"));
        }
        Ok(payment)
    }
}

fn today(timezone: &str) -> NaiveDate {
    user_today(parse_user_timezone_or_default(timezone))
}

fn invalid(message: &str) -> anyhow::Error {
    SpendingError::InvalidInput {
        message: message.to_string(),
    }
    .into()
}

fn ensure_positive(amount: Decimal) -> Result<()> {
    if amount <= Decimal::ZERO {
        return Err(invalid("The amount must be above zero"));
    }
    Ok(())
}

fn validate(
    mut input: RecurringPaymentInput,
    spending_account_ids: &[String],
    today: NaiveDate,
) -> Result<RecurringPaymentInput> {
    input.name = input.name.trim().to_string();
    if input.name.is_empty() {
        return Err(invalid("A recurring payment needs a name"));
    }
    ensure_positive(input.amount)?;
    if !(1..=120).contains(&input.interval_months) {
        return Err(invalid("The interval must be between 1 and 120 months"));
    }
    if !spending_account_ids.contains(&input.account_id) {
        return Err(invalid("The account is not part of spending"));
    }
    if input.end_date.is_some_and(|end| end < input.next_due_date) {
        return Err(invalid("The end date is before the next payment"));
    }
    if input
        .anchor_date
        .is_some_and(|anchor| anchor > input.next_due_date)
    {
        return Err(invalid("The first payment is after the next one"));
    }
    if today
        .checked_sub_months(Months::new(MAX_MONTHS_BACK))
        .is_some_and(|oldest| input.next_due_date < oldest)
    {
        return Err(invalid("The next payment is more than a year ago"));
    }
    Ok(input)
}

fn from_input(id: String, input: RecurringPaymentInput, anchor: NaiveDate) -> RecurringPayment {
    RecurringPayment {
        id,
        name: input.name,
        account_id: input.account_id,
        is_income: input.is_income,
        amount: input.amount,
        taxonomy_id: input.taxonomy_id,
        category_id: input.category_id,
        person_ids: input.person_ids,
        interval_months: input.interval_months,
        anchor_date: anchor,
        next_due_date: Some(input.next_due_date),
        end_date: input.end_date,
        auto_record: input.auto_record,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(next: &str) -> RecurringPaymentInput {
        RecurringPaymentInput {
            name: " Phone ".into(),
            account_id: "bank".into(),
            is_income: false,
            amount: Decimal::TEN,
            taxonomy_id: None,
            category_id: None,
            person_ids: Vec::new(),
            interval_months: 1,
            next_due_date: next.parse().unwrap(),
            anchor_date: None,
            end_date: None,
            auto_record: true,
        }
    }

    #[test]
    fn validation_cleans_the_name_and_rejects_impossible_payments() {
        let accounts = ["bank".to_string()];
        let today = "2027-01-10".parse().unwrap();
        let check = |input| validate(input, &accounts, today);
        let next = || input("2027-02-01");

        assert_eq!(check(next()).unwrap().name, "Phone");
        let impossible = [
            RecurringPaymentInput {
                name: "  ".into(),
                ..next()
            },
            RecurringPaymentInput {
                amount: Decimal::ZERO,
                ..next()
            },
            RecurringPaymentInput {
                interval_months: 0,
                ..next()
            },
            RecurringPaymentInput {
                account_id: "other".into(),
                ..next()
            },
            RecurringPaymentInput {
                end_date: "2027-01-31".parse().ok(),
                ..next()
            },
            input("2026-01-09"),
        ];
        for payment in impossible {
            assert!(check(payment).is_err());
        }
    }
}
