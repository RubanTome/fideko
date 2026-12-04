//! Errors of the IBKR Flex import, with stable public codes the UI translates.
//!
//! Variants carry no request data: the Flex token travels in request URLs, so
//! nothing derived from a request or response body is kept here.

use thiserror::Error;
use wealthfolio_core::errors::PublicError;

#[derive(Debug, Error)]
pub enum IbkrFlexError {
    #[error("No Flex token is stored")]
    TokenMissing,
    #[error("No Flex Query ID is configured")]
    QueryIdMissing,
    #[error("No IBKR account is linked")]
    NoLinkedAccount,
    #[error("The Flex token format is invalid")]
    InvalidTokenFormat,
    #[error("The Flex Query ID format is invalid")]
    InvalidQueryId,
    #[error("The IBKR account ID format is invalid")]
    InvalidAccountId,
    #[error("An IBKR account is linked more than once")]
    DuplicateLink,
    #[error("A linked local account does not exist")]
    LinkedAccountNotFound,
    #[error("IBKR reports that the Flex token has expired")]
    TokenExpired,
    #[error("IBKR rejected the Flex token")]
    TokenInvalid,
    #[error("IBKR rejected the Flex Query ID")]
    QueryInvalid,
    #[error("IBKR refused the request from this IP address")]
    IpRestricted,
    #[error("IBKR refused the request (code {0})")]
    Refused(String),
    #[error("IBKR is still generating the statement")]
    StillGenerating,
    #[error("IBKR could not be reached")]
    Unreachable,
    #[error("IBKR returned an unexpected response")]
    BadResponse,
    #[error("IBKR returned a statement that is not in XML format")]
    NotXml,
    #[error("IBKR returned a download address outside interactivebrokers.com")]
    UntrustedHost,
    #[error("An IBKR Flex sync is already running")]
    SyncInProgress,
    #[error("IBKR refused the requested statement period")]
    PeriodRefused,
    #[error(transparent)]
    Core(#[from] wealthfolio_core::Error),
}

pub type Result<T> = std::result::Result<T, IbkrFlexError>;

impl IbkrFlexError {
    /// Stable code, also stored in the last sync result for the UI to translate.
    pub fn code(&self) -> String {
        match self {
            Self::Core(error) => return error.public_error().error_code,
            Self::Refused(_) => "IBKR_REFUSED",
            Self::TokenMissing => "IBKR_TOKEN_MISSING",
            Self::QueryIdMissing => "IBKR_QUERY_ID_MISSING",
            Self::NoLinkedAccount => "IBKR_NO_LINKED_ACCOUNT",
            Self::InvalidTokenFormat => "IBKR_INVALID_TOKEN_FORMAT",
            Self::InvalidQueryId => "IBKR_INVALID_QUERY_ID",
            Self::InvalidAccountId => "IBKR_INVALID_ACCOUNT_ID",
            Self::DuplicateLink => "IBKR_DUPLICATE_LINK",
            Self::LinkedAccountNotFound => "IBKR_LINKED_ACCOUNT_NOT_FOUND",
            Self::TokenExpired => "IBKR_TOKEN_EXPIRED",
            Self::TokenInvalid => "IBKR_TOKEN_INVALID",
            Self::QueryInvalid => "IBKR_QUERY_INVALID",
            Self::IpRestricted => "IBKR_IP_RESTRICTED",
            Self::StillGenerating => "IBKR_STILL_GENERATING",
            Self::Unreachable => "IBKR_UNREACHABLE",
            Self::BadResponse => "IBKR_BAD_RESPONSE",
            Self::NotXml => "IBKR_NOT_XML",
            Self::UntrustedHost => "IBKR_UNTRUSTED_HOST",
            Self::SyncInProgress => "IBKR_SYNC_IN_PROGRESS",
            Self::PeriodRefused => "IBKR_PERIOD_REFUSED",
        }
        .to_string()
    }

    /// The error as it may cross the API boundary.
    pub fn public_error(&self) -> PublicError {
        if let Self::Core(error) = self {
            return error.public_error();
        }
        PublicError {
            error_code: self.code(),
            message: self.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn core_errors_keep_their_redacted_public_form() {
        let error = IbkrFlexError::from(wealthfolio_core::Error::Unexpected(
            "secret-token /private/path".into(),
        ));
        let public = error.public_error();
        assert_eq!(public.error_code, "internal_error");
        assert!(!public.message.contains("secret-token"));
    }

    #[test]
    fn ibkr_errors_have_stable_codes() {
        assert_eq!(IbkrFlexError::TokenExpired.code(), "IBKR_TOKEN_EXPIRED");
        assert_eq!(
            IbkrFlexError::Refused("1020".into()).public_error().message,
            "IBKR refused the request (code 1020)"
        );
    }
}
