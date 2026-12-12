//! Desktop JSON save slots stored beside the user's game configuration.

use anyhow::{Context, bail};
use game::SaveSlot;
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::fs::{self, File, OpenOptions};
use std::io::{BufReader, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

/// A game's named save slots in the config directory's `saves` folder.
pub struct SaveSlots {
    dir: PathBuf,
}

impl SaveSlots {
    /// Uses the current directory when the game runs with its embedded config.
    pub fn next_to_config(config_path: Option<&Path>) -> Self {
        let dir = config_path
            .and_then(Path::parent)
            .unwrap_or_else(|| Path::new("."))
            .join("saves");
        Self { dir }
    }

    /// Slots in `dir`, such as `data_dir(app)` joined with `saves`. The folder is made by the first write.
    pub fn in_dir(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// The folder the slots are kept in.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn path(&self, name: &str) -> anyhow::Result<PathBuf> {
        if name.is_empty()
            || !name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
        {
            bail!("save slot names use letters, digits, underscores and hyphens");
        }
        Ok(self.dir.join(format!("{name}.json")))
    }

    /// Returns an empty slot if its file is absent, and an error if the JSON is invalid.
    pub fn read(&self, name: &str) -> anyhow::Result<Option<SaveSlot>> {
        self.read_json(name)
    }

    /// Reads any JSON document from a slot: `None` if its file is absent, an error if it is not valid `T`.
    pub fn read_json<T: DeserializeOwned>(&self, name: &str) -> anyhow::Result<Option<T>> {
        let path = self.path(name)?;
        match File::open(&path) {
            Ok(file) => serde_json::from_reader(BufReader::new(file))
                .with_context(|| format!("parsing save {}", path.display()))
                .map(Some),
            Err(err) if err.kind() == ErrorKind::NotFound => Ok(None),
            Err(err) => Err(err).with_context(|| format!("reading save {}", path.display())),
        }
    }

    /// Replaces a slot by rename after its full JSON has been written and flushed.
    pub fn write(&self, name: &str, slot: &SaveSlot) -> anyhow::Result<()> {
        self.write_json(name, slot)
    }

    /// Writes any JSON document to a slot the way [`SaveSlots::write`] does.
    pub fn write_json<T: Serialize>(&self, name: &str, value: &T) -> anyhow::Result<()> {
        self.write_bytes(name, &serde_json::to_vec(value)?)
    }

    /// Replaces a slot with `bytes` the way [`SaveSlots::write`] does: a temporary file, a sync and a rename.
    pub fn write_bytes(&self, name: &str, bytes: &[u8]) -> anyhow::Result<()> {
        let path = self.path(name)?;
        fs::create_dir_all(&self.dir)
            .with_context(|| format!("creating {}", self.dir.display()))?;
        let seq = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let temp = self
            .dir
            .join(format!(".{name}.{}.{seq}.tmp", std::process::id()));
        // The file closes at the end of this block, before the rename.
        let result = {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temp)
                .with_context(|| format!("creating {}", temp.display()))?;
            file.write_all(bytes).and_then(|()| file.sync_all())
        };
        let result = result.and_then(|()| fs::rename(&temp, &path));
        if result.is_err() {
            let _ = fs::remove_file(&temp);
        }
        result.with_context(|| format!("writing save {}", path.display()))
    }

    /// Moves a slot's file to `<name>-unreadable.json`, replacing an older one, so a save that could not be read is
    /// kept rather than overwritten. Does nothing if the slot has no file.
    pub fn set_aside(&self, name: &str) -> anyhow::Result<()> {
        let (path, aside) = (self.path(name)?, self.path(&format!("{name}-unreadable"))?);
        match fs::rename(&path, &aside) {
            Err(err) if err.kind() != ErrorKind::NotFound => {
                Err(err).with_context(|| format!("moving {} aside", path.display()))
            }
            _ => Ok(()),
        }
    }
}
