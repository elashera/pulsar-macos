//! The crate-wide error type for reading and parsing asset files.

use std::path::PathBuf;

use thiserror::Error;

/// Errors from reading the asset registry and its metadata from disk.
#[derive(Debug, Error)]
pub enum AssetError {
    /// A registry or metadata JSON document failed to parse.
    #[error("parse {what}")]
    ParseJson {
        /// The file that was being parsed.
        what: String,
        /// The underlying deserialization failure.
        #[source]
        source: serde_json::Error,
    },
    /// Opening or reading a local file failed.
    #[error("read {}", path.display())]
    ReadFile {
        /// The file that could not be read.
        path: PathBuf,
        /// The underlying I/O failure.
        #[source]
        source: std::io::Error,
    },
    /// A name from the registry was not a single safe path component
    /// (empty, contained separators, or was `.`/`..`).
    #[error("{label} must be a single safe path component, got {component:?}")]
    UnsafeComponent {
        /// Which input was rejected (e.g. `"asset file name"`).
        label: String,
        /// The offending value.
        component: String,
    },
}
