//! Where a game's clip files are found and what went wrong with them. Compiled on every target and never
//! names the web crate: the web player injects its own [`BytesOpener`].

use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};

use game::video::{ClipMeta, VideoId};
use video::{ClipBytes, FileBytes, MAX_CLIP_BYTES, VideoError};

/// The environment variable naming a videos folder.
pub const VIDEO_DIR_ENV: &str = "LINTERNA_VIDEO_DIR";
/// Most clips whose failure is kept.
const MAX_FAILURES: usize = 16;

/// Builds the [`ClipBytes`] for one clip.
pub trait BytesOpener: Send + Sync {
    /// Opens `meta.file` under `root`, the first videos root holding it (`None` when none does, and always on
    /// the web). `expected_len` is `meta.bytes`, for openers that must answer `len()` before reading.
    fn open(
        &self,
        meta: &ClipMeta,
        root: Option<&Path>,
        expected_len: u64,
    ) -> Result<Box<dyn ClipBytes>, VideoError>;
}

/// The default opener: the file under the root.
pub struct FileOpener;

impl BytesOpener for FileOpener {
    fn open(
        &self,
        meta: &ClipMeta,
        root: Option<&Path>,
        _expected_len: u64,
    ) -> Result<Box<dyn ClipBytes>, VideoError> {
        let root = root.ok_or_else(|| VideoError::NotFound(meta.file.to_string()))?;
        Ok(Box::new(FileBytes::open(&root.join(meta.file))?))
    }
}

/// The videos roots, searched in order, and how a clip found there is opened.
pub struct VideoStore {
    explicit: Option<PathBuf>,
    roots: Vec<PathBuf>,
    opener: Box<dyn BytesOpener>,
}

impl Default for VideoStore {
    fn default() -> VideoStore {
        VideoStore::new()
    }
}

impl VideoStore {
    /// The default roots: `LINTERNA_VIDEO_DIR`, the packaged `videos` folder, then `videos/` in the current
    /// folder (development and tests).
    pub fn new() -> VideoStore {
        let env = std::env::var_os(VIDEO_DIR_ENV)
            .filter(|dir| !dir.is_empty())
            .map(PathBuf::from);
        let exe = std::env::current_exe().ok();
        VideoStore::from_sources(env, exe.as_deref(), Path::new(""))
    }

    /// The default roots built from given values: the environment's folder, the executable (packaged clips are
    /// in `videos` beside it, or `../Resources/videos` in a macOS bundle) and the current folder.
    pub fn from_sources(env: Option<PathBuf>, exe: Option<&Path>, current: &Path) -> VideoStore {
        let mut roots: Vec<PathBuf> = env.into_iter().collect();
        if let Some(beside) = exe.and_then(Path::parent) {
            roots.push(beside.join("videos"));
            if let Some(contents) = beside.parent() {
                roots.push(contents.join("Resources/videos"));
            }
        }
        roots.push(current.join("videos"));
        VideoStore {
            explicit: None,
            roots,
            opener: Box::new(FileOpener),
        }
    }

    /// The default roots with `dir` searched first.
    pub fn in_dir(dir: impl Into<PathBuf>) -> VideoStore {
        let mut store = VideoStore::new();
        store.set_dir(dir);
        store
    }

    /// A store that opens clips through `opener`.
    pub fn with_opener(opener: Box<dyn BytesOpener>) -> VideoStore {
        let mut store = VideoStore::new();
        store.set_opener(opener);
        store
    }

    /// Replaces the opener.
    pub fn set_opener(&mut self, opener: Box<dyn BytesOpener>) {
        self.opener = opener;
    }

    /// Searches `dir` before every other root.
    pub fn set_dir(&mut self, dir: impl Into<PathBuf>) {
        self.explicit = Some(dir.into());
    }

    /// The first existing file for `meta.file` across the roots; `None` for a name that could leave a root.
    pub fn path_for(&self, meta: &ClipMeta) -> Option<PathBuf> {
        safe(meta.file).then(|| self.root_of(meta).map(|root| root.join(meta.file)))?
    }

    fn root_of(&self, meta: &ClipMeta) -> Option<&Path> {
        self.explicit
            .iter()
            .chain(&self.roots)
            .map(PathBuf::as_path)
            .find(|root| root.join(meta.file).is_file())
    }

    /// Opens a clip and checks its length against `meta.bytes`. It does not hash the file (see
    /// [`VideoStore::verify_hash`]).
    pub fn bytes(&mut self, meta: &ClipMeta) -> Result<Box<dyn ClipBytes>, VideoError> {
        if !safe(meta.file) {
            return Err(VideoError::UnsafePath(meta.file.to_string()));
        }
        let expected = u64::from(meta.bytes);
        if expected > MAX_CLIP_BYTES {
            return Err(VideoError::LimitExceeded(format!(
                "{} is {expected} bytes, over {MAX_CLIP_BYTES}",
                meta.file
            )));
        }
        // The web has no file system to search.
        let root = if cfg!(target_arch = "wasm32") {
            None
        } else {
            self.root_of(meta)
        };
        let bytes = self.opener.open(meta, root, expected)?;
        if bytes.len() != expected {
            return Err(VideoError::Corrupt(format!(
                "{} is {} bytes, not {expected}",
                meta.file,
                bytes.len()
            )));
        }
        Ok(bytes)
    }

    /// Streams the clip and compares its SHA-256 with `meta.sha256`.
    pub fn verify_hash(&mut self, meta: &ClipMeta) -> Result<(), VideoError> {
        let mut bytes = self.bytes(meta)?;
        video::verify_hash(&mut *bytes, meta.sha256)
    }
}

/// A relative path made only of plain names.
fn safe(file: &str) -> bool {
    !file.is_empty()
        && Path::new(file)
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
}

/// The first failure of each clip in this run, at most 16 clips.
#[derive(Debug, Default)]
pub struct VideoFailures {
    entries: Vec<(VideoId, String)>,
    drained: usize,
}

/// The failures shared by the frame cache, the worker and the runner.
pub type VideoFailuresHandle = Arc<Mutex<VideoFailures>>;

impl VideoFailures {
    /// No failures.
    pub fn new() -> VideoFailures {
        VideoFailures::default()
    }

    /// Records `error` for `video` unless the clip already failed or the list is full.
    pub fn push(&mut self, video: VideoId, error: String) {
        if self.entries.len() < MAX_FAILURES && self.get(video).is_none() {
            self.entries.push((video, error));
        }
    }

    /// The failures not yet handed out. They stay recorded, so a clip is reported once.
    pub fn drain(&mut self) -> Vec<(VideoId, String)> {
        let new = self.entries[self.drained..].to_vec();
        self.drained = self.entries.len();
        new
    }

    /// The error recorded for `video`.
    pub fn get(&self, video: VideoId) -> Option<&str> {
        self.entries
            .iter()
            .find(|(id, _)| *id == video)
            .map(|(_, error)| error.as_str())
    }

    /// Forgets everything, for a restarted session.
    pub fn clear(&mut self) {
        *self = VideoFailures::default();
    }
}
