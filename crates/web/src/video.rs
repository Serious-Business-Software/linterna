//! Video clips in the browser: a clip is fetched as it plays into a bounded window of bytes that the decoder
//! reads through `video::ClipBytes`. A read the window does not hold yet returns `Pending`, and the next polls
//! of the [`WebPump`] fetch it. Only the `fetch` submodule calls the browser, so the rest runs on the host.

#[cfg(target_arch = "wasm32")]
mod fetch;
mod playback;

pub use playback::VideoPlayback;

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use ::video::{ClipBytes, VideoError};
use game::video::ClipMeta;
use runtime::video::BytesOpener;

/// The most bytes a reader holds of its clip.
pub const WEB_FETCH_WINDOW: usize = 1 << 20;
/// The most bytes one fetch asks for.
pub const WEB_FETCH_CHUNK: usize = 256 << 10;
/// The most frames decoded in one animation frame.
pub const WEB_DECODE_SLICE_PACKETS: usize = 8;

/// One range of a clip to fetch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FetchRequest {
    /// Names the request when its bytes are delivered.
    pub serial: u64,
    pub url: String,
    pub offset: u64,
    pub len: u64,
}

/// Carries requests to the network. `poll` takes the new ones from the queue and delivers what has arrived.
pub trait Transport: Send {
    fn poll(&mut self, queue: &mut FetchQueue);
}

#[cfg(not(target_arch = "wasm32"))]
struct Offline;

#[cfg(not(target_arch = "wasm32"))]
impl Transport for Offline {
    fn poll(&mut self, _: &mut FetchQueue) {}
}

/// Where a response's first byte is in the clip, and the clip's length when the server said it, from the
/// status, the offset asked for and `Content-Range`. A server without ranges answers 200 from the start.
pub fn response_range(
    status: u16,
    offset: u64,
    content_range: Option<&str>,
) -> Result<(u64, Option<u64>), String> {
    match status {
        200 => Ok((0, None)),
        206 => {
            let parsed = content_range
                .and_then(|r| r.strip_prefix("bytes "))
                .and_then(|r| r.split_once('/'))
                .and_then(|(span, total)| Some((span.split_once('-')?.0, total)));
            Ok(match parsed {
                Some((start, total)) => (start.parse().unwrap_or(offset), total.parse().ok()),
                None => (offset, None),
            })
        }
        other => Err(format!("HTTP {other}")),
    }
}

/// Opens clips as `videos/<file>` beside the page, through the pump.
pub struct WebOpener {
    pump: WebPump,
}

impl WebOpener {
    pub fn new(pump: WebPump) -> WebOpener {
        WebOpener { pump }
    }
}

impl BytesOpener for WebOpener {
    fn open(
        &self,
        meta: &ClipMeta,
        _root: Option<&std::path::Path>,
        expected_len: u64,
    ) -> Result<Box<dyn ClipBytes>, VideoError> {
        let url = format!("videos/{}", meta.file);
        Ok(Box::new(self.pump.open(&url, expected_len)))
    }
}

/// Appends to `window`, which holds the clip from `start`, the part of `data` (the clip from `offset`) that
/// continues it, up to `limit` bytes of window. A chunk with a gap before it adds nothing.
pub fn append_chunk(window: &mut Vec<u8>, start: u64, offset: u64, data: &[u8], limit: usize) {
    let end = start + window.len() as u64;
    let Some(skip) = end.checked_sub(offset) else {
        return;
    };
    let Some(data) = usize::try_from(skip).ok().and_then(|s| data.get(s..)) else {
        return;
    };
    let room = limit.saturating_sub(window.len());
    window.extend_from_slice(&data[..data.len().min(room)]);
}

struct Reader {
    url: String,
    len: u64,
    /// The clip's bytes from `start`.
    window: Vec<u8>,
    start: u64,
    /// Where the decoder last read.
    at: u64,
    /// The serial of the request in flight.
    in_flight: Option<u64>,
    /// Why the clip cannot be read; `true` when its bytes are wrong rather than unreachable.
    failed: Option<(bool, String)>,
    /// A `WebClipBytes` is using this window.
    taken: bool,
}

impl Reader {
    fn end(&self) -> u64 {
        self.start + self.window.len() as u64
    }

    /// Moves the read point to `offset`, dropping the window when it does not reach there.
    fn seek(&mut self, offset: u64) {
        self.at = offset;
        if offset < self.start || offset > self.end() {
            self.window.clear();
            self.start = offset;
            self.in_flight = None;
        }
    }

    /// Frees what is behind the read point once the window is half full.
    fn trim(&mut self) {
        let behind = (self.at - self.start) as usize;
        if self.window.len() + WEB_FETCH_CHUNK > WEB_FETCH_WINDOW && behind > 0 {
            self.window.drain(..behind.min(self.window.len()));
            self.start = self.at;
        }
    }

    fn plan(&mut self) -> Option<(u64, u64)> {
        // A dropped reader is still filled: the open that failed with `Pending` retries over the same window.
        if self.in_flight.is_some() || self.failed.is_some() {
            return None;
        }
        self.trim();
        let room = (WEB_FETCH_WINDOW - self.window.len()) as u64;
        let left = self.len.saturating_sub(self.end());
        let len = left.min(room).min(WEB_FETCH_CHUNK as u64);
        (len > 0).then_some((self.end(), len))
    }
}

/// What every reader wants and holds.
#[derive(Default)]
pub struct FetchQueue {
    readers: Vec<Reader>,
    serial: u64,
}

impl FetchQueue {
    /// The requests to start now, at most one a reader.
    pub fn requests(&mut self) -> Vec<FetchRequest> {
        let mut out = Vec::new();
        for reader in &mut self.readers {
            if let Some((offset, len)) = reader.plan() {
                self.serial += 1;
                reader.in_flight = Some(self.serial);
                out.push(FetchRequest {
                    serial: self.serial,
                    url: reader.url.clone(),
                    offset,
                    len,
                });
            }
        }
        out
    }

    fn reader(&mut self, serial: u64) -> Option<&mut Reader> {
        self.readers
            .iter_mut()
            .find(|r| r.in_flight == Some(serial))
    }

    /// Takes the clip's bytes from `offset`; a server without ranges may start before the request did. Bytes
    /// of a request the reader has moved away from are ignored.
    pub fn deliver(&mut self, serial: u64, offset: u64, data: &[u8]) {
        if let Some(r) = self.reader(serial) {
            r.trim();
            append_chunk(&mut r.window, r.start, offset, data, WEB_FETCH_WINDOW);
        }
    }

    /// Ends a request. `total` is the file's length when the server said it, and must be the clip's.
    pub fn done(&mut self, serial: u64, total: Option<u64>) {
        if let Some(r) = self.reader(serial) {
            r.in_flight = None;
            if let Some(total) = total.filter(|total| *total != r.len) {
                let why = format!("{} is {total} bytes, not {}", r.url, r.len);
                r.failed = Some((true, why));
            }
        }
    }

    /// Ends a request that could not be served; the reader reports it from then on.
    pub fn fail(&mut self, serial: u64, why: &str) {
        if let Some(r) = self.reader(serial) {
            r.in_flight = None;
            r.failed = Some((false, format!("{}: {why}", r.url)));
        }
    }
}

fn lock<T: ?Sized>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The fetch pump the player, its opener and every [`WebClipBytes`] share. Poll it once an animation frame.
#[derive(Clone)]
pub struct WebPump {
    queue: Arc<Mutex<FetchQueue>>,
    transport: Arc<Mutex<Box<dyn Transport>>>,
}

impl Default for WebPump {
    fn default() -> WebPump {
        WebPump::new()
    }
}

impl WebPump {
    /// The browser's pump. Off the web it fetches nothing.
    pub fn new() -> WebPump {
        #[cfg(target_arch = "wasm32")]
        let transport = Box::new(fetch::BrowserTransport::default());
        #[cfg(not(target_arch = "wasm32"))]
        let transport = Box::new(Offline);
        WebPump::with_transport(transport)
    }

    pub fn with_transport(transport: Box<dyn Transport>) -> WebPump {
        WebPump {
            queue: Arc::default(),
            transport: Arc::new(Mutex::new(transport)),
        }
    }

    /// Starts new fetches and takes in what has arrived.
    pub fn poll(&self) {
        lock(&self.transport).poll(&mut lock(&self.queue));
    }

    /// A reader of the clip at `url`, `len` bytes long. It takes over the window of an earlier reader of the
    /// same clip that was dropped, so opening again after `Pending` keeps what was fetched.
    pub fn open(&self, url: &str, len: u64) -> WebClipBytes {
        let mut queue = lock(&self.queue);
        let idle = queue
            .readers
            .iter()
            .position(|r| !r.taken && r.url == url && r.len == len);
        let slot = idle.unwrap_or_else(|| {
            queue.readers.push(Reader {
                url: url.to_string(),
                len,
                window: Vec::new(),
                start: 0,
                at: 0,
                in_flight: None,
                failed: None,
                taken: false,
            });
            queue.readers.len() - 1
        });
        queue.readers[slot].taken = true;
        WebClipBytes {
            queue: self.queue.clone(),
            slot,
            len,
        }
    }
}

/// `video::ClipBytes` over a reader's window. Its length is the clip's before anything is fetched.
pub struct WebClipBytes {
    queue: Arc<Mutex<FetchQueue>>,
    slot: usize,
    len: u64,
}

impl WebClipBytes {
    /// How many bytes are held now.
    pub fn window_len(&self) -> usize {
        lock(&self.queue).readers[self.slot].window.len()
    }
}

impl std::fmt::Debug for WebClipBytes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WebClipBytes")
            .field("slot", &self.slot)
            .field("len", &self.len)
            .finish_non_exhaustive()
    }
}

impl Drop for WebClipBytes {
    fn drop(&mut self) {
        lock(&self.queue).readers[self.slot].taken = false;
    }
}

impl ClipBytes for WebClipBytes {
    fn len(&self) -> u64 {
        self.len
    }

    fn read_at(&mut self, offset: u64, out: &mut [u8]) -> Result<usize, VideoError> {
        let mut queue = lock(&self.queue);
        let reader = &mut queue.readers[self.slot];
        if let Some((corrupt, why)) = &reader.failed {
            let kind = if *corrupt {
                VideoError::Corrupt
            } else {
                VideoError::Io
            };
            return Err(kind(why.clone()));
        }
        if offset >= self.len || out.is_empty() {
            return Ok(0);
        }
        reader.seek(offset);
        let want = (self.len - offset).min(out.len().min(WEB_FETCH_WINDOW) as u64) as usize;
        let from = (offset - reader.start) as usize;
        match reader.window.get(from..from + want) {
            Some(bytes) => {
                out[..want].copy_from_slice(bytes);
                Ok(want)
            }
            None => Err(VideoError::Pending(format!(
                "{}: {want} bytes at {offset} are not fetched yet",
                reader.url
            ))),
        }
    }
}
