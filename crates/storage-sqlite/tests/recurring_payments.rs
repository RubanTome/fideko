//! Recurring payments against a real database: what is due is recorded once, missed
//! dates included, and what varies waits for the user.
#![allow(clippy::unwrap_used, clippy::panic, reason = "test code")]
mod common;

use std::sync::{Arc, Mutex};

use anyhow::Result;
use async_trait::async_trait;
use chrono::{Days, Months, NaiveDate, Utc};
use diesel::connection::SimpleConnection;
use rust_decimal::Decimal;
use wealthfolio_core::fx::FxService;
use wealthfolio_spending::recurring::{
    PaymentRecorder, RecurringPayment, RecurringPaymentInput, RecurringPaymentsRepositoryTrait,
    RecurringPaymentsService,
};
use wealthfolio_spending::settings::{SpendingSettingsService, SpendingSettingsUpdate};
use wealthfolio_storage_sqlite::accounts::AccountRepository;
use wealthfolio_storage_sqlite::db;
use wealthfolio_storage_sqlite::fx::FxRepository;
use wealthfolio_storage_sqlite::spending::recurring::RecurringPaymentsRepository;
use wealthfolio_storage_sqlite::spending::settings::SpendingSettingsRepository;

const UTC: &str = "UTC";

/// Keeps what it is asked to record, and refuses payments named "Broken".
#[derive(Default)]
struct Recorded(Mutex<Vec<(String, NaiveDate, Decimal)>>);

#[async_trait]
impl PaymentRecorder for Recorded {
    async fn record(&self, p: &RecurringPayment, due: NaiveDate, amount: Decimal) -> Result<()> {
        if p.name == "Broken" {
            anyhow::bail!("refused");
        }
        self.0.lock().unwrap().push((p.name.clone(), due, amount));
        Ok(())
    }
}

struct Fixture {
    service: RecurringPaymentsService,
    repo: Arc<RecurringPaymentsRepository>,
    recorded: Arc<Recorded>,
    _dir: common::TestDir,
}

async fn fixture() -> Fixture {
    let dir = common::TestDir::new();
    let access = db::DbAccess::plaintext(dir.path().join("app.db").to_str().unwrap());
    access.prepare().unwrap();
    access.run_migrations().unwrap();
    let pool = access.create_pool().unwrap();
    let writer = db::write_actor::spawn_writer((*pool).clone()).unwrap();
    db::get_connection(&pool)
        .unwrap()
        .batch_execute(
            "INSERT INTO accounts (id, name, account_type, currency) \
             VALUES ('bank', 'Bank', 'CASH', 'CHF');",
        )
        .unwrap();
    let settings = Arc::new(SpendingSettingsService::new(Arc::new(
        SpendingSettingsRepository::new(pool.clone(), writer.clone()),
    )));
    settings
        .update(SpendingSettingsUpdate {
            enabled: Some(true),
            account_ids: Some(vec!["bank".into()]),
            excluded_category_ids: None,
        })
        .await
        .unwrap();
    let repo = Arc::new(RecurringPaymentsRepository::new(
        pool.clone(),
        writer.clone(),
    ));
    let recorded = Arc::new(Recorded::default());
    let service = RecurringPaymentsService::new(
        repo.clone(),
        recorded.clone(),
        Arc::new(AccountRepository::new(pool.clone(), writer.clone())),
        settings,
        Arc::new(FxService::new(Arc::new(FxRepository::new(pool, writer)))),
    );
    Fixture {
        service,
        repo,
        recorded,
        _dir: dir,
    }
}

fn today() -> NaiveDate {
    Utc::now().date_naive()
}

fn monthly(name: &str, next_due_date: NaiveDate) -> RecurringPaymentInput {
    RecurringPaymentInput {
        name: name.into(),
        account_id: "bank".into(),
        is_income: false,
        amount: Decimal::from(40),
        taxonomy_id: Some("spending_categories".into()),
        category_id: Some("cat_bills_phone".into()),
        person_ids: vec!["ana".into()],
        interval_months: 1,
        next_due_date,
        anchor_date: None,
        end_date: None,
        auto_record: true,
    }
}

#[tokio::test]
async fn records_missed_dates_once_and_waits_for_the_next_one() {
    let f = fixture().await;
    let first = today() - Months::new(2);
    let created = f
        .service
        .create(monthly("Phone", first), UTC)
        .await
        .unwrap();
    // One that fails must not hold back the others.
    f.service
        .create(monthly("Broken", first), UTC)
        .await
        .unwrap();

    assert_eq!(f.service.record_due(UTC).await.unwrap().recorded, 3);
    assert_eq!(f.service.record_due(UTC).await.unwrap().recorded, 0);

    let recorded = f.recorded.0.lock().unwrap().clone();
    assert_eq!(recorded.len(), 3);
    assert_eq!(recorded[0].1, first);
    let stored = f.repo.get(&created.id).await.unwrap().unwrap();
    assert!(stored.next_due_date.unwrap() > today());
    assert_eq!(stored.person_ids, vec!["ana".to_string()]);
    let broken = f.repo.list().await.unwrap().remove(0);
    assert_eq!(broken.next_due_date, Some(first));
}

#[tokio::test]
async fn a_varying_amount_waits_for_confirmation_and_is_handled_once() {
    let f = fixture().await;
    let due = today();
    let input = RecurringPaymentInput {
        auto_record: false,
        interval_months: 3,
        end_date: Some(due + Months::new(3)),
        ..monthly("Power", due)
    };
    let id = f.service.create(input, UTC).await.unwrap().id;

    assert_eq!(f.service.record_due(UTC).await.unwrap().recorded, 0);
    let amount = Decimal::new(12_345, 2);
    let next = f.service.confirm(&id, due, amount, UTC).await.unwrap();
    assert!(f.service.confirm(&id, due, amount, UTC).await.is_err());
    assert_eq!(
        *f.recorded.0.lock().unwrap(),
        vec![("Power".to_string(), due, amount)]
    );

    // A date still to come can be skipped, not confirmed. The last one ends it.
    let last = next.next_due_date.unwrap();
    assert!(f.service.confirm(&id, last, amount, UTC).await.is_err());
    let done = f.service.skip(&id, last).await.unwrap();
    assert_eq!(done.next_due_date, None);
    f.service.delete(&id).await.unwrap();
    assert!(f.repo.list().await.unwrap().is_empty());
}

#[tokio::test]
async fn plans_what_is_left_of_a_period() {
    let f = fixture().await;
    let next = today() + Days::new(1);
    f.service.create(monthly("Phone", next), UTC).await.unwrap();

    let end = next + Months::new(2);
    let planned = f.service.planned(today(), end, "CHF", UTC).await.unwrap();
    assert_eq!(planned.len(), 3);
    assert_eq!(planned[0].date, next);
    assert_eq!(planned[0].amount, 40.0);
    // No exchange rate: left out rather than counted in the wrong currency.
    let planned = f.service.planned(today(), end, "JPY", UTC).await.unwrap();
    assert!(planned.is_empty());
}
