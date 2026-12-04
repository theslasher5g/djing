//! Core library of the KØVAR toolbox: rekordbox import, library checks,
//! Camelot logic and storage. Contains no user interface.

pub mod camelot;
pub mod check;
pub mod config;
pub mod db;
pub mod error;
pub mod model;
pub mod prep;
pub mod rekordbox;
pub mod summary;
mod text;
pub mod workspace;

pub use error::{Error, Result};
pub use model::{Library, Marker, MarkerKind, Playlist, Rgb, Track};
pub use workspace::Workspace;
