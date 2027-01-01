use std::sync::Arc;

use anyhow::Result;
use async_trait::async_trait;
use chrono::NaiveDate;
use rust_decimal::Decimal;
use wealthfolio_core::accounts::AccountRepositoryTrait;
use wealthfolio_core::activities::{ActivityServiceTrait, NewActivity};

use super::model::RecurringPayment;
use super::traits::PaymentRecorder;
use crate::cash_activities::CashActivityService;
use crate::people::PeopleRepositoryTrait;

/// Records a due payment as an ordinary cash activity, with its category and people.
pub struct ActivityPaymentRecorder {
    activities: Arc<dyn ActivityServiceTrait>,
    accounts: Arc<dyn AccountRepositoryTrait>,
    cash_activities: Arc<CashActivityService>,
    people: Arc<dyn PeopleRepositoryTrait>,
}

impl ActivityPaymentRecorder {
    pub fn new(
        activities: Arc<dyn ActivityServiceTrait>,
        accounts: Arc<dyn AccountRepositoryTrait>,
        cash_activities: Arc<CashActivityService>,
        people: Arc<dyn PeopleRepositoryTrait>,
    ) -> Self {
        Self {
            activities,
            accounts,
            cash_activities,
            people,
        }
    }
}

#[async_trait]
impl PaymentRecorder for ActivityPaymentRecorder {
    async fn record(
        &self,
        payment: &RecurringPayment,
        due_date: NaiveDate,
        amount: Decimal,
    ) -> Result<()> {
        // A crash between the entry and the next due date would otherwise record the
        // same payment twice.
        let key = format!("recurring:{}:{}", payment.id, due_date);
        let existing = self
            .activities
            .check_existing_duplicates(vec![key.clone()])?
            .remove(&key);
        let activity_id = match existing {
            Some(id) => id,
            None => {
                let account = self.accounts.get_by_id(&payment.account_id)?;
                let activity_type = if payment.is_income {
                    "DEPOSIT"
                } else {
                    "WITHDRAWAL"
                };
                let activity: NewActivity = serde_json::from_value(serde_json::json!({
                    "accountId": payment.account_id,
                    "activityType": activity_type,
                    "activityDate": due_date.to_string(),
                    "amount": amount.to_string(),
                    "currency": account.currency,
                    "notes": payment.name,
                    "idempotencyKey": key,
                }))?;
                self.activities.create_activity(activity).await?.id
            }
        };

        // The category may have been deleted since. The entry is right without it, and
        // then shows among the uncategorized ones.
        if let (Some(taxonomy), Some(category)) = (&payment.taxonomy_id, &payment.category_id) {
            if let Err(e) = self
                .cash_activities
                .assign_category(&activity_id, taxonomy, category)
                .await
            {
                log::warn!("Recurring payment recorded without its category: {e}");
            }
        }
        if !payment.person_ids.is_empty() {
            let known = self.people.list().await?;
            let person_ids = payment
                .person_ids
                .iter()
                .filter(|id| known.iter().any(|person| &person.id == *id))
                .cloned()
                .collect();
            self.cash_activities
                .set_people(&activity_id, person_ids)
                .await?;
        }
        Ok(())
    }
}
