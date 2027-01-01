use std::collections::HashMap;

use anyhow::Result;
use async_trait::async_trait;

use super::model::{NewPerson, Person, UpdatePerson};

#[async_trait]
pub trait PeopleRepositoryTrait: Send + Sync {
    /// Everyone, archived people included, by name.
    async fn list(&self) -> Result<Vec<Person>>;
    async fn create(&self, person: NewPerson) -> Result<Person>;
    async fn update(&self, id: &str, patch: UpdatePerson) -> Result<Person>;
    /// Deletes a person no activity uses, archives one that is used.
    async fn remove(&self, id: &str) -> Result<()>;

    /// activity_id → person ids. Activities without anyone are absent.
    async fn list_for_activities(
        &self,
        activity_ids: &[String],
    ) -> Result<HashMap<String, Vec<String>>>;
    /// Replaces the people of an activity.
    async fn set_for_activity(&self, activity_id: &str, person_ids: Vec<String>) -> Result<()>;
}
