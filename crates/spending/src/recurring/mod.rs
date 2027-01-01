//! Payments and income that come back at a fixed interval: subscriptions, bills,
//! salaries. Declared once; each due date becomes an ordinary activity, either by
//! itself or after the user confirmed the amount.

pub mod model;
pub mod recorder;
pub mod service;
pub mod traits;

pub use model::{PlannedPayment, RecordedPayments, RecurringPayment, RecurringPaymentInput};
pub use recorder::ActivityPaymentRecorder;
pub use service::RecurringPaymentsService;
pub use traits::{PaymentRecorder, RecurringPaymentsRepositoryTrait};
