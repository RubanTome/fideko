use std::sync::Arc;

use async_trait::async_trait;
use base64::{engine::general_purpose::STANDARD, Engine};

use super::model::{
    Document, DocumentContent, DocumentInput, NewDocument, StoredDocument, MAX_DOCUMENT_BYTES,
};
use crate::errors::{Result, ValidationError};

const MAX_NAME_CHARS: usize = 200;
const MAX_NOTE_CHARS: usize = 2000;

#[async_trait]
pub trait DocumentRepositoryTrait: Send + Sync {
    /// Newest first, without the files.
    fn list(&self) -> Result<Vec<Document>>;
    /// Content type and bytes of one document.
    fn content(&self, id: &str) -> Result<(String, Vec<u8>)>;
    async fn create(&self, document: StoredDocument) -> Result<Document>;
    async fn update(&self, id: &str, details: DocumentInput) -> Result<Document>;
    async fn delete(&self, id: &str) -> Result<()>;
    /// Makes these the only documents of an entry.
    async fn set_for_activity(&self, activity_id: &str, document_ids: Vec<String>) -> Result<()>;
}

pub struct DocumentService {
    repository: Arc<dyn DocumentRepositoryTrait>,
}

impl DocumentService {
    pub fn new(repository: Arc<dyn DocumentRepositoryTrait>) -> Self {
        Self { repository }
    }

    pub fn list(&self) -> Result<Vec<Document>> {
        self.repository.list()
    }

    pub fn content(&self, id: &str) -> Result<DocumentContent> {
        let (content_type, bytes) = self.repository.content(id)?;
        Ok(DocumentContent {
            content_type,
            content: STANDARD.encode(bytes),
        })
    }

    pub async fn create(&self, document: NewDocument) -> Result<Document> {
        let details = clean(document.details)?;
        let content = STANDARD
            .decode(document.content)
            .map_err(|_| invalid("The file could not be read."))?;
        if content.len() > MAX_DOCUMENT_BYTES {
            return Err(invalid("The file is larger than 10 MB."));
        }
        let content_type =
            detect_type(&content).ok_or_else(|| invalid("Only photos and PDF files are kept."))?;
        self.repository
            .create(StoredDocument {
                details,
                content_type,
                content,
            })
            .await
    }

    pub async fn update(&self, id: &str, details: DocumentInput) -> Result<Document> {
        self.repository.update(id, clean(details)?).await
    }

    pub async fn delete(&self, id: &str) -> Result<()> {
        self.repository.delete(id).await
    }

    pub async fn set_for_activity(
        &self,
        activity_id: &str,
        document_ids: Vec<String>,
    ) -> Result<()> {
        self.repository
            .set_for_activity(activity_id, document_ids)
            .await
    }
}

fn invalid(message: &str) -> crate::Error {
    ValidationError::InvalidInput(message.to_string()).into()
}

fn clean(details: DocumentInput) -> Result<DocumentInput> {
    let name = details.name.trim().to_string();
    if name.is_empty() || name.chars().count() > MAX_NAME_CHARS {
        return Err(invalid("The name must have 1 to 200 characters."));
    }
    let note = details
        .note
        .map(|note| note.trim().to_string())
        .filter(|note| !note.is_empty());
    if note
        .as_ref()
        .is_some_and(|note| note.chars().count() > MAX_NOTE_CHARS)
    {
        return Err(invalid("The note is longer than 2000 characters."));
    }
    Ok(DocumentInput {
        name,
        note,
        ..details
    })
}

/// Reads the type from the file itself: the name or the type a browser declares
/// could hide a web page, which must never be opened from here.
fn detect_type(content: &[u8]) -> Option<&'static str> {
    if content.starts_with(b"\xFF\xD8\xFF") {
        Some("image/jpeg")
    } else if content.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if content.starts_with(b"RIFF") && content.get(8..12) == Some(b"WEBP") {
        Some("image/webp")
    } else if content.starts_with(b"%PDF-") {
        Some("application/pdf")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::documents::DocumentKind;

    #[test]
    fn keeps_only_photos_and_pdf_files() {
        assert_eq!(detect_type(b"\xFF\xD8\xFF\xE0rest"), Some("image/jpeg"));
        assert_eq!(detect_type(b"RIFF\0\0\0\0WEBPVP8 "), Some("image/webp"));
        assert_eq!(detect_type(b"%PDF-1.7"), Some("application/pdf"));
        assert_eq!(detect_type(b"<html><script>"), None);
        assert_eq!(detect_type(b"<svg onload=''>"), None);
        assert_eq!(detect_type(b""), None);
    }

    #[test]
    fn trims_the_details_and_refuses_an_empty_name() {
        let input = |name: &str, note: &str| DocumentInput {
            kind: DocumentKind::Receipt,
            name: name.to_string(),
            document_date: chrono::NaiveDate::default(),
            note: Some(note.to_string()),
        };
        let cleaned = clean(input("  Groceries ", "  ")).expect("valid");
        assert_eq!(cleaned.name, "Groceries");
        assert_eq!(cleaned.note, None);
        assert!(clean(input("   ", "")).is_err());
        assert!(clean(input(&"a".repeat(201), "")).is_err());
    }
}
