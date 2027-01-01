//! Storage adapter for spending::people: the people and their activity tags.

use std::collections::HashMap;
use std::sync::Arc;

use anyhow::Result;
use async_trait::async_trait;
use diesel::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::deterministic_ids::activity_person_id;
use crate::db::{get_connection, DbPool, WriteHandle};
use crate::errors::StorageError;
use crate::schema::{spending_activity_people, spending_people};
use crate::spending::activity_sync::should_sync_activity_local_id_outbox;
use wealthfolio_core::sync::SyncEntity;
use wealthfolio_spending::people::{NewPerson, PeopleRepositoryTrait, Person, UpdatePerson};

#[derive(Queryable, Insertable, Identifiable, Selectable, Serialize, Deserialize, Debug, Clone)]
#[diesel(table_name = crate::schema::spending_people)]
#[diesel(check_for_backend(diesel::sqlite::Sqlite))]
#[serde(rename_all = "camelCase")]
pub struct PersonDB {
    pub id: String,
    pub name: String,
    pub color: Option<String>,
    pub is_archived: i32,
    pub created_at: String,
    pub updated_at: String,
}

impl crate::sync::SyncOutboxModel for PersonDB {
    const ENTITY: SyncEntity = SyncEntity::SpendingPerson;
    fn sync_entity_id(&self) -> &str {
        &self.id
    }
}

#[derive(Queryable, Insertable, Identifiable, Selectable, Serialize, Deserialize, Debug, Clone)]
#[diesel(table_name = crate::schema::spending_activity_people)]
#[diesel(check_for_backend(diesel::sqlite::Sqlite))]
#[serde(rename_all = "camelCase")]
pub struct ActivityPersonDB {
    pub id: String,
    pub activity_id: String,
    pub person_id: String,
    pub created_at: String,
    pub updated_at: String,
}

impl crate::sync::SyncOutboxModel for ActivityPersonDB {
    const ENTITY: SyncEntity = SyncEntity::SpendingActivityPerson;
    fn sync_entity_id(&self) -> &str {
        &self.id
    }
}

fn parse_dt(s: &str) -> chrono::NaiveDateTime {
    chrono::DateTime::parse_from_rfc3339(s)
        .map(|dt| dt.naive_utc())
        .unwrap_or_else(|_| chrono::Utc::now().naive_utc())
}

impl From<PersonDB> for Person {
    fn from(db: PersonDB) -> Self {
        Self {
            id: db.id,
            name: db.name,
            color: db.color,
            is_archived: db.is_archived != 0,
            created_at: parse_dt(&db.created_at),
            updated_at: parse_dt(&db.updated_at),
        }
    }
}

pub struct PeopleRepository {
    pool: Arc<DbPool>,
    writer: WriteHandle,
}

impl PeopleRepository {
    pub fn new(pool: Arc<DbPool>, writer: WriteHandle) -> Self {
        Self { pool, writer }
    }
}

#[async_trait]
impl PeopleRepositoryTrait for PeopleRepository {
    async fn list(&self) -> Result<Vec<Person>> {
        let mut conn = get_connection(&self.pool).map_err(|e| anyhow::anyhow!(e))?;
        let rows = spending_people::table
            .order((spending_people::name.asc(), spending_people::id.asc()))
            .load::<PersonDB>(&mut conn)
            .map_err(StorageError::from)
            .map_err(|e| anyhow::anyhow!(e))?;
        Ok(rows.into_iter().map(Into::into).collect())
    }

    async fn create(&self, person: NewPerson) -> Result<Person> {
        let now = chrono::Utc::now().to_rfc3339();
        let row = PersonDB {
            id: Uuid::new_v4().to_string(),
            name: person.name,
            color: person.color,
            is_archived: 0,
            created_at: now.clone(),
            updated_at: now,
        };
        self.writer
            .exec_tx(move |tx| {
                diesel::insert_into(spending_people::table)
                    .values(&row)
                    .execute(tx.conn())
                    .map_err(StorageError::from)?;
                tx.insert(&row)?;
                Ok(row)
            })
            .await
            .map(Person::from)
            .map_err(|e| anyhow::anyhow!(e))
    }

    async fn update(&self, id: &str, patch: UpdatePerson) -> Result<Person> {
        let id = id.to_string();
        self.writer
            .exec_tx(move |tx| {
                let mut row = spending_people::table
                    .find(&id)
                    .first::<PersonDB>(tx.conn())
                    .map_err(StorageError::from)?;
                if let Some(name) = patch.name {
                    row.name = name;
                }
                if let Some(color) = patch.color {
                    row.color = Some(color);
                }
                if let Some(is_archived) = patch.is_archived {
                    row.is_archived = i32::from(is_archived);
                }
                row.updated_at = chrono::Utc::now().to_rfc3339();
                diesel::update(spending_people::table.find(&id))
                    .set((
                        spending_people::name.eq(&row.name),
                        spending_people::color.eq(&row.color),
                        spending_people::is_archived.eq(row.is_archived),
                        spending_people::updated_at.eq(&row.updated_at),
                    ))
                    .execute(tx.conn())
                    .map_err(StorageError::from)?;
                tx.update(&row)?;
                Ok(row)
            })
            .await
            .map(Person::from)
            .map_err(|e| anyhow::anyhow!(e))
    }

    async fn remove(&self, id: &str) -> Result<()> {
        let id = id.to_string();
        self.writer
            .exec_tx(move |tx| {
                let used = diesel::select(diesel::dsl::exists(
                    spending_activity_people::table
                        .filter(spending_activity_people::person_id.eq(&id)),
                ))
                .get_result::<bool>(tx.conn())
                .map_err(StorageError::from)?;
                if used {
                    let mut row = spending_people::table
                        .find(&id)
                        .first::<PersonDB>(tx.conn())
                        .map_err(StorageError::from)?;
                    row.is_archived = 1;
                    row.updated_at = chrono::Utc::now().to_rfc3339();
                    diesel::update(spending_people::table.find(&id))
                        .set((
                            spending_people::is_archived.eq(row.is_archived),
                            spending_people::updated_at.eq(&row.updated_at),
                        ))
                        .execute(tx.conn())
                        .map_err(StorageError::from)?;
                    tx.update(&row)?;
                    return Ok(());
                }
                let removed = diesel::delete(spending_people::table.find(&id))
                    .execute(tx.conn())
                    .map_err(StorageError::from)?;
                if removed > 0 {
                    tx.delete::<PersonDB>(id);
                }
                Ok(())
            })
            .await
            .map_err(|e| anyhow::anyhow!(e))
    }

    async fn list_for_activities(
        &self,
        activity_ids: &[String],
    ) -> Result<HashMap<String, Vec<String>>> {
        if activity_ids.is_empty() {
            return Ok(HashMap::new());
        }
        let mut conn = get_connection(&self.pool).map_err(|e| anyhow::anyhow!(e))?;
        // Stay under SQLite's parameter cap.
        const CHUNK: usize = 500;
        let mut out: HashMap<String, Vec<String>> = HashMap::new();
        for chunk in activity_ids.chunks(CHUNK) {
            let rows: Vec<(String, String)> = spending_activity_people::table
                .inner_join(spending_people::table)
                .filter(spending_activity_people::activity_id.eq_any(chunk))
                .order((spending_people::name.asc(), spending_people::id.asc()))
                .select((
                    spending_activity_people::activity_id,
                    spending_activity_people::person_id,
                ))
                .load(&mut conn)
                .map_err(StorageError::from)
                .map_err(|e| anyhow::anyhow!(e))?;
            for (activity_id, person_id) in rows {
                out.entry(activity_id).or_default().push(person_id);
            }
        }
        Ok(out)
    }

    async fn set_for_activity(&self, activity_id: &str, person_ids: Vec<String>) -> Result<()> {
        let activity_id = activity_id.to_string();
        self.writer
            .exec_tx(move |tx| {
                let should_sync = should_sync_activity_local_id_outbox(tx.conn(), &activity_id)?;
                let existing: Vec<ActivityPersonDB> = spending_activity_people::table
                    .filter(spending_activity_people::activity_id.eq(&activity_id))
                    .load(tx.conn())
                    .map_err(StorageError::from)?;

                for row in existing
                    .iter()
                    .filter(|row| !person_ids.contains(&row.person_id))
                {
                    diesel::delete(spending_activity_people::table.find(&row.id))
                        .execute(tx.conn())
                        .map_err(StorageError::from)?;
                    if should_sync {
                        tx.delete::<ActivityPersonDB>(row.id.clone());
                    }
                }

                let now = chrono::Utc::now().to_rfc3339();
                for person_id in person_ids
                    .iter()
                    .filter(|id| !existing.iter().any(|row| &row.person_id == *id))
                {
                    let row = ActivityPersonDB {
                        id: activity_person_id(&activity_id, person_id),
                        activity_id: activity_id.clone(),
                        person_id: person_id.clone(),
                        created_at: now.clone(),
                        updated_at: now.clone(),
                    };
                    diesel::insert_into(spending_activity_people::table)
                        .values(&row)
                        .execute(tx.conn())
                        .map_err(StorageError::from)?;
                    if should_sync {
                        tx.insert(&row)?;
                    }
                }
                Ok(())
            })
            .await
            .map_err(|e| anyhow::anyhow!(e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{create_pool, init, run_migrations, write_actor::spawn_writer, TestDir};
    use crate::schema::sync_outbox;
    use diesel::connection::SimpleConnection;

    fn setup() -> (Arc<DbPool>, PeopleRepository, TestDir) {
        std::env::set_var("CONNECT_API_URL", "http://test.local");
        let dir = TestDir::new();
        let db_path = init(&dir.path().to_string_lossy()).expect("init db");
        run_migrations(&db_path).expect("migrate db");
        let pool = create_pool(&db_path).expect("create pool");
        let writer = spawn_writer(pool.as_ref().clone()).expect("spawn writer");
        let mut conn = get_connection(&pool).expect("conn");
        conn.batch_execute(
            "INSERT INTO accounts (id, name, account_type, currency) \
             VALUES ('bank', 'Bank', 'CASH', 'CHF'); \
             INSERT INTO activities (id, account_id, activity_type, status, activity_date, amount, \
                                     currency, source_system, created_at, updated_at) \
             VALUES ('lunch', 'bank', 'WITHDRAWAL', 'POSTED', '2026-01-01T00:00:00Z', '100', \
                     'CHF', 'MANUAL', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z');",
        )
        .expect("seed activity");
        let repo = PeopleRepository::new(pool.clone(), writer);
        (pool, repo, dir)
    }

    async fn add(repo: &PeopleRepository, name: &str) -> String {
        repo.create(NewPerson {
            name: name.to_string(),
            color: None,
        })
        .await
        .expect("create person")
        .id
    }

    #[tokio::test]
    async fn replaces_the_people_of_an_activity_and_syncs_only_the_changes() {
        let (pool, repo, _dir) = setup();
        let (ana, rui, zoe) = (
            add(&repo, "Ana").await,
            add(&repo, "Rui").await,
            add(&repo, "Zoe").await,
        );
        let ids = ["lunch".to_string()];

        repo.set_for_activity("lunch", vec![rui.clone(), ana.clone()])
            .await
            .unwrap();
        assert_eq!(
            repo.list_for_activities(&ids).await.unwrap()["lunch"],
            vec![ana.clone(), rui.clone()]
        );

        repo.set_for_activity("lunch", vec![ana.clone(), zoe.clone()])
            .await
            .unwrap();
        assert_eq!(
            repo.list_for_activities(&ids).await.unwrap()["lunch"],
            vec![ana, zoe]
        );

        let mut conn = get_connection(&pool).expect("conn");
        let tag_events: i64 = sync_outbox::table
            .filter(sync_outbox::entity.eq("spending_activity_person"))
            .count()
            .get_result(&mut conn)
            .unwrap();
        // Two added, then one removed and one added.
        assert_eq!(tag_events, 4);
    }

    #[tokio::test]
    async fn removing_archives_a_used_person_and_deletes_an_unused_one() {
        let (_pool, repo, _dir) = setup();
        let ana = add(&repo, "Ana").await;
        let rui = add(&repo, "Rui").await;
        repo.set_for_activity("lunch", vec![ana.clone()])
            .await
            .unwrap();

        repo.remove(&ana).await.unwrap();
        repo.remove(&rui).await.unwrap();

        let people = repo.list().await.unwrap();
        assert_eq!(people.len(), 1);
        assert_eq!(people[0].id, ana);
        assert!(people[0].is_archived);
        assert_eq!(
            repo.list_for_activities(&["lunch".to_string()])
                .await
                .unwrap()["lunch"],
            vec![ana]
        );
    }
}
