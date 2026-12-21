use thiserror::Error;

pub type Result<T> = std::result::Result<T, LocalApiError>;

#[derive(Debug, Error)]
pub enum LocalApiError {
    #[error("No accessible tailscaled named pipe found (checked: {checked:?})")]
    PipeNotFound { checked: Vec<String> },

    #[error("Failed to connect to named pipe '{path}': {source}")]
    PipeConnect {
        path: String,
        #[source]
        source: std::io::Error,
    },

    #[error("HTTP protocol error: {0}")]
    Http(String),

    #[error("LocalAPI returned HTTP {status} for {method} {path}: {body}")]
    ApiStatus {
        method: String,
        path: String,
        status: u16,
        body: String,
    },

    #[error("Failed to parse JSON from {context}: {source}")]
    Json {
        context: String,
        #[source]
        source: serde_json::Error,
    },

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Invalid parameter: {0}")]
    InvalidInput(String),
}
