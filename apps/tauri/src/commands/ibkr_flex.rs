//! Direct, read-only Interactive Brokers import through the Flex Web Service.

use crate::profiles::ProfileAccess;
use wealthfolio_connect::ibkr_flex::{
    IbkrFlexConfigUpdate, IbkrFlexConnectionTest, IbkrFlexStatus, IbkrFlexSyncResult,
};
use wealthfolio_core::errors::PublicError;

#[tauri::command]
pub async fn get_ibkr_flex_status(context: ProfileAccess) -> Result<IbkrFlexStatus, PublicError> {
    let context = context.context().map_err(|_| PublicError::internal())?;
    context
        .ibkr_flex_service()
        .get_status()
        .map_err(|error| error.public_error())
}

#[tauri::command]
pub async fn update_ibkr_flex_config(
    context: ProfileAccess,
    config: IbkrFlexConfigUpdate,
) -> Result<IbkrFlexStatus, PublicError> {
    let context = context.context().map_err(|_| PublicError::internal())?;
    context
        .ibkr_flex_service()
        .update_config(config)
        .await
        .map_err(|error| error.public_error())
}

#[tauri::command]
pub async fn delete_ibkr_flex_token(context: ProfileAccess) -> Result<(), PublicError> {
    let context = context.context().map_err(|_| PublicError::internal())?;
    context
        .ibkr_flex_service()
        .delete_token()
        .map_err(|error| error.public_error())
}

#[tauri::command]
pub async fn test_ibkr_flex_connection(
    context: ProfileAccess,
) -> Result<IbkrFlexConnectionTest, PublicError> {
    let context = context.context().map_err(|_| PublicError::internal())?;
    context
        .ibkr_flex_service()
        .test_connection()
        .await
        .map_err(|error| error.public_error())
}

#[tauri::command]
pub async fn sync_ibkr_flex(context: ProfileAccess) -> Result<IbkrFlexSyncResult, PublicError> {
    let context = context.context().map_err(|_| PublicError::internal())?;
    context
        .ibkr_flex_service()
        .sync()
        .await
        .map_err(|error| error.public_error())
}
