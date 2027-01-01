use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

/// Photos are reduced before they are sent, so this only stops oversized scans.
pub const MAX_DOCUMENT_BYTES: usize = 10 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DocumentKind {
    Receipt,
    Invoice,
    Contract,
    Statement,
    Tax,
    Insurance,
    Other,
}

impl DocumentKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Receipt => "receipt",
            Self::Invoice => "invoice",
            Self::Contract => "contract",
            Self::Statement => "statement",
            Self::Tax => "tax",
            Self::Insurance => "insurance",
            Self::Other => "other",
        }
    }

    /// A kind this version does not know is still listed, as "other".
    pub fn from_stored(value: &str) -> Self {
        match value {
            "receipt" => Self::Receipt,
            "invoice" => Self::Invoice,
            "contract" => Self::Contract,
            "statement" => Self::Statement,
            "tax" => Self::Tax,
            "insurance" => Self::Insurance,
            _ => Self::Other,
        }
    }
}

/// What the user can change on a document.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentInput {
    pub kind: DocumentKind,
    pub name: String,
    pub document_date: NaiveDate,
    pub note: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewDocument {
    #[serde(flatten)]
    pub details: DocumentInput,
    /// The file, in base64.
    pub content: String,
}

/// A checked document, ready to be stored.
pub struct StoredDocument {
    pub details: DocumentInput,
    pub content_type: &'static str,
    pub content: Vec<u8>,
}

/// The entry a document belongs to, enough to recognise it in a list.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentActivity {
    pub id: String,
    pub amount: Option<String>,
    pub currency: String,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Document {
    pub id: String,
    pub kind: DocumentKind,
    pub name: String,
    pub content_type: String,
    pub size: i64,
    pub document_date: String,
    pub note: Option<String>,
    pub activity: Option<DocumentActivity>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentContent {
    pub content_type: String,
    /// The file, in base64.
    pub content: String,
}
