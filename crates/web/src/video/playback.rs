//! The web player's video step: the runtime's `VideoHost` without a thread, fed by the [`WebPump`].

use audio::{AudioBackend, AudioPlayer, PcmSource, captions::Captions};
use game::Event;
use game::video::{VideoId, VideoSet};
use render::video::{FrameRgba, VideoFrames};
use runtime::video::{ReadyFrames, VideoHost, VideoStore, VideoTick};

use super::{WEB_DECODE_SLICE_PACKETS, WebOpener, WebPump};

/// One session's video in the browser.
pub struct VideoPlayback {
    host: VideoHost,
    pump: WebPump,
    captions: Vec<String>,
}

impl VideoPlayback {
    pub fn new(set: &'static VideoSet, tick_rate: u32, pump: WebPump) -> VideoPlayback {
        let store = || VideoStore::with_opener(Box::new(WebOpener::new(pump.clone())));
        VideoPlayback {
            host: VideoHost::inline(set, tick_rate, store),
            pump,
            captions: Vec::new(),
        }
    }

    /// Advances to state tick `tick` with its events.
    pub fn after_tick(&mut self, events: &[Event], tick: u32) -> VideoTick {
        let out = self.host.after_tick(events, tick);
        self.captions.clone_from(&out.captions);
        out
    }

    /// `after_tick`, carried to the player's voices and to the captions.
    pub fn step<B: AudioBackend>(
        &mut self,
        events: &[Event],
        tick: u32,
        audio: Option<&mut AudioPlayer<B>>,
        captions: Option<&mut Captions>,
    ) {
        let out = self.after_tick(events, tick);
        if let Some(audio) = audio {
            self.host.play(&out.audio, audio);
        }
        if let Some(captions) = captions {
            captions.set_video(&out.captions);
        }
    }

    /// Fetches, fills the sound rings and decodes a few of the frames wanted, never more than
    /// `WEB_DECODE_SLICE_PACKETS`. Call it once an animation frame.
    pub fn pump(&mut self) {
        self.pump.poll();
        self.host.pump(WEB_DECODE_SLICE_PACKETS);
    }

    /// Pumps, then the frame of the first clip showing at `tick`, if it is decoded.
    pub fn frame(&mut self, tick: u32) -> Option<FrameRgba> {
        self.pump();
        let (video, frame) = *self.host.upcoming(tick).first()?;
        self.frames().frame(video, frame)
    }

    /// What the renderer draws video items from: decoded frames only, so drawing never waits or fetches.
    pub fn frames(&self) -> ReadyFrames {
        self.host.frames().ready()
    }

    /// The caption lines of the last tick.
    pub fn captions(&self) -> &[String] {
        &self.captions
    }

    /// The sound of `video`, while it has a voice.
    pub fn source(&self, video: VideoId) -> Option<PcmSource> {
        self.host.source(video)
    }

    /// Forgets the timeline and ends the voices, for a new session.
    pub fn restart<B: AudioBackend>(
        &mut self,
        audio: Option<&mut AudioPlayer<B>>,
        captions: Option<&mut Captions>,
    ) {
        self.captions.clear();
        self.host.restart(audio, captions);
    }
}
