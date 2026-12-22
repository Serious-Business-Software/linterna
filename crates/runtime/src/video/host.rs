//! What a window does with video each tick: drive the director, ask the worker for the next frames, report each
//! broken clip once and carry the director's audio commands to the player.

#[cfg(feature = "audio")]
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::path::Path;

#[cfg(feature = "audio")]
use audio::{AudioBackend, AudioPlayer, PcmSource, PlayParams, captions::Captions};
use game::Event;
use game::video::{VideoId, VideoSet};
use video::{FRAME_CACHE, MAX_ACTIVE_CLIPS};

#[cfg(feature = "audio")]
use super::VideoAudio;
use super::{VideoCache, VideoDirector, VideoNotice, VideoStore, VideoTick, VideoWorker, lock};

/// The video state of one running session.
pub struct VideoHost {
    set: &'static VideoSet,
    director: VideoDirector,
    cache: VideoCache,
    worker: VideoWorker,
    /// Clips whose failure has been reported.
    reported: BTreeSet<VideoId>,
    #[cfg(feature = "audio")]
    voices: BTreeMap<VideoId, PcmSource>,
}

impl VideoHost {
    /// A host for `set`, reading clips from `videos` before the default folders.
    pub fn new(videos: Option<&Path>, set: &'static VideoSet, tick_rate: u32) -> VideoHost {
        let store = move || {
            let mut store = VideoStore::new();
            if let Some(dir) = videos {
                store.set_dir(dir);
            }
            store
        };
        VideoHost::build(set, tick_rate, store, VideoWorker::new)
    }

    /// A host that starts no thread: clips come from `store`, and [`VideoHost::pump`] does the decoding.
    pub fn inline(
        set: &'static VideoSet,
        tick_rate: u32,
        store: impl Fn() -> VideoStore,
    ) -> VideoHost {
        VideoHost::build(set, tick_rate, store, VideoWorker::inline)
    }

    fn build(
        set: &'static VideoSet,
        tick_rate: u32,
        store: impl Fn() -> VideoStore,
        worker: fn(VideoStore, &'static VideoSet, VideoCache) -> VideoWorker,
    ) -> VideoHost {
        let cache = VideoCache::new(store(), set);
        VideoHost {
            set,
            director: VideoDirector::new(set, tick_rate),
            worker: worker(store(), set, cache.clone()),
            cache,
            reported: BTreeSet::new(),
            #[cfg(feature = "audio")]
            voices: BTreeMap::new(),
        }
    }

    /// An inline host's decoding: the sound rings and up to `frames` of the frames wanted.
    pub fn pump(&self, frames: usize) {
        self.worker.pump(frames);
    }

    /// The frames to draw from.
    pub fn frames(&self) -> &VideoCache {
        &self.cache
    }

    /// Advances to state tick `tick` with its events. Each failed clip is among the notices once, and said on
    /// standard error.
    pub fn after_tick(&mut self, events: &[Event], tick: u32) -> VideoTick {
        let mut out = self.director.after_tick(events, tick);
        let mut notices = std::mem::take(&mut out.notices);
        let drained = lock(&self.cache.failures()).drain();
        notices.extend(
            drained
                .into_iter()
                .map(|(video, error)| VideoNotice::Failed { video, error }),
        );
        for notice in notices {
            if let VideoNotice::Failed { video, error } = &notice {
                if !self.reported.insert(*video) {
                    continue;
                }
                match self.set.get(*video) {
                    Some(meta) => eprintln!("video {}: {error}", meta.name),
                    None => eprintln!("video: {error}"),
                }
            }
            out.notices.push(notice);
        }
        for (video, frame) in self.upcoming(tick) {
            self.worker.request(video, frame);
        }
        out
    }

    /// The frames wanted soon: the one showing at `tick` and the next ones of the first clips playing.
    pub fn upcoming(&self, tick: u32) -> Vec<(VideoId, u32)> {
        let mut wanted = Vec::new();
        for (video, frame) in self
            .director
            .active(tick)
            .into_iter()
            .take(MAX_ACTIVE_CLIPS)
        {
            let Some(meta) = self.set.get(video) else {
                continue;
            };
            for ahead in 0..(FRAME_CACHE as u32).min(meta.frames) {
                wanted.push((video, (frame + ahead) % meta.frames));
            }
        }
        wanted
    }

    /// `after_tick`, carried to the player's voices and to the captions.
    #[cfg(feature = "audio")]
    pub fn step<B: AudioBackend>(
        &mut self,
        events: &[Event],
        tick: u32,
        audio: Option<&mut AudioPlayer<B>>,
        captions: Option<&mut Captions>,
    ) {
        let out = self.after_tick(events, tick);
        if let Some(audio) = audio {
            self.play(&out.audio, audio);
        }
        if let Some(captions) = captions {
            captions.set_video(&out.captions);
        }
    }

    /// Ends the voices and clears the video lines and the timeline, for a new session.
    #[cfg(feature = "audio")]
    pub fn restart<B: AudioBackend>(
        &mut self,
        audio: Option<&mut AudioPlayer<B>>,
        captions: Option<&mut Captions>,
    ) {
        if let Some(captions) = captions {
            captions.set_video(&[]);
        }
        match audio {
            Some(audio) => self.reset(audio),
            None => self.forget(),
        }
    }

    /// The sound of `video`, while it has a voice.
    #[cfg(feature = "audio")]
    pub fn source(&self, video: VideoId) -> Option<PcmSource> {
        self.voices.get(&video).cloned()
    }

    /// Carries out the audio commands of a tick.
    #[cfg(feature = "audio")]
    pub fn play<B: AudioBackend>(&mut self, commands: &[VideoAudio], audio: &mut AudioPlayer<B>) {
        for command in commands {
            match *command {
                VideoAudio::Start { video, looping } => self.start(video, 0, looping, audio),
                VideoAudio::Pause { video } => audio.pause_directed(id(video)),
                VideoAudio::Resume { video, sample } => {
                    if self.voices.contains_key(&video) {
                        audio.seek_directed(id(video), sample);
                        audio.resume_directed(id(video));
                    } else {
                        self.start(video, sample, false, audio);
                    }
                }
                VideoAudio::Seek { video, sample } => {
                    if self.voices.contains_key(&video) {
                        audio.seek_directed(id(video), sample);
                    } else {
                        self.start(video, sample, false, audio);
                        audio.pause_directed(id(video));
                    }
                }
                VideoAudio::Resync {
                    video,
                    sample,
                    running,
                    looping,
                } => {
                    self.stop(video, audio);
                    self.start(video, sample, looping, audio);
                    if !running {
                        audio.pause_directed(id(video));
                    }
                }
                VideoAudio::Loop { video, looping } => {
                    if let Some(source) = self.voices.get(&video) {
                        source.set_looping(looping);
                        audio.set_directed_looping(id(video), looping);
                    }
                }
                VideoAudio::Volume { video, volume } => {
                    if let Some(meta) = self.set.get(video) {
                        audio.set_directed_volume(id(video), gain(meta.volume) * gain(volume));
                    }
                }
                VideoAudio::Stop { video } => self.stop(video, audio),
            }
        }
    }

    #[cfg(feature = "audio")]
    fn start<B: AudioBackend>(
        &mut self,
        video: VideoId,
        sample: u64,
        looping: bool,
        audio: &mut AudioPlayer<B>,
    ) {
        let Some(meta) = self.set.get(video) else {
            return;
        };
        let source = PcmSource::new_at(meta.audio_rate, meta.audio_frames, sample);
        source.set_looping(looping);
        self.worker.attach_audio(video, source.clone());
        let params = PlayParams {
            bus: match meta.bus {
                game::video::VideoBus::Music => audio::Bus::Music,
                game::video::VideoBus::Sfx => audio::Bus::Sfx,
            },
            volume: gain(meta.volume),
            pan: 0.0,
            looping,
        };
        audio.play_directed(id(video), source.clone(), params);
        self.voices.insert(video, source);
    }

    #[cfg(feature = "audio")]
    fn stop<B: AudioBackend>(&mut self, video: VideoId, audio: &mut AudioPlayer<B>) {
        if self.voices.remove(&video).is_some() {
            audio.stop_directed(id(video));
            self.worker.detach_audio(video);
        }
    }

    /// Stops every voice and forgets the timeline and the failures, for a new session.
    #[cfg(feature = "audio")]
    pub fn reset<B: AudioBackend>(&mut self, audio: &mut AudioPlayer<B>) {
        let playing: Vec<VideoId> = self.voices.keys().copied().collect();
        for video in playing {
            self.stop(video, audio);
        }
        self.forget();
    }

    /// Forgets the timeline and the failures.
    pub fn forget(&mut self) {
        self.director.reset();
        lock(&self.cache.failures()).clear();
        self.reported.clear();
    }

    /// Ends the worker thread.
    pub fn shutdown(&mut self) {
        self.worker.shutdown();
    }
}

#[cfg(feature = "audio")]
fn id(video: VideoId) -> u32 {
    u32::from(video.0)
}

#[cfg(feature = "audio")]
fn gain(volume: u8) -> f32 {
    f32::from(volume) / 255.0
}

impl std::fmt::Debug for VideoHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VideoHost")
            .field("cache", &self.cache)
            .finish_non_exhaustive()
    }
}
