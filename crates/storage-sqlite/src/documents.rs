//! SQLite storage of the document library.
//!
//! Documents stay on this installation: they are part of its backups, but device
//! sync does not carry them, as its events are not made for whole files.

use async_trait::async_trait;
use chrono::Utc;
use diesel::prelude::*;
use std::sync::Arc;
use uuid::Uuid;

use wealthfolio_core::documents::{
    Document, DocumentActivity, DocumentInput, DocumentKind, DocumentRepositoryTrait,
    StoredDocument,
};
use wealthfolio_core::Result;

use crate::db::{get_connection, DbPool, WriteHandle};
use crate::errors::StorageError;
use crate::schema::{activities, document_files, documents};

#[derive(Queryable, Selectable)]
#[diesel(table_name = documents)]
struct DocumentDB {
    id: String,
    kind: String,
    name: String,
    content_type: String,
    size: i64,
    document_date: String,
    note: Option<String>,
}

#[derive(Queryable, Selectable)]
#[diesel(table_name = activities)]
struct LinkedActivityDB {
    id: String,
    amount: Option<String>,
    currency: String,
    notes: Option<String>,
}

fn to_document((row, activity): (DocumentDB, Option<LinkedActivityDB>)) -> Document {
    Document {
        id: row.id,
        kind: DocumentKind::from_stored(&row.kind),
        name: row.name,
        content_type: row.content_type,
        size: row.size,
        document_date: row.document_date,
        note: row.note,
        activity: activity.map(|activity| DocumentActivity {
            id: activity.id,
            amount: activity.amount,
            currency: activity.currency,
            notes: activity.notes,
        }),
    }
}

fn find(conn: &mut SqliteConnection, id: &str) -> Result<Document> {
    let row = documents::table
        .left_join(activities::table)
        .filter(documents::id.eq(id))
        .select((
            DocumentDB::as_select(),
            Option::<LinkedActivityDB>::as_select(),
        ))
        .first(conn)
        .map_err(StorageError::from)?;
    Ok(to_document(row))
}

pub struct DocumentRepository {
    pool: Arc<DbPool>,
    writer: WriteHandle,
}

impl DocumentRepository {
    pub fn new(pool: Arc<DbPool>, writer: WriteHandle) -> Self {
        Self { pool, writer }
    }
}

#[async_trait]
impl DocumentRepositoryTrait for DocumentRepository {
    fn list(&self) -> Result<Vec<Document>> {
        let mut conn = get_connection(&self.pool)?;
        let rows = documents::table
            .left_join(activities::table)
            .order((
                documents::document_date.desc(),
                documents::created_at.desc(),
            ))
            .select((
                DocumentDB::as_select(),
                Option::<LinkedActivityDB>::as_select(),
            ))
            .load(&mut conn)
            .map_err(StorageError::from)?;
        Ok(rows.into_iter().map(to_document).collect())
    }

    fn content(&self, id: &str) -> Result<(String, Vec<u8>)> {
        let mut conn = get_connection(&self.pool)?;
        Ok(documents::table
            .inner_join(document_files::table)
            .filter(documents::id.eq(id))
            .select((documents::content_type, document_files::content))
            .first(&mut conn)
            .map_err(StorageError::from)?)
    }

    async fn create(&self, document: StoredDocument) -> Result<Document> {
        self.writer
            .exec(move |conn| {
                let id = Uuid::now_v7().to_string();
                let details = document.details;
                diesel::insert_into(documents::table)
                    .values((
                        documents::id.eq(&id),
                        documents::kind.eq(details.kind.as_str()),
                        documents::name.eq(details.name),
                        documents::content_type.eq(document.content_type),
                        documents::size.eq(document.content.len() as i64),
                        documents::document_date.eq(details.document_date.to_string()),
                        documents::note.eq(details.note),
                    ))
                    .execute(conn)
                    .map_err(StorageError::from)?;
                diesel::insert_into(document_files::table)
                    .values((
                        document_files::document_id.eq(&id),
                        document_files::content.eq(document.content),
                    ))
                    .execute(conn)
                    .map_err(StorageError::from)?;
                find(conn, &id)
            })
            .await
    }

    async fn update(&self, id: &str, details: DocumentInput) -> Result<Document> {
        let id = id.to_string();
        self.writer
            .exec(move |conn| {
                diesel::update(documents::table.find(&id))
                    .set((
                        documents::kind.eq(details.kind.as_str()),
                        documents::name.eq(details.name),
                        documents::document_date.eq(details.document_date.to_string()),
                        documents::note.eq(details.note),
                        documents::updated_at.eq(Utc::now().to_rfc3339()),
                    ))
                    .execute(conn)
                    .map_err(StorageError::from)?;
                find(conn, &id)
            })
            .await
    }

    async fn delete(&self, id: &str) -> Result<()> {
        let id = id.to_string();
        self.writer
            .exec(move |conn| {
                diesel::delete(documents::table.find(&id))
                    .execute(conn)
                    .map_err(StorageError::from)?;
                Ok(())
            })
            .await
    }

    async fn set_for_activity(&self, activity_id: &str, document_ids: Vec<String>) -> Result<()> {
        let activity_id = activity_id.to_string();
        self.writer
            .exec(move |conn| {
                let now = Utc::now().to_rfc3339();
                diesel::update(
                    documents::table
                        .filter(documents::activity_id.eq(&activity_id))
                        .filter(documents::id.ne_all(&document_ids)),
                )
                .set((
                    documents::activity_id.eq(None::<String>),
                    documents::updated_at.eq(&now),
                ))
                .execute(conn)
                .map_err(StorageError::from)?;
                diesel::update(documents::table.filter(documents::id.eq_any(&document_ids)))
                    .set((
                        documents::activity_id.eq(Some(&activity_id)),
                        documents::updated_at.eq(&now),
                    ))
                    .execute(conn)
                    .map_err(StorageError::from)?;
                Ok(())
            })
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{create_pool, init, run_migrations, write_actor::spawn_writer, TestDir};
    use chrono::NaiveDate;
    use diesel::connection::SimpleConnection;

    fn setup() -> (Arc<DbPool>, DocumentRepository, TestDir) {
        std::env::set_var("CONNECT_API_URL", "http://test.local");
        let dir = TestDir::new();
        let db_path = init(&dir.path().to_string_lossy()).expect("init db");
        run_migrations(&db_path).expect("migrate db");
        let pool = create_pool(&db_path).expect("create pool");
        let writer = spawn_writer(pool.as_ref().clone()).expect("spawn writer");
        get_connection(&pool)
            .expect("conn")
            .batch_execute(
                "INSERT INTO accounts (id, name, account_type, currency) \
                 VALUES ('bank', 'Bank', 'CASH', 'CHF'); \
                 INSERT INTO activities (id, account_id, activity_type, status, activity_date, \
                                         amount, currency, notes, source_system, created_at, \
                                         updated_at) \
                 VALUES ('lunch', 'bank', 'WITHDRAWAL', 'POSTED', '2026-01-01T00:00:00Z', '18.5', \
                         'CHF', 'Café', 'MANUAL', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z');",
            )
            .expect("seed activity");
        let repo = DocumentRepository::new(pool.clone(), writer);
        (pool, repo, dir)
    }

    fn details(name: &str, day: u32) -> DocumentInput {
        DocumentInput {
            kind: DocumentKind::Receipt,
            name: name.to_string(),
            document_date: NaiveDate::from_ymd_opt(2026, 1, day).expect("date"),
            note: None,
        }
    }

    async fn add(repo: &DocumentRepository, name: &str, day: u32) -> String {
        repo.create(StoredDocument {
            details: details(name, day),
            content_type: "image/jpeg",
            content: vec![1, 2, 3],
        })
        .await
        .expect("create document")
        .id
    }

    fn linked(repo: &DocumentRepository) -> Vec<String> {
        repo.list()
            .expect("list")
            .into_iter()
            .filter(|document| document.activity.is_some())
            .map(|document| document.id)
            .collect()
    }

    #[tokio::test]
    async fn stores_lists_edits_and_deletes_a_document() {
        let (pool, repo, _dir) = setup();
        let older = add(&repo, "Older", 1).await;
        let newer = add(&repo, "Newer", 2).await;

        let listed = repo.list().expect("list");
        let ids: Vec<_> = listed.iter().map(|document| &document.id).collect();
        assert_eq!(ids, [&newer, &older]);
        assert_eq!(listed[0].size, 3);
        assert_eq!(
            repo.content(&older).expect("content"),
            ("image/jpeg".to_string(), vec![1, 2, 3])
        );

        let renamed = repo.update(&older, details("Renamed", 3)).await;
        assert_eq!(renamed.expect("update").name, "Renamed");
        assert!(repo.update("missing", details("X", 1)).await.is_err());

        repo.delete(&older).await.expect("delete");
        let files: i64 = document_files::table
            .count()
            .get_result(&mut get_connection(&pool).expect("conn"))
            .expect("count");
        assert_eq!(files, 1, "the file goes with its document");
    }

    #[tokio::test]
    async fn an_entry_keeps_exactly_its_documents_and_deleting_it_keeps_them() {
        let (pool, repo, _dir) = setup();
        let first = add(&repo, "First", 1).await;
        let second = add(&repo, "Second", 2).await;

        repo.set_for_activity("lunch", vec![first.clone()])
            .await
            .expect("link");
        assert_eq!(linked(&repo), [first]);
        repo.set_for_activity("lunch", vec![second.clone()])
            .await
            .expect("replace");
        assert_eq!(linked(&repo), [second]);
        assert!(repo
            .set_for_activity("missing", vec![add(&repo, "Third", 3).await])
            .await
            .is_err());

        get_connection(&pool)
            .expect("conn")
            .batch_execute("DELETE FROM activities WHERE id = 'lunch';")
            .expect("delete entry");
        assert!(linked(&repo).is_empty());
        assert_eq!(repo.list().expect("list").len(), 3);
    }
}
