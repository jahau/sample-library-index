//! Indexing, search and duplicate detection for local audio sample libraries.
//!
//! This crate opens audio files for reading only. The only files it writes are its own SQLite
//! database and the exports that the user asks for.

pub mod audio;
pub mod db;
pub mod duplicates;
pub mod export;
pub mod scan;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("The index database failed: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Audio(#[from] audio::AudioError),
    #[error(
        "This index was made by a newer version of Sample Library Index (format {found}, this version knows {supported})."
    )]
    NewerDatabase { found: i64, supported: i64 },
    #[error("The folder is not available. If it is on an external drive, connect the drive.")]
    Disconnected,
    #[error("Cancelled")]
    Cancelled,
    #[error("{0}")]
    Invalid(String),
}

pub type Result<T> = std::result::Result<T, Error>;

/// Stops a running operation from another thread.
#[derive(Clone, Debug, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
    pub fn check(&self) -> Result<()> {
        if self.is_cancelled() {
            Err(Error::Cancelled)
        } else {
            Ok(())
        }
    }
}
