//! People an expense or an income is for: labels inside one private account.
//!
//! An activity can carry several people; reports share its amount equally
//! between them, so the totals per person add up to the total.

pub mod model;
pub mod service;
#[cfg(test)]
pub(crate) mod test_support;
pub mod traits;

pub use model::{NewPerson, Person, UpdatePerson};
pub use service::PeopleService;
pub use traits::PeopleRepositoryTrait;
