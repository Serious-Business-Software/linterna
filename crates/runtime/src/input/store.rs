//! Storage adapters for the controls settings document.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use super::{ControlsSettings, Diagnostic};

/// Why a store could not read or replace the saved document.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum StoreError {
    #[error("controls settings cannot be read: {0}")]
    Read(String),
    #[error("controls settings cannot be written: {0}")]
    Write(String),
}

/// Where a host keeps the whole controls settings document. A missing document is empty
/// settings, and a failed save leaves the previous document in place.
pub trait ControlsStore {
    /// Reads the saved document with a diagnostic for everything that had to be skipped.
    fn load(&self) -> Result<(ControlsSettings, Vec<Diagnostic>), StoreError>;

    /// Replaces the saved document.
    fn save(&mut self, settings: &ControlsSettings) -> Result<(), StoreError>;
}

/// In-memory storage, shared by tests and by hosts without a filesystem.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MemoryStore {
    text: String,
    fail_writes: bool,
}

impl MemoryStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts from saved text, as if a previous session had written it.
    pub fn from_text(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            fail_writes: false,
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// Makes the next saves fail, for exercising the failed-write path.
    pub fn fail_writes(&mut self, fail: bool) {
        self.fail_writes = fail;
    }
}

impl ControlsStore for MemoryStore {
    fn load(&self) -> Result<(ControlsSettings, Vec<Diagnostic>), StoreError> {
        Ok(if self.text.is_empty() {
            (ControlsSettings::default(), Vec::new())
        } else {
            ControlsSettings::decode(&self.text)
        })
    }

    fn save(&mut self, settings: &ControlsSettings) -> Result<(), StoreError> {
        if self.fail_writes {
            return Err(StoreError::Write("writes are disabled".into()));
        }
        self.text = settings.encode();
        Ok(())
    }
}

/// A settings JSON file, replaced through a sibling temporary file and a rename so a reader
/// always sees one whole document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileStore {
    path: PathBuf,
}

impl FileStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn temp_path(&self) -> PathBuf {
        let mut name = self.path.file_name().unwrap_or_default().to_os_string();
        name.push(".tmp");
        self.path.with_file_name(name)
    }
}

impl ControlsStore for FileStore {
    fn load(&self) -> Result<(ControlsSettings, Vec<Diagnostic>), StoreError> {
        match fs::read_to_string(&self.path) {
            Ok(text) => Ok(ControlsSettings::decode(&text)),
            Err(error) if error.kind() == ErrorKind::NotFound => {
                Ok((ControlsSettings::default(), Vec::new()))
            }
            Err(error) => Err(StoreError::Read(error.to_string())),
        }
    }

    fn save(&mut self, settings: &ControlsSettings) -> Result<(), StoreError> {
        let write = |error: std::io::Error| StoreError::Write(error.to_string());
        if let Some(dir) = self.path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
            fs::create_dir_all(dir).map_err(write)?;
        }
        fs::write(self.temp_path(), settings.encode()).map_err(write)?;
        fs::rename(self.temp_path(), &self.path).map_err(write)
    }
}
