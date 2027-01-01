//! Receipts, invoices, contracts and other papers kept with the finances.

mod model;
mod service;

pub use model::{
    Document, DocumentActivity, DocumentContent, DocumentInput, DocumentKind, NewDocument,
    StoredDocument, MAX_DOCUMENT_BYTES,
};
pub use service::{DocumentRepositoryTrait, DocumentService};
