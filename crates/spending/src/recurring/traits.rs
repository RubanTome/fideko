use anyhow::Result;
use async_trait::async_trait;
use chrono::NaiveDate;
use rust_decimal::Decimal;

use super::model::RecurringPayment;

#[async_trait]
pub trait RecurringPaymentsRepositoryTrait: Send + Sync {
    /// Everything declared, the next due first and the finished ones last.
    async fn list(&self) -> Result<Vec<RecurringPayment>>;
    async fn get(&self, id: &str) -> Result<Option<RecurringPayment>>;
    /// Inserts the payment, or replaces the one with its id.
    async fn save(&self, payment: RecurringPayment) -> Result<RecurringPayment>;
    /// Entries already recorded are kept.
    async fn delete(&self, id: &str) -> Result<()>;
}

/// Turns one due date into an entry. Recording the same due date again must not
/// create a second one.
#[async_trait]
pub trait PaymentRecorder: Send + Sync {
    async fn record(
        &self,
        payment: &RecurringPayment,
        due_date: NaiveDate,
        amount: Decimal,
    ) -> Result<()>;
}
