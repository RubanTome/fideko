//! Storage adapter for spending::recurring.

use std::sync::Arc;

use anyhow::{Context, Result};
use async_trait::async_trait;
use chrono::NaiveDate;
use diesel::prelude::*;
use serde::{Deserialize, Serialize};

use crate::db::{get_connection, DbPool, WriteHandle};
use crate::errors::StorageError;
use crate::schema::spending_recurring_payments::dsl;
use wealthfolio_core::sync::SyncEntity;
use wealthfolio_spending::recurring::{RecurringPayment, RecurringPaymentsRepositoryTrait};

#[derive(
    Queryable,
    Insertable,
    Identifiable,
    Selectable,
    AsChangeset,
    Serialize,
    Deserialize,
    Debug,
    Clone,
)]
#[diesel(table_name = crate::schema::spending_recurring_payments)]
#[diesel(treat_none_as_null = true)]
#[diesel(check_for_backend(diesel::sqlite::Sqlite))]
#[serde(rename_all = "camelCase")]
pub struct RecurringPaymentDB {
    pub id: String,
    pub name: String,
    pub account_id: String,
    pub is_income: i32,
    pub amount: String,
    pub taxonomy_id: Option<String>,
    pub category_id: Option<String>,
    pub person_ids: String,
    pub interval_months: i32,
    pub anchor_date: String,
    pub next_due_date: Option<String>,
    pub end_date: Option<String>,
    pub auto_record: i32,
    pub created_at: String,
    pub updated_at: String,
}

impl crate::sync::SyncOutboxModel for RecurringPaymentDB {
    const ENTITY: SyncEntity = SyncEntity::SpendingRecurringPayment;
    fn sync_entity_id(&self) -> &str {
        &self.id
    }
}

impl TryFrom<RecurringPaymentDB> for RecurringPayment {
    type Error = anyhow::Error;

    fn try_from(db: RecurringPaymentDB) -> Result<Self> {
        let date = |text: &str| text.parse::<NaiveDate>().context("recurring payment date");
        Ok(Self {
            amount: db.amount.parse().context("recurring payment amount")?,
            person_ids: serde_json::from_str(&db.person_ids)?,
            interval_months: u32::try_from(db.interval_months)?,
            anchor_date: date(&db.anchor_date)?,
            next_due_date: db.next_due_date.as_deref().map(date).transpose()?,
            end_date: db.end_date.as_deref().map(date).transpose()?,
            id: db.id,
            name: db.name,
            account_id: db.account_id,
            is_income: db.is_income != 0,
            taxonomy_id: db.taxonomy_id,
            category_id: db.category_id,
            auto_record: db.auto_record != 0,
        })
    }
}

pub struct RecurringPaymentsRepository {
    pool: Arc<DbPool>,
    writer: WriteHandle,
}

impl RecurringPaymentsRepository {
    pub fn new(pool: Arc<DbPool>, writer: WriteHandle) -> Self {
        Self { pool, writer }
    }
}

#[async_trait]
impl RecurringPaymentsRepositoryTrait for RecurringPaymentsRepository {
    async fn list(&self) -> Result<Vec<RecurringPayment>> {
        let mut conn = get_connection(&self.pool).map_err(|e| anyhow::anyhow!(e))?;
        dsl::spending_recurring_payments
            .order((
                dsl::next_due_date.is_null().asc(),
                dsl::next_due_date.asc(),
                dsl::name.asc(),
            ))
            .load::<RecurringPaymentDB>(&mut conn)
            .map_err(|e| anyhow::anyhow!(StorageError::from(e)))?
            .into_iter()
            .map(TryInto::try_into)
            .collect()
    }

    async fn get(&self, id: &str) -> Result<Option<RecurringPayment>> {
        let mut conn = get_connection(&self.pool).map_err(|e| anyhow::anyhow!(e))?;
        dsl::spending_recurring_payments
            .find(id)
            .first::<RecurringPaymentDB>(&mut conn)
            .optional()
            .map_err(|e| anyhow::anyhow!(StorageError::from(e)))?
            .map(TryInto::try_into)
            .transpose()
    }

    async fn save(&self, payment: RecurringPayment) -> Result<RecurringPayment> {
        let now = chrono::Utc::now().to_rfc3339();
        let mut row = RecurringPaymentDB {
            id: payment.id.clone(),
            name: payment.name.clone(),
            account_id: payment.account_id.clone(),
            is_income: i32::from(payment.is_income),
            amount: payment.amount.to_string(),
            taxonomy_id: payment.taxonomy_id.clone(),
            category_id: payment.category_id.clone(),
            person_ids: serde_json::to_string(&payment.person_ids)?,
            interval_months: i32::try_from(payment.interval_months)?,
            anchor_date: payment.anchor_date.to_string(),
            next_due_date: payment.next_due_date.map(|date| date.to_string()),
            end_date: payment.end_date.map(|date| date.to_string()),
            auto_record: i32::from(payment.auto_record),
            created_at: now.clone(),
            updated_at: now,
        };
        self.writer
            .exec_tx(move |tx| {
                let created_at = dsl::spending_recurring_payments
                    .find(&row.id)
                    .select(dsl::created_at)
                    .first::<String>(tx.conn())
                    .optional()
                    .map_err(StorageError::from)?;
                match created_at {
                    Some(created_at) => {
                        row.created_at = created_at;
                        diesel::update(dsl::spending_recurring_payments.find(&row.id))
                            .set(&row)
                            .execute(tx.conn())
                            .map_err(StorageError::from)?;
                        tx.update(&row)?;
                    }
                    None => {
                        diesel::insert_into(dsl::spending_recurring_payments)
                            .values(&row)
                            .execute(tx.conn())
                            .map_err(StorageError::from)?;
                        tx.insert(&row)?;
                    }
                }
                Ok(())
            })
            .await
            .map_err(|e| anyhow::anyhow!(e))?;
        Ok(payment)
    }

    async fn delete(&self, id: &str) -> Result<()> {
        let id = id.to_string();
        self.writer
            .exec_tx(move |tx| {
                let removed = diesel::delete(dsl::spending_recurring_payments.find(&id))
                    .execute(tx.conn())
                    .map_err(StorageError::from)?;
                if removed > 0 {
                    tx.delete::<RecurringPaymentDB>(id);
                }
                Ok(())
            })
            .await
            .map_err(|e| anyhow::anyhow!(e))
    }
}
