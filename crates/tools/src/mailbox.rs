//! The files through which an agent and the windows of a game meet (contract rules 18 to 20): `<dir>/.linterna/live/`. Any
//! process may write there, so a file is believed only as far as it can be checked.
//!
//! - `<window>.json`: a window that lives, for which game, renewed each second.
//! - `<window>.<token>.request.json` and `<window>.<token>.tool.json`: a request, and the new tool it may bring.
//! - `<window>.<tool>.result.json`: what became of a tool in that window.

use crate::files;
use crate::history::{Edit, History};
use crate::shelf::ToolsError;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// How often a window renews its file, and how long one that does not counts as live.
pub(crate) const RENEW: Duration = Duration::from_secs(1);
const LIVE: Duration = Duration::from_secs(5);
/// The most bytes of a request or a window's file, and of a result.
const SMALL: usize = 1024;
const RESULT: usize = 256 * 1024;
/// The most files looked at in one go.
const FILES: usize = 10_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// The window has not answered yet.
    Requested,
    Open,
    /// Closed with Done, which applies.
    Done,
    Closed,
    /// It did not open, for the reason given.
    Refused,
}

/// What a window says of a tool.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub tool: String,
    pub status: Status,
    /// At most one for each pointer: its value when the tool opened, and now.
    #[serde(default)]
    pub edits: Vec<Edit>,
    /// Whether the config file has the edits.
    #[serde(default)]
    pub applied: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// The last request the window took, which it fills in itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request: Option<String>,
}

impl Report {
    pub fn of(tool: &str, status: Status, history: &History) -> Report {
        Report {
            tool: tool.into(),
            status,
            edits: history.since_open(),
            applied: history.unapplied().is_empty(),
            reason: None,
            request: None,
        }
    }

    pub fn refused(tool: &str, why: &str) -> Report {
        Report {
            tool: tool.into(),
            status: Status::Refused,
            edits: Vec::new(),
            applied: false,
            reason: Some(why.into()),
            request: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Action {
    /// Open the saved tool, or the one waiting beside the request.
    Open,
    OpenNew,
    Close,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Request {
    pub tool: String,
    pub action: Action,
}

#[derive(Serialize, Deserialize)]
struct Beat {
    game: String,
    /// When it was last renewed, in milliseconds of Unix time.
    renewed: u64,
}

pub(crate) const REQUEST: &str = "request";
pub(crate) const TOOL: &str = "tool";
pub(crate) const RESULTS: &str = "result";

/// The name of one of `window`'s files.
pub(crate) fn file(window: &str, part: &str, kind: &str) -> String {
    format!("{window}.{part}.{kind}.json")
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

    pub fn text(&self, file: &str, limit: usize) -> io::Result<String> {
        files::read(&self.folder(false)?.join(file), limit)
    }

    fn json<T: for<'a> Deserialize<'a>>(&self, file: &str, limit: usize) -> Option<T> {
        serde_json::from_str(&self.text(file, limit).ok()?).ok()
    }

    pub fn request(&self, file: &str) -> Option<Request> {
        self.json(file, SMALL)
    }

    pub fn report(&self, window: &str, tool: &str) -> Option<Report> {
        self.json(&file(window, tool, RESULTS), RESULT)
    }

    pub fn remove(&self, file: &str) {
        if let Ok(folder) = self.folder(false) {
            let _ = std::fs::remove_file(folder.join(file));
        }
    }

    pub fn has(&self, file: &str) -> bool {
        self.folder(false)
            .is_ok_and(|folder| folder.join(file).exists())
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

    /// The windows' requests, the oldest first, then by name.
    pub fn requests(&self, window: &str) -> Result<Vec<String>, ToolsError> {
        let mut found = self.files()?;
        found.retain(|file| part(file, window, REQUEST).is_some());
        found.sort_by_cached_key(|file| (self.time(file), file.clone()));
        Ok(found)
    }

    pub fn time(&self, file: &str) -> Option<SystemTime> {
        let path = self.folder(false).ok()?.join(file);
        std::fs::symlink_metadata(path).ok()?.modified().ok()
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

/// The middle part of a file of `window` and `kind`: a request's token or a tool's name.
pub(crate) fn part<'a>(file: &'a str, window: &str, kind: &str) -> Option<&'a str> {
    let mut parts = file.split('.');
    let [w, part, k, "json"] = [parts.next()?, parts.next()?, parts.next()?, parts.next()?] else {
        return None;
    };
    (w == window && k == kind && parts.next().is_none()).then_some(part)
}
