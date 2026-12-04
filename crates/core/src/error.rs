//! Error types of the core library. All messages are user-facing English text.

use std::path::PathBuf;

/// Every error `dj-core` can return.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Could not read {path}: {source}")]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("Could not write {path}: {source}")]
    Write {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error(
        "The file is not valid UTF-8. rekordbox always exports XML as UTF-8. Is this really a rekordbox export?"
    )]
    NotUtf8,

    #[error("The XML file is damaged or not a rekordbox export: {0}")]
    Xml(String),

    #[error(
        "The XML file has no DJ_PLAYLISTS/COLLECTION section. In rekordbox, use File > Export Collection in xml format."
    )]
    NoCollection,

    #[error("Database error: {0}")]
    Database(#[from] rusqlite::Error),

    #[error("Migration {file} failed: {source}")]
    Migration {
        file: String,
        #[source]
        source: rusqlite::Error,
    },

    #[error("The config file {path} is invalid: {message}")]
    Config { path: PathBuf, message: String },

    #[error("CSV export failed: {0}")]
    Csv(#[from] csv::Error),

    #[error(
        "No rekordbox XML has been imported yet. Run `dj import <file.xml>` or choose the file on the Home page."
    )]
    NoImport,

    #[error("{0}")]
    Input(String),
}

/// Result type of `dj-core`.
pub type Result<T> = std::result::Result<T, Error>;
