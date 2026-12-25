//! The files through which an agent and the windows of a game meet (contract rules 18 to 20): `<dir>/.linterna/live/`. Any
//! process may write there, so a file is believed only as far as it can be checked.
//!
//! - `<window>.json`: a window that lives, for which game, renewed each second.

use crate::files;
use crate::shelf::ToolsError;
use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// How often a window renews its file, and how long one that does not counts as live.
pub(crate) const RENEW: Duration = Duration::from_secs(1);
const LIVE: Duration = Duration::from_secs(5);
/// The most bytes of a window's file.
const SMALL: usize = 1024;
/// The most files looked at in one go.
const FILES: usize = 10_000;

#[derive(Serialize, Deserialize)]
struct Beat {
    game: String,
    /// When it was last renewed, in milliseconds of Unix time.
    renewed: u64,
}

/// The mailbox of one tools folder.
#[derive(Clone, Debug)]
pub(crate) struct Mailbox {
    dir: PathBuf,
}

impl Mailbox {
    pub fn new(dir: &Path) -> Mailbox {
        Mailbox { dir: dir.into() }
    }

    fn folder(&self, make: bool) -> io::Result<PathBuf> {
        files::folder(&self.dir, &[".linterna", "live"], make)
    }

    pub fn write<T: Serialize>(&self, file: &str, value: &T) -> Result<(), ToolsError> {
        let text = serde_json::to_string(value).expect("the mailbox holds only JSON");
        let folder = self.folder(true);
        let written = folder.and_then(|folder| files::write(&folder.join(file), &text));
        written.map_err(|e| ToolsError::file(file, e))
    }

    fn text(&self, file: &str, limit: usize) -> io::Result<String> {
        files::read(&self.folder(false)?.join(file), limit)
    }

    fn json<T: for<'a> Deserialize<'a>>(&self, file: &str, limit: usize) -> Option<T> {
        serde_json::from_str(&self.text(file, limit).ok()?).ok()
    }

    pub fn remove(&self, file: &str) {
        if let Ok(folder) = self.folder(false) {
            let _ = std::fs::remove_file(folder.join(file));
        }
    }

    /// The names of the mailbox's files, up to a number no honest use comes near.
    pub fn files(&self) -> Result<Vec<String>, ToolsError> {
        let entries = match self.folder(false).and_then(std::fs::read_dir) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            entries => entries.map_err(|e| ToolsError::file(".linterna/live", e))?,
        };
        let files = entries.take(FILES).flatten();
        let files = files.filter(|entry| entry.file_type().is_ok_and(|kind| !kind.is_dir()));
        Ok(files
            .filter_map(|entry| entry.file_name().into_string().ok())
            .collect())
    }

    pub fn beat(&self, window: &str, game: &str, now: Duration) -> Result<(), ToolsError> {
        let (game, renewed) = (game.into(), now.as_millis() as u64);
        self.write(&format!("{window}.json"), &Beat { game, renewed })
    }

    /// The live windows, by name, each with its game. A file from the future, as after the clock was set back, counts as one
    /// from as long ago.
    pub fn windows(&self, now: Duration) -> Result<Vec<(String, String)>, ToolsError> {
        let live = |file: String| {
            let window = file.strip_suffix(".json").filter(|w| !w.contains('.'))?;
            let beat: Beat = self.json(&file, SMALL)?;
            let apart = now.abs_diff(Duration::from_millis(beat.renewed));
            (apart < LIVE).then(|| (window.to_string(), beat.game))
        };
        let mut windows: Vec<_> = self.files()?.into_iter().filter_map(live).collect();
        windows.sort();
        Ok(windows)
    }

    /// Removes the files of windows that are not live.
    pub fn sweep(&self, now: Duration) -> Result<(), ToolsError> {
        let live = self.windows(now)?;
        for file in self.files()? {
            let window = file.split('.').next().unwrap_or_default();
            let ours = file.ends_with(".json") || file.ends_with(".tmp");
            if ours && !live.iter().any(|(name, _)| name == window) {
                self.remove(&file);
            }
        }
        Ok(())
    }
}
