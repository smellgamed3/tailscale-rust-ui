//! Cross-platform async Rust client for the Tailscale `tailscaled` LocalAPI.
//!
//! Supports Windows Named Pipes (`Service` & `UserDev`), macOS `sameuserproof`
//! loopback TCP with HTTP Basic Auth, and Unix Domain Sockets.

pub mod client;
pub mod dns_wire;
pub mod error;
pub mod pipe;
pub mod transport;
pub mod types;

pub use client::{LocalApiClient, ProgressCallback};
pub use dns_wire::{DecodedDnsAnswer, DecodedDnsMessage, decode_base64, decode_dns_query_bytes};
pub use error::{LocalApiError, Result};
pub use pipe::{
    PipeCandidate, PipeKind, WINDOWS_SERVICE_PIPE, auto_select_pipe, current_user_sid,
    discover_pipes, probe_pipe, windows_dev_pipe,
};
pub use transport::{
    Endpoint, EndpointCandidate, EndpointKind, auto_select_endpoint, discover_endpoints,
    encode_base64,
};
pub use types::*;
