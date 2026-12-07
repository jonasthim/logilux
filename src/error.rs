#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Store(#[from] crate::store::StoreError),
    #[error(transparent)]
    Model(#[from] crate::model::ModelError),
    #[error("{0}")]
    Protocol(String),
    #[error("{0}")]
    Unavailable(String),
    #[error("Operation timed out")]
    Timeout,
}
pub type Result<T> = std::result::Result<T, Error>;
