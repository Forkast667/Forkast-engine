/// Errors returned by the engine. Messages never include RPC or data lake URLs,
/// because those often carry API keys.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("RPC {method}: {message}")]
    Rpc {
        method: &'static str,
        message: String,
    },
    #[error("history source: {0}")]
    Source(String),
    #[error("invalid XDR: {0}")]
    Xdr(#[from] stellar_xdr::Error),
    #[error("invalid JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("network settings: {0}")]
    Settings(String),
    #[error("{0}")]
    Plan(String),
    #[error("host setup: {0}")]
    Host(String),
}

pub type Result<T> = std::result::Result<T, Error>;
