use std::sync::Arc;

use anyhow::Result;

use super::model::{NewPerson, Person, UpdatePerson};
use super::traits::PeopleRepositoryTrait;
use crate::error::SpendingError;

pub struct PeopleService {
    repo: Arc<dyn PeopleRepositoryTrait>,
}

impl PeopleService {
    pub fn new(repo: Arc<dyn PeopleRepositoryTrait>) -> Self {
        Self { repo }
    }

    pub async fn list(&self) -> Result<Vec<Person>> {
        self.repo.list().await
    }

    /// Adding back an archived name restores that person with their history.
    pub async fn create(&self, person: NewPerson) -> Result<Person> {
        let name = clean_name(&person.name)?;
        match self.find_by_name(&name).await? {
            Some(existing) if existing.is_archived => {
                self.repo
                    .update(
                        &existing.id,
                        UpdatePerson {
                            is_archived: Some(false),
                            ..Default::default()
                        },
                    )
                    .await
            }
            Some(_) => Err(name_taken()),
            None => self.repo.create(NewPerson { name, ..person }).await,
        }
    }

    pub async fn update(&self, id: &str, mut patch: UpdatePerson) -> Result<Person> {
        if let Some(name) = patch.name.take() {
            let name = clean_name(&name)?;
            if self
                .find_by_name(&name)
                .await?
                .is_some_and(|person| person.id != id)
            {
                return Err(name_taken());
            }
            patch.name = Some(name);
        }
        self.repo.update(id, patch).await
    }

    pub async fn remove(&self, id: &str) -> Result<()> {
        self.repo.remove(id).await
    }

    async fn find_by_name(&self, name: &str) -> Result<Option<Person>> {
        let wanted = name.to_lowercase();
        Ok(self
            .repo
            .list()
            .await?
            .into_iter()
            .find(|person| person.name.to_lowercase() == wanted))
    }
}

fn clean_name(name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(SpendingError::InvalidInput {
            message: "A person needs a name".to_string(),
        }
        .into());
    }
    Ok(name.to_string())
}

fn name_taken() -> anyhow::Error {
    SpendingError::InvalidInput {
        message: "This person already exists".to_string(),
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::people::test_support::MockPeopleRepo;

    fn service() -> (PeopleService, Arc<MockPeopleRepo>) {
        let repo = Arc::new(MockPeopleRepo::default());
        (PeopleService::new(repo.clone()), repo)
    }

    fn named(name: &str) -> NewPerson {
        NewPerson {
            name: name.to_string(),
            color: None,
        }
    }

    #[tokio::test]
    async fn create_trims_the_name_and_rejects_blank_or_taken_ones() {
        let (service, _) = service();
        assert_eq!(service.create(named("  Ana ")).await.unwrap().name, "Ana");
        assert!(service.create(named("   ")).await.is_err());
        assert!(service.create(named("ana")).await.is_err());
    }

    #[tokio::test]
    async fn adding_an_archived_name_restores_the_same_person() {
        let (service, repo) = service();
        let ana = service.create(named("Ana")).await.unwrap();
        repo.set_for_activity("lunch", vec![ana.id.clone()])
            .await
            .unwrap();
        service.remove(&ana.id).await.unwrap();
        assert!(service.list().await.unwrap()[0].is_archived);

        let restored = service.create(named("Ana")).await.unwrap();
        assert_eq!(restored.id, ana.id);
        assert!(!restored.is_archived);
    }

    #[tokio::test]
    async fn rename_keeps_names_unique_but_allows_a_change_of_case() {
        let (service, _) = service();
        let ana = service.create(named("ana")).await.unwrap();
        service.create(named("Rui")).await.unwrap();
        let rename = |name: &str| UpdatePerson {
            name: Some(name.to_string()),
            ..Default::default()
        };
        assert!(service.update(&ana.id, rename("rui")).await.is_err());
        assert_eq!(
            service.update(&ana.id, rename("Ana")).await.unwrap().name,
            "Ana"
        );
    }
}
