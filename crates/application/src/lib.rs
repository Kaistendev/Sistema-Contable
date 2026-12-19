use thiserror::Error;

pub use accounting_domain as domain;

#[derive(Debug, Error)]
pub enum ApplicationError {
    #[error("The requested record was not found")]
    NotFound,
    #[error("The request is not authorized")]
    Forbidden,
    #[error("The submitted data is invalid")]
    Validation,
    #[error("A record with the same key already exists")]
    Conflict,
    #[error("The operation could not be completed")]
    Internal,
}
