//! The native decode thread: it prepares the frames it is asked for and keeps attached audio rings full. It
//! never chooses a frame.

use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

#[cfg(feature = "audio")]
use audio::PcmSource;
use game::video::{ClipMeta, VideoId, VideoSet};
use render::video::FrameRgba;
#[cfg(feature = "audio")]
use video::AudioDecoder;
use video::{FRAME_CACHE, MAX_ACTIVE_CLIPS, VideoDecoder, VideoError};

use super::{VideoCache, VideoFailuresHandle, VideoStore, lock};

/// How long the thread sleeps between refills of an attached ring.
const REFILL: Duration = Duration::from_millis(5);

enum Message {
    Frame(VideoId, u32),
    #[cfg(feature = "audio")]
    Attach(VideoId, PcmSource),
    #[cfg(feature = "audio")]
    Detach(VideoId),
    Stop,
}

#[cfg(feature = "audio")]
struct Track {
    video: VideoId,
    decoder: AudioDecoder,
    source: PcmSource,
}

struct State {
    store: VideoStore,
    set: &'static VideoSet,
    cache: VideoCache,
    queue: VecDeque<(VideoId, u32)>,
    /// One decoder per clip, the most recently used last.
    decoders: Vec<(VideoId, VideoDecoder)>,
    /// Clips whose file matched its hash.
    verified: Vec<VideoId>,
    #[cfg(feature = "audio")]
    tracks: Vec<Track>,
    /// Sources whose clip's headers have not arrived yet.
    #[cfg(feature = "audio")]
    waiting: Vec<(VideoId, PcmSource)>,
    /// Whether a clip's hash is checked before decoding; not where that would fetch the whole clip first.
    hashes: bool,
}

impl State {
    fn new(store: VideoStore, set: &'static VideoSet, cache: VideoCache, hashes: bool) -> State {
        State {
            store,
            set,
            cache,
            queue: VecDeque::new(),
            decoders: Vec::new(),
            verified: Vec::new(),
            #[cfg(feature = "audio")]
            tracks: Vec::new(),
            #[cfg(feature = "audio")]
            waiting: Vec::new(),
            hashes,
        }
    }

    fn run(mut self, messages: Receiver<Message>) {
        loop {
            #[cfg(feature = "audio")]
            let attached = !self.tracks.is_empty();
            #[cfg(not(feature = "audio"))]
            let attached = false;
            let first = if !self.queue.is_empty() {
                None
            } else if attached {
                match messages.recv_timeout(REFILL) {
                    Ok(message) => Some(message),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            } else {
                let Ok(message) = messages.recv() else {
                    return;
                };
                Some(message)
            };
            for message in first.into_iter().chain(messages.try_iter()) {
                if !self.handle(message) {
                    return;
                }
            }
            self.pump(1);
        }
    }

    /// Takes in a message; `false` to stop.
    fn handle(&mut self, message: Message) -> bool {
        match message {
            Message::Frame(video, frame) => self.queue(video, frame),
            #[cfg(feature = "audio")]
            Message::Attach(video, source) => self.attach(video, source),
            #[cfg(feature = "audio")]
            Message::Detach(video) => {
                self.tracks.retain(|t| t.video != video);
                self.waiting.retain(|w| w.0 != video);
            }
            Message::Stop => return false,
        }
        true
    }

    /// Refills the sound rings and prepares up to `frames` queued frames, stopping at one whose bytes are
    /// still on their way.
    fn pump(&mut self, frames: usize) {
        #[cfg(feature = "audio")]
        {
            for (video, source) in std::mem::take(&mut self.waiting) {
                self.attach(video, source);
            }
            self.refill();
        }
        for _ in 0..frames {
            let Some((video, frame)) = self.queue.pop_front() else {
                break;
            };
            if !self.prepare(video, frame) {
                self.queue.push_front((video, frame));
                break;
            }
        }
    }

    /// Queues a frame, keeping the newest `FRAME_CACHE` requests of a clip.
    fn queue(&mut self, video: VideoId, frame: u32) {
        if self.queue.contains(&(video, frame)) {
            return;
        }
        if self.queue.iter().filter(|q| q.0 == video).count() >= FRAME_CACHE
            && let Some(oldest) = self.queue.iter().position(|q| q.0 == video)
        {
            self.queue.remove(oldest);
        }
        self.queue.push_back((video, frame));
    }

    /// `false` when the frame has to wait for bytes.
    fn prepare(&mut self, video: VideoId, frame: u32) -> bool {
        let failed = lock(&self.cache.failures()).get(video).is_some();
        let Some(meta) = self.set.get(video) else {
            return true;
        };
        if failed || frame >= meta.frames || self.cache.peek(video, frame).is_some() {
            return true;
        }
        match self.decode(meta, frame) {
            Ok(rgba) => self.cache.insert(video, frame, rgba),
            Err(VideoError::Pending(_)) => return false,
            Err(error) => self.fail(video, &error),
        }
        true
    }

    fn fail(&self, video: VideoId, error: &VideoError) {
        lock(&self.cache.failures()).push(video, error.to_string());
    }

    fn decode(&mut self, meta: &ClipMeta, frame: u32) -> Result<FrameRgba, VideoError> {
        let open = self.decoders.iter().position(|d| d.0 == meta.id);
        let (video, mut decoder) = match open {
            Some(at) => self.decoders.remove(at),
            None => {
                if self.hashes && !self.verified.contains(&meta.id) {
                    self.store.verify_hash(meta)?;
                    self.verified.push(meta.id);
                }
                (meta.id, VideoDecoder::open(self.store.bytes(meta)?)?)
            }
        };
        let mut pixels = Vec::new();
        let decoded = decoder.frame(frame, &mut pixels);
        let (width, height) = (decoder.headers().width, decoder.headers().height);
        // A decoder that is only waiting for bytes resumes where it was.
        if matches!(decoded, Ok(()) | Err(VideoError::Pending(_))) {
            if self.decoders.len() >= MAX_ACTIVE_CLIPS {
                self.decoders.remove(0);
            }
            self.decoders.push((video, decoder));
        }
        decoded?;
        Ok(FrameRgba {
            width,
            height,
            pixels: Arc::new(pixels),
        })
    }

    /// Feeds `source` from the clip's sound track; the decoder is kept when the clip already has one, and it
    /// follows a new source by its generation.
    #[cfg(feature = "audio")]
    fn attach(&mut self, video: VideoId, source: PcmSource) {
        if let Some(track) = self.tracks.iter_mut().find(|t| t.video == video) {
            track.source = source;
            return;
        }
        let Some(meta) = self.set.get(video) else {
            return;
        };
        let opened = self.store.bytes(meta).and_then(AudioDecoder::open);
        match opened {
            Ok(decoder) => self.tracks.push(Track {
                video,
                decoder,
                source,
            }),
            Err(VideoError::Pending(_)) => self.waiting.push((video, source)),
            Err(error) => {
                source.end();
                self.fail(video, &error);
            }
        }
    }

    #[cfg(feature = "audio")]
    fn refill(&mut self) {
        let mut broken = Vec::new();
        self.tracks.retain_mut(|t| match t.decoder.fill(&t.source) {
            Ok(_) | Err(VideoError::Pending(_)) => true,
            Err(error) => {
                t.source.end();
                broken.push((t.video, error));
                false
            }
        });
        for (video, error) in broken {
            self.fail(video, &error);
        }
    }
}

/// A handle to the decode thread; dropping it ends the thread.
pub struct VideoWorker {
    cache: VideoCache,
    messages: Sender<Message>,
    /// The state itself, when there is no thread and the owner pumps.
    inline: Option<Mutex<State>>,
    thread: Option<JoinHandle<()>>,
}

impl VideoWorker {
    /// Starts the thread, which reads clips through `store` and puts frames into `cache`. Where no thread can
    /// be started, requests are dropped and the cache decodes on a miss.
    pub fn new(store: VideoStore, set: &'static VideoSet, cache: VideoCache) -> VideoWorker {
        let (messages, receiver) = channel();
        let state = State::new(store, set, cache.clone(), true);
        let thread = std::thread::Builder::new()
            .name("video".into())
            .spawn(move || state.run(receiver))
            .ok();
        VideoWorker {
            cache,
            messages,
            inline: None,
            thread,
        }
    }

    /// A worker with no thread, for the browser: it works when [`VideoWorker::pump`] is called.
    pub fn inline(store: VideoStore, set: &'static VideoSet, cache: VideoCache) -> VideoWorker {
        VideoWorker {
            inline: Some(Mutex::new(State::new(store, set, cache.clone(), false))),
            cache,
            messages: channel().0,
            thread: None,
        }
    }

    /// Does an inline worker's work, decoding at most `frames` frames. A threaded one needs none.
    pub fn pump(&self, frames: usize) {
        if let Some(state) = &self.inline {
            lock(state).pump(frames);
        }
    }

    fn send(&self, message: Message) {
        match &self.inline {
            Some(state) => {
                lock(state).handle(message);
            }
            // A thread that is gone takes no more work.
            None => {
                let _ = self.messages.send(message);
            }
        }
    }

    /// Asks for `frame` of `video` ahead of time.
    pub fn request(&self, video: VideoId, frame: u32) {
        self.send(Message::Frame(video, frame));
    }

    /// Fills `source` with the clip's sound from the source's position, replacing the clip's previous source.
    #[cfg(feature = "audio")]
    pub fn attach_audio(&self, video: VideoId, source: PcmSource) {
        self.send(Message::Attach(video, source));
    }

    /// Stops filling the clip's source.
    #[cfg(feature = "audio")]
    pub fn detach_audio(&self, video: VideoId) {
        self.send(Message::Detach(video));
    }

    /// The frame if it is ready in the cache.
    pub fn cached(&self, video: VideoId, frame: u32) -> Option<FrameRgba> {
        self.cache.peek(video, frame)
    }

    /// The failures shared with the cache.
    pub fn failures(&self) -> VideoFailuresHandle {
        self.cache.failures()
    }

    /// Ends the thread and waits for it.
    pub fn shutdown(&mut self) {
        self.send(Message::Stop);
        if let Some(thread) = self.thread.take() {
            // A panicked thread has already stopped.
            let _ = thread.join();
        }
    }
}

impl Drop for VideoWorker {
    fn drop(&mut self) {
        self.shutdown();
    }
}

impl std::fmt::Debug for VideoWorker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VideoWorker")
            .field("running", &self.thread.is_some())
            .finish()
    }
}
