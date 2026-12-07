//! Core library of the KØVAR toolbox: rekordbox import, library checks,
//! Camelot logic and storage. Contains no user interface.

pub mod bridge;
pub mod calc;
pub mod camelot;
pub mod check;
pub mod clip;
pub mod clock;
pub mod config;
pub mod date;
pub mod db;
pub mod error;
pub mod finder;
pub mod gigs;
pub mod loudness;
pub mod markers;
pub mod model;
pub mod planner;
pub mod practice;
pub mod prep;
pub mod reels;
pub mod rekordbox;
pub mod report;
pub mod sorter;
pub mod summary;
pub mod tempo;
mod text;
pub mod tracklist;
pub mod wishlist;
pub mod workspace;

pub use error::{Error, Result};
pub use model::{Library, Marker, MarkerKind, Playlist, Rgb, Track};
pub use workspace::Workspace;
