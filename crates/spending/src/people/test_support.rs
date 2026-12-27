use std::collections::HashMap;
use std::sync::Mutex;

use anyhow::Result;
use async_trait::async_trait;

use super::{NewPerson, PeopleRepositoryTrait, Person, UpdatePerson};

/// In-memory people, with the archive-or-delete rule of the real repository.
#[derive(Default)]
pub(crate) struct MockPeopleRepo {
    people: Mutex<Vec<Person>>,
    tags: Mutex<HashMap<String, Vec<String>>>,
}

#[async_trait]
impl PeopleRepositoryTrait for MockPeopleRepo {
    async fn list(&self) -> Result<Vec<Person>> {
        Ok(self.people.lock().unwrap().clone())
    }

    async fn create(&self, person: NewPerson) -> Result<Person> {
        let now = chrono::Utc::now().naive_utc();
        let mut people = self.people.lock().unwrap();
        let person = Person {
            id: format!("person-{}", people.len() + 1),
            name: person.name,
            color: person.color,
            is_archived: false,
            created_at: now,
            updated_at: now,
        };
        people.push(person.clone());
        Ok(person)
    }

    async fn update(&self, id: &str, patch: UpdatePerson) -> Result<Person> {
        let mut people = self.people.lock().unwrap();
        let person = people.iter_mut().find(|person| person.id == id).unwrap();
        if let Some(name) = patch.name {
            person.name = name;
        }
        if let Some(color) = patch.color {
            person.color = Some(color);
        }
        if let Some(is_archived) = patch.is_archived {
            person.is_archived = is_archived;
        }
        Ok(person.clone())
    }

    async fn remove(&self, id: &str) -> Result<()> {
        let used = self
            .tags
            .lock()
            .unwrap()
            .values()
            .any(|ids| ids.iter().any(|tagged| tagged == id));
        let mut people = self.people.lock().unwrap();
        if used {
            for person in people.iter_mut().filter(|person| person.id == id) {
                person.is_archived = true;
            }
        } else {
            people.retain(|person| person.id != id);
        }
        Ok(())
    }

    async fn list_for_activities(
        &self,
        activity_ids: &[String],
    ) -> Result<HashMap<String, Vec<String>>> {
        let tags = self.tags.lock().unwrap();
        Ok(activity_ids
            .iter()
            .filter_map(|id| Some((id.clone(), tags.get(id)?.clone())))
            .collect())
    }

    async fn set_for_activity(&self, activity_id: &str, person_ids: Vec<String>) -> Result<()> {
        self.tags
            .lock()
            .unwrap()
            .insert(activity_id.to_string(), person_ids);
        Ok(())
    }
}
