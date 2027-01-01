use crate::profiles::ProfileAccess;
use wealthfolio_core::documents::{Document, DocumentContent, DocumentInput, NewDocument};

#[tauri::command]
pub async fn list_documents(state: ProfileAccess) -> Result<Vec<Document>, String> {
    let context = state.context()?;
    context
        .document_service()
        .list()
        .map_err(|e| format!("Failed to list documents: {}", e))
}

#[tauri::command]
pub async fn get_document_content(
    id: String,
    state: ProfileAccess,
) -> Result<DocumentContent, String> {
    let context = state.context()?;
    context
        .document_service()
        .content(&id)
        .map_err(|e| format!("Failed to open document: {}", e))
}

#[tauri::command]
pub async fn create_document(
    document: NewDocument,
    state: ProfileAccess,
) -> Result<Document, String> {
    let context = state.context()?;
    context
        .document_service()
        .create(document)
        .await
        .map_err(|e| format!("Failed to add document: {}", e))
}

#[tauri::command]
pub async fn update_document(
    id: String,
    details: DocumentInput,
    state: ProfileAccess,
) -> Result<Document, String> {
    let context = state.context()?;
    context
        .document_service()
        .update(&id, details)
        .await
        .map_err(|e| format!("Failed to update document: {}", e))
}

#[tauri::command]
pub async fn delete_document(id: String, state: ProfileAccess) -> Result<(), String> {
    let context = state.context()?;
    context
        .document_service()
        .delete(&id)
        .await
        .map_err(|e| format!("Failed to delete document: {}", e))
}

#[tauri::command]
pub async fn set_activity_documents(
    activity_id: String,
    document_ids: Vec<String>,
    state: ProfileAccess,
) -> Result<(), String> {
    let context = state.context()?;
    context
        .document_service()
        .set_for_activity(&activity_id, document_ids)
        .await
        .map_err(|e| format!("Failed to attach documents: {}", e))
}
