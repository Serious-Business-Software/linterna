//! Where a game's clip files are found and what went wrong with them. Compiled on every target and never
//! names the web crate: the web player injects its own [`BytesOpener`].

mod director;
mod host;
mod stage;
mod worker;

use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use game::video::{ClipMeta, VideoId, VideoSet};
use render::video::{FrameRgba, VideoFrames};

/// The clip crate: byte sources, decoders, errors and limits.
pub use ::video::*;
pub use director::{VideoAudio, VideoDirector, VideoNotice, VideoTick};
pub use host::VideoHost;
pub use stage::stage_clip;
pub use worker::VideoWorker;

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
            #[cfg(not(target_os = "android"))]
            opener: Box::new(FileOpener),
            #[cfg(target_os = "android")]
            opener: Box::new(stage::ApkOpener),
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

fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The cached frames of one clip, the most recently used last.
struct Bucket {
    video: VideoId,
    used: u64,
    frames: Vec<(u32, FrameRgba)>,
}

struct Cache {
    store: VideoStore,
    set: &'static VideoSet,
    failures: VideoFailuresHandle,
    buckets: Vec<Bucket>,
    /// The one decoder for misses, on the clip that missed last.
    fallback: Option<(VideoId, VideoDecoder)>,
    clock: u64,
}

impl Cache {
    fn hit(&mut self, video: VideoId, frame: u32) -> Option<FrameRgba> {
        self.clock += 1;
        let bucket = self.buckets.iter_mut().find(|b| b.video == video)?;
        bucket.used = self.clock;
        let at = bucket.frames.iter().position(|f| f.0 == frame)?;
        bucket.frames[at..].rotate_left(1);
        bucket.frames.last().map(|f| f.1.clone())
    }

    /// Keeps `rgba`; with no bucket free a clip without one gets the least recently used one when `evict`.
    fn keep(&mut self, video: VideoId, frame: u32, rgba: FrameRgba, evict: bool) {
        self.clock += 1;
        let at = match self.buckets.iter().position(|b| b.video == video) {
            Some(at) => at,
            None => {
                if self.buckets.len() >= MAX_ACTIVE_CLIPS {
                    if !evict {
                        return;
                    }
                    let oldest = self.buckets.iter().enumerate().min_by_key(|(_, b)| b.used);
                    if let Some((oldest, _)) = oldest {
                        self.buckets.remove(oldest);
                    }
                }
                self.buckets.push(Bucket {
                    video,
                    used: 0,
                    frames: Vec::new(),
                });
                self.buckets.len() - 1
            }
        };
        let bucket = &mut self.buckets[at];
        bucket.used = self.clock;
        bucket.frames.retain(|f| f.0 != frame);
        if bucket.frames.len() >= FRAME_CACHE {
            bucket.frames.remove(0);
        }
        bucket.frames.push((frame, rgba));
    }

    fn decode(&mut self, meta: &ClipMeta, frame: u32) -> Result<FrameRgba, VideoError> {
        let open = self.fallback.take().filter(|(video, _)| *video == meta.id);
        let mut decoder = match open {
            Some((_, decoder)) => decoder,
            None => VideoDecoder::open(self.store.bytes(meta)?)?,
        };
        let mut pixels = Vec::new();
        let decoded = decoder.frame(frame, &mut pixels);
        let (width, height) = (decoder.headers().width, decoder.headers().height);
        // A decoder that is only waiting for bytes is kept to resume.
        if matches!(decoded, Ok(()) | Err(VideoError::Pending(_))) {
            self.fallback = Some((meta.id, decoder));
        }
        decoded?;
        Ok(FrameRgba {
            width,
            height,
            pixels: Arc::new(pixels),
        })
    }
}

/// Decoded frames by tick frame, decoding on the calling thread when one is missing. Clones share the cache:
/// `FRAME_CACHE` frames of each of `MAX_ACTIVE_CLIPS` clips; further clips are decoded on every miss.
#[derive(Clone)]
pub struct VideoCache {
    inner: Arc<Mutex<Cache>>,
}

impl VideoCache {
    /// An empty cache of `set`'s clips, read through `store`.
    pub fn new(store: VideoStore, set: &'static VideoSet) -> VideoCache {
        let cache = Cache {
            store,
            set,
            failures: VideoFailuresHandle::default(),
            buckets: Vec::new(),
            fallback: None,
            clock: 0,
        };
        VideoCache {
            inner: Arc::new(Mutex::new(cache)),
        }
    }

    /// Exactly `frame` of `video`; `None` past the end of the clip or when the clip is broken, which is
    /// recorded once and not tried again until the failures are cleared.
    pub fn get(&self, video: VideoId, frame: u32) -> Option<FrameRgba> {
        let mut cache = lock(&self.inner);
        let Some(meta) = cache.set.get(video) else {
            let error = VideoError::UnknownVideo(video.0).to_string();
            lock(&cache.failures).push(video, error);
            return None;
        };
        if frame >= meta.frames || lock(&cache.failures).get(video).is_some() {
            return None;
        }
        if let Some(found) = cache.hit(video, frame) {
            return Some(found);
        }
        match cache.decode(meta, frame) {
            Ok(rgba) => {
                cache.keep(video, frame, rgba.clone(), false);
                Some(rgba)
            }
            // The web's bytes are still in flight: try again later.
            Err(VideoError::Pending(_)) => None,
            Err(error) => {
                lock(&cache.failures).push(video, error.to_string());
                None
            }
        }
    }

    /// Keeps a frame decoded elsewhere, closing the least recently used other clip when full.
    pub fn insert(&self, video: VideoId, frame: u32, rgba: FrameRgba) {
        lock(&self.inner).keep(video, frame, rgba, true);
    }

    /// The frame if it is cached; nothing is decoded.
    fn peek(&self, video: VideoId, frame: u32) -> Option<FrameRgba> {
        lock(&self.inner).hit(video, frame)
    }

    /// The frames already decoded, decoding nothing on a miss: for a caller that must not block or fetch.
    pub fn ready(&self) -> ReadyFrames {
        ReadyFrames(self.clone())
    }

    /// The failures, shared with the worker and the runner.
    pub fn failures(&self) -> VideoFailuresHandle {
        lock(&self.inner).failures.clone()
    }

    /// Why `frame` of `video` cannot be drawn.
    pub fn error(&self, video: VideoId, frame: u32) -> Option<String> {
        let cache = lock(&self.inner);
        if let Some(error) = lock(&cache.failures).get(video) {
            return Some(error.to_string());
        }
        let meta = cache.set.get(video)?;
        (frame >= meta.frames)
            .then(|| format!("frame {frame} is past the clip's {} frames", meta.frames))
    }
}

/// [`VideoCache::ready`].
#[derive(Clone, Debug)]
pub struct ReadyFrames(VideoCache);

impl VideoFrames for ReadyFrames {
    fn frame(&self, video: VideoId, frame: u32) -> Option<FrameRgba> {
        self.0.peek(video, frame)
    }

    fn error(&self, video: VideoId, frame: u32) -> Option<String> {
        self.0.error(video, frame)
    }
}

impl VideoFrames for VideoCache {
    fn frame(&self, video: VideoId, frame: u32) -> Option<FrameRgba> {
        self.get(video, frame)
    }

    fn error(&self, video: VideoId, frame: u32) -> Option<String> {
        VideoCache::error(self, video, frame)
    }
}

impl std::fmt::Debug for VideoCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let cache = lock(&self.inner);
        f.debug_struct("VideoCache")
            .field("clips", &cache.set.len())
            .field("cached", &cache.buckets.len())
            .finish()
    }
}
