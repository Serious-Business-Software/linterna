# Linterna video playback contract (VP)

## Purpose and scope

Give Linterna games video playback for cutscenes, intros, attract-mode loops and in-world screens: play, pause, stop, loop, seek, skip, an end event, volume through the existing audio buses, and captions through the existing captions system. Video is presentation: which frame shows is an integer function of the simulation tick, never wall time, so replays, headless runs, `linterna::screenshot`, clips, bug reports and captures pick the same frame at the same tick. Starting, pausing, stopping, seeking and skipping are driven by game events (skip is game policy over recorded input), so they record and replay. Decoding runs off the main thread on native targets, streams from loose files rather than embedding them, and keeps memory bounded. The same codec stack compiles and runs on macOS, Linux, web (wasm32 + WebGL2), iOS and Android; Windows is compile-checked only, since the engine does not ship Windows yet.

The contract covers: the format and decoder choice and why; the pure integer timeline and frame selection; the `game::video` types, the `Game::videos` hook, `DrawCtx::tick`, `DrawItem::Video` and `TickCtx::video`; the new `video` crate (Ogg demux, Theora decode, Vorbis audio decode, RGBA conversion, seek, failure handling, caps, bench); the `audio` additions (`PcmSource`, directed streams in the mixer, video caption ingress in `Captions`); the `render` additions (`VideoFrames`, the video texture path, `Pipe::Video`); the host side (`runtime::video`: clip store, director, worker, notices, captions, audio commands) on the desktop/iOS/Android runner and the web player; the `linterna` facade and `Play` hooks; the `cargo xtask assets` `videos` section, generated `src/videos.rs`, the generated test clip and its license record; per-platform packaging of loose files; failure behaviour; the headless bench; and conformance tests.

Outside this contract: H.264, HEVC, VP9, AV1, Opus and Matroska/WebM containers (rejected below with evidence); decoding inside the HTML `<video>` element; hardware-accelerated decode; alpha video (Theora has no alpha; RGBA output is opaque); runtime encoding (an MIT encoder from `oxideav-theora` is used only by the offline test-clip generator); styled captions (captions are plain text, like sound captions); more than one playhead per clip id (rule 18); network URLs other than the page-relative fetch on the web; and Windows packaging beyond the side-by-side `videos` folder.

## Current path (checked 2026-12-20 on `develop` 0cd71353)

- The facade `crates/linterna` re-exports the engine crates and `runtime`. `Play<G>` (`crates/linterna/src/lib.rs`) has `captions(bool)`, `sounds(Sounds)`, `asset_dir`, `quality`, `bug_reports`, and builds `runtime::game_runner::PlayOptions`. The window loop is `crates/runtime/src/game_runner.rs`: per tick it calls `step_profiled`, then `G::audio_settings`, `audio.handle_events_at(...)`, `captions.hear(...)`; drawing is `G::draw_with(state, &DrawCtx, &mut curr)` and the frame is a `GameFrame` built by `runtime::plans::Plans::frame` and drawn through `render::compose::Composer`. The web player (`crates/web/src/player.rs`) runs the same order on winit's web event loop.
- `game::Game` (`crates/game/src/lib.rs`) has presentation hooks (`draw_on`, `draw_in`, `draw_with`, `audio_settings`, `background`, `ambient`, `render`, `shaders`, `achievements`, `score_tables`) that sessions, hashing and replays never read. `game::progress::DrawCtx` carries `platform`, `view`, `record` and `screen`; it has no tick. `TickCtx::emit(kind: &'static str, id: u32, value: i32)` produces recorded events; `Session::events()` returns the last tick's; `GameReplay` records events per tick and `game::replay::verify` compares them. `Inputs` are the only host-to-game input and are recorded.
- `game::DrawItem` (`crates/game/src/draw.rs`) has `Sprite`, `SpriteEx`, `SpriteRect`, `Mesh`, `Target`, `Fill`, `Text`, shapes and lights; `SpriteId` indexes a static `Atlas` of embedded pages. There is no dynamic texture item and no loose media: images and sounds are embedded with `include_bytes!`/`include_str!`. The renderer (`crates/render`) turns items into `Frame` batches (`Pipe`: Shapes, Atlas, TransformedShapes, TransformedAtlas, Target(TargetId), Mesh, TexturedMesh, Material); `Target` draws `target.wgsl` over a texture bound per `TargetId` by `SpriteRenderer::set_targets`, with `TargetInstance` quads. `capture::describe` and `FrameReport` report the plan. `GameFrame` is `{ prev, curr, prev_plan, plan, view, background, ambient, tick, tick_rate, alpha }`; tests build it with `GameFrame::still(...)` or `..GameFrame::still(...)`.
- Captures: `runtime::screenshot::Screenshots` builds a `DrawCtx`, calls `G::draw_with`, `ui::draw_capture_on`, `G::render`, then `GameFrame::still(&list, &plan, view, background, ambient, tick, G::TICK_RATE)` and `Capturer::capture_frame`. `runtime::clip`, `bug_report`, `app_store`, `app::game_cmd::capture` and the agent use the same path. `Screenshots::image::<G>` knows `G`, and the tick is `session.tick_index()`.
- Audio: `crates/audio` has `AudioPlayer<B: AudioBackend>`, `Mixer` (64 voices, `MAX_STREAMS` 8 stream voices, buses `Master`, `Music`, `Sfx`, four effects per bus), `StreamedSound`/`StreamDecoder` (Ogg Vorbis through `lewton` 0.10.2, one packet at a time), `DesktopBackend` (cpal, `Arc<Mutex<Mixer>>`), `WebBackend` (WebAudio; streams and effect chains go through a script-processor-driven `Mixer`) and `NullBackend` (`recording()` records `PlayedCommand`s and `AudioCommand`s). `AudioBackend` is implemented outside the crate by three existing test files, so new trait methods need default bodies.
- Captions: `audio::captions::Captions` holds sound captions from `AudioConfig` events (`hear(events, positions, listener, half_width)`, wall-time `advance(ns)`, `MAX_CAPTIONS` 3, `CAPTION_NS` 3 s, `Side`). `runtime::captions::draw_on(out, lines, scale, safe, size)` draws them in screen space at layer 125. They exist only when `Play::captions(true)` and an audio player is present (`Captions::new(audio.config())`); there is no free-text or tick-based ingress.
- Assets and packaging: `cargo xtask assets <game>` (`crates/devtools/src/assets.rs`) reads `crates/<game>/assets.json` (`Manifest` has `deny_unknown_fields` with `images`, `clips`, `skeletons`), packs PNG pages into `packed/` and writes `src/sprites.rs`/`src/skeletons.rs`, with `--check` for staleness. `cargo xtask audio` encodes WAVs with the approved pure-Rust `vorbis-enc`. `xtask::bundle` builds a macOS `.app` (it creates `Contents/Resources` empty) and a web folder; `devtools::ios` builds a `.app` with only the executable; `devtools::ios_xcode` generates `project.yml` and `build-rust.sh`, which copies only the executable; `devtools::android`/`android_gradle` generate a Gradle project with the default `app/src/main/assets` source set and `write_project` rewrites it each build; `android_native` has JNI activity helpers but no asset reader; `ios_native` has no `NSBundle` read; `devtools::web` builds the wasm with `wasm-bindgen` and writes text pages. The web crate has no fetch (`web-sys` has no `Response`, `ReadableStream` or `HtmlVideoElement`) and no threads or SharedArrayBuffer.
- Codec evidence gathered on this machine (2026-12-20): `crates.io` live metadata and source for every candidate; builds and decodes with rustc 1.95.0; cross-target `cargo check` for wasm32-unknown-unknown, aarch64-apple-ios and aarch64-linux-android. Details in "Format and codec choice".
- The gate's `APPROVED` list (`xtask/src/gate/checks/static_checks.rs`) has no video crate; `deny.toml` allows MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, Zlib and Unicode-3.0 only. `unsafe_code = "forbid"` applies to every workspace crate except `ios_native` and `android_native`; approved dependencies already include unsafe code (wgpu, winit, cpal, gilrs). `FLOAT_FREE_CRATES` is `fixed, sim, geom, physics, nav, world, netplay`. Gate flags and rules are in `docs/PROCESS.md` 6.1a to 6.1i.

## Decisions at a glance

| Question | Decision |
| --- | --- |
| Format | Ogg container, Theora video, Vorbis audio (`.ogv`), Theora 4:2:0/4:2:2/4:4:4 8-bit, Vorbis mono or stereo. |
| Video decoder | `oxideav-theora` 0.0.14 (MIT, pure Rust, zero unsafe sites, MSRV 1.95) plus its dependency `oxideav-core` 0.1.44 (MIT, 11 unsafe sites in a third-party arena allocator, documented). |
| Container | `ogg` 0.9.2 (BSD-3-Clause, pure Rust, zero unsafe sites), reading pages/packets and writing the generated test clip. |
| Audio decoder | The already approved `lewton` 0.10.2 (Vorbis, pure Rust), through its low-level header/audio API, not its single-stream reader, so video and audio packets come from one demux pass. |
| Web | Self-decode in wasm with the same `video` crate. No HTML `<video>`: it breaks tick frame selection, capture, buses, captions and cross-browser codec support. |
| Frame identity | Integer function of the tick (`ClipMeta::frame_at`), computed identically by the game, the director and captures; the decoder cache only decides how fast a frame is produced, never which frame. |
| Commands | Recorded game events through `TickCtx::video(VideoCmd)`: `video.play`, `video.pause`, `video.resume`, `video.stop`, `video.seek`, `video.volume`. Skip is game policy over recorded `Inputs`. |
| End | The game knows the end tick from `ClipMeta::ticks(TICK_RATE)` and `Playhead::ended`; the host director reports `VideoNotice::Ended` once at the same tick and stops audio and captions. |
| How a game shows a clip | `Game::videos()` returns the generated `VideoSet`; `draw_with` pushes `DrawItem::Video { video, frame, ... }` using `ctx.tick` and the timeline. Full-screen and in-world screens use the same item. |
| Captions | `audio::captions::Captions` gains `set_video(lines)`; the host feeds it the cue lines active at the tick-derived frame; existing `runtime::captions::draw_on` draws them. |
| Volume | The clip's audio is a directed stream in the existing `Mixer`, routed to the clip's bus (`music` default, `sfx` optional) and scaled by bus volumes and effects. |
| Asset pipeline | `assets.json` gains `videos`; `cargo xtask assets` probes each `.ogv`, writes `src/videos.rs` (metadata, captions, sha256) and never embeds the file; `--check` fails on a changed hash. |
| Packaging | Loose files in a `videos/` folder: macOS bundle `Contents/Resources/videos`, Linux/Windows `<exe dir>/videos`, iOS bundle `videos` resources, Android APK assets copied to app data on first open, web `videos/` fetched in a bounded window. |
| Test asset | `crates/samples/videos/intro.ogv`: original 2 s, 24 fps, 320x180 Theora + 48 kHz stereo Vorbis, CC0-1.0, generated by `cargo run -p video --example make_test_clip -- crates/samples/videos/intro.ogv`, reproducible with `cargo run -p video --example make_test_clip -- --check`, validated with ffmpeg 8.0.1 and our decoder. |

## Crate ownership

| Crate | Owns | New dependencies |
| --- | --- | --- |
| `game` (`game::video`, new module) | `VideoId`, `ClipMeta`, `VideoSet`, `CaptionCue`, `VideoBus`, `Playhead`, `VideoCmd`, the integer timeline (`frame_at`, `ticks_at_frame`, `ticks`, `playhead`, `audio_frame_at`, `sample_at_frame`, `captions_at`, `duration_ms`), reserved event kinds, `DrawItem::Video`, `Game::videos()`, `DrawCtx::tick`, `TickCtx::video` | none |
| `video` (new crate, `--allow-new-member video`, `#![forbid(unsafe_code)]`; path deps `audio` for `PcmSource`, `game` added in VP-18 for `MAX_VIDEO_FRAMES`) | `VideoError`, caps, `ClipBytes`, `FileBytes`, `BytesCursor`, `ClipStore`, `ClipProbe` and `probe`, `VideoDecoder` (Ogg demux, Theora decode, seek, integer YCbCr to RGBA), `AudioDecoder` (Vorbis via `lewton`, `PcmSource`), `bench`; `make_test_clip` example (the generator lives in the example, not the library) | `oxideav-theora` 0.0.14, `ogg` 0.9.2, `lewton` 0.10.2, `thiserror` 2; dev: `vorbis-enc` 0.1.2 |
| `audio` | `stream::PcmSource`, directed streams in `Mixer` (`play_directed`, `pause_directed`, `resume_directed`, `seek_directed`, `stop_directed`, `set_directed_volume`), default methods on `AudioBackend` (`play_directed`, `control_directed`), forwarding in `impl AudioBackend for Box<dyn AudioBackend>`, `DesktopBackend`, `WebBackend`, `NullBackend`; `AudioPlayer::{play_directed, pause_directed, resume_directed, seek_directed, stop_directed, set_directed_volume, set_directed_looping}`; `DirectedCmd` (including `Start`) and `AudioCommand::Directed`; `Captions::set_video` | none |
| `render` | `render::video::{FrameRgba, VideoKey, VideoFrames, MAX_VIDEO_TEXTURES}`, `GameFrame.videos`, `Composer::videos`/`VideoDraw`, `capture::describe_with`, `Pipe::Video(VideoKey)`, the 4-slot video texture table and uploads in `Composer`, `SpriteRenderer::set_video_textures`, `push_video` in `frame.rs`, `is_legacy` false for video items, description | none |
| `runtime` (`runtime::video`, new module, compiled without the `audio` feature) | `VideoStore` (clip resolution per platform and dev root), `VideoDirector` (events to playheads, notices, captions lines, audio plan, rewind log), the native decode worker and bounded frame cache, `VideoFailures` queue, the `VideoFrames` implementation; `PlayOptions.videos`; `GameRunner` wiring (audio/captions apply behind `feature = "audio"`); `Screenshots` video support | `video` (path) |
| `linterna` | `pub use video`, `VideoId`, `VideoSet`, `ClipMeta`, `CaptionCue`, `VideoBus`, `Playhead`, `VideoCmd` in the prelude, `Play::video_dir`/`Play::videos_dir`, `PlayOptions` wiring, `clip_frames_in`/`clip_each_in`, `Screenshots` hook through runtime | `video` (path) |
| `devtools` | `videos` section of `assets.json`, probing through `video::probe`, generated `src/videos.rs`, hash staleness check; `video_files` and manifest-driven `copy_videos` helpers; platform copy steps for iOS/Android/web | `video` (path) |
| `xtask` | macOS bundle Resources copy, web game video copy and page, `xtask/tests` coverage, `video-bench` is not a CLI (the example and test run the bench) | none |
| `ios_native` | none (VP-37): the executable's folder is the app bundle's root | none |
| `android_native` | `assets::copy_asset(name, dest)` streaming an APK asset into app data with JNI only | none |
| `samples` | `video_demo` game, `src/bin/video_demo.rs`, `video_demo.json`, `videos/README.md`, `videos/intro.ogv`, `videos/intro.json`, generated `src/videos.rs`, `tests/video_demo.rs` | none |
| `web` | video fetch window (`WebClipBytes`, `WebOpener`), player wiring, `video_demo` feature (optional `samples`, maps the `video_demo` xtask game name to this feature) and `set_captions` covers video cues | `video` (path, for `ClipBytes`, `VideoDecoder`, `AudioDecoder` and `read_headers`), `samples` (optional), `js-sys` (typed arrays for fetch chunks), `web-sys` features for `Response`, `Request`, `RequestInit`, `Headers`, `ReadableStream`, `ReadableStreamDefaultReader`, `RequestMode`; `runtime::video` is unconditional so no runtime feature is added |

## Glossary

- **Clip**: one `.ogv` file plus its `ClipMeta` (dimensions, rational frame rate, frame count, audio route, captions, license, sha256). Named by a `VideoId`.
- **Frame**: one decoded Theora picture, 0 to `frames - 1`, as RGBA8 (`width` by `height`, opaque).
- **Tick timeline**: the map from ticks since a clip started to a frame number, computed in integers from the clip's rational frame rate and the game's `TICK_RATE`.
- **Playhead**: the frame, loop count and ended flag of one clip at a tick, from `ClipMeta::playhead`.
- **Director**: the host-side presentation state (`runtime::video::VideoDirector`) that turns recorded video events into playheads, notices, caption lines and audio commands.
- **Store**: resolves a `VideoId` to bytes (`ClipBytes`) from an explicit folder, the packaged platform location, or the game's source folder in development.
- **Directed stream**: a streamed voice in the audio `Mixer` that the director starts, pauses, seeks, stops and re-volumes, routed to a bus like any other stream.
- **Beat/held frame**: ticks that map to the same frame, or a zero-byte Theora duplicate-frame packet; the frame does not change and the decoder does not decode again.

## Contract seam

Signatures omit visibility, derives and bodies unless they matter. Every Linterna crate keeps `#![forbid(unsafe_code)]`; only `ios_native` and `android_native` contain unsafe blocks, each with a SAFETY comment. The reserved event kinds and the integer timeline are the boundary between the game (which decides what plays), the renderer (which draws the tick's frame) and the host (which decodes ahead, plays audio and draws captions).

### `game::video` (new module in `crates/game`)

No new dependencies. All timeline arithmetic is integer (`u64` intermediates, saturating to `u32`), no floats and no clock.

```rust
/// A clip in a game's generated `VideoSet`: the index of its entry in that table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct VideoId(pub u16);

/// The audio bus a clip's sound track plays on; the master volume and bus effects apply on top.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum VideoBus {
    #[default]
    Music,
    Sfx,
}

/// One caption line shown while a clip's frame index is in `[from, to)` (clip display frames, 0 based).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CaptionCue {
    pub from: u32,
    pub to: u32,
    pub text: &'static str,
}

/// One clip's static metadata, generated by `cargo xtask assets` into the game's `src/videos.rs`.
/// The file itself is never embedded; `file` is relative to the videos folder (rule 21).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClipMeta {
    pub id: VideoId,
    pub name: &'static str,
    /// Relative path under the videos root folder, with `/` separators and no `..`, for example `intro.ogv`.
    pub file: &'static str,
    pub width: u16,
    pub height: u16,
    /// Frame rate as the rational `fps_num / fps_den` frames per second, as probed from Theora.
    pub fps_num: u32,
    pub fps_den: u32,
    /// Display frames, including Theora duplicate-frame packets.
    pub frames: u32,
    /// Audio sample rate in Hz, 0 for a silent clip.
    pub audio_rate: u32,
    /// 0 (silent), 1 (mono) or 2 (stereo).
    pub audio_channels: u8,
    /// Stereo frames in the sound track from the Vorbis last granule, 0 for a silent clip; the director wraps
    /// and clamps its audio sample target against this length.
    pub audio_frames: u64,
    pub bus: VideoBus,
    /// Clip gain, 0 to 255; 255 plays at the file's own level. `video.volume` multiplies it.
    pub volume: u8,
    pub captions: &'static [CaptionCue],
    pub license: &'static str,
    pub attribution: &'static str,
    /// Lowercase hex SHA-256 of the `.ogv` file, recorded at asset build and checked by `--check`.
    pub sha256: &'static str,
    /// File length in bytes.
    pub bytes: u32,
}

/// The game's clips in `VideoId` order, generated as a `static` in `src/videos.rs`.
#[derive(Clone, Copy, Debug)]
pub struct VideoSet {
    clips: &'static [ClipMeta],
}

impl VideoSet {
    pub const EMPTY: VideoSet;
    pub const fn new(clips: &'static [ClipMeta]) -> VideoSet;
    pub const fn len(&self) -> usize;
    pub const fn is_empty(&self) -> bool;
    /// `clips[id.0]` when it exists and its `id` equals `id` (the generated table is in name order and each
    /// entry's `id` is its index); `None` otherwise, so a hand-built table with a mismatched id never aliases a
    /// clip.
    pub fn get(&self, id: VideoId) -> Option<&'static ClipMeta>;
    /// Name order (the generated table is sorted by name).
    pub fn by_name(&self, name: &str) -> Option<&'static ClipMeta>;
    pub fn iter(&self) -> impl Iterator<Item = &'static ClipMeta>;
}

/// A clip's play position at one tick: the frame to show, loops completed and whether it ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Playhead {
    /// The display frame to show, 0 to `frames - 1`.
    pub frame: u32,
    /// Whole loops completed before the tick (0 for a non-looping clip).
    pub loops: u32,
    /// True from the clip's end tick onward for a non-looping clip; always false for a looping clip.
    pub ended: bool,
}

impl ClipMeta {
    /// The unfolded frame offset at `elapsed_ticks` since the clip's segment started:
    /// `floor(elapsed_ticks * fps_num / (r * fps_den))` with `r = tick_rate.max(1)`, computed in `u128` and
    /// saturated to `u32`; it stays raw (not clamped to `frames - 1`), so callers clamp through `playhead`.
    pub fn frame_at(&self, elapsed_ticks: u32, tick_rate: u32) -> u32;
    /// The first tick offset that shows `frame`: `ceil(frame * r * fps_den / fps_num)` with `r = tick_rate.max(1)`,
    /// computed in `u128` and saturated to `u32`.
    pub fn ticks_at_frame(&self, frame: u32, tick_rate: u32) -> u32;
    /// The clip's duration in ticks: `ticks_at_frame(frames, tick_rate)`. This is the end tick offset of a
    /// non-looping clip started at tick `s`, so the clip's last frame shows up to tick `s + ticks - 1`.
    pub fn ticks(&self, tick_rate: u32) -> u32;
    /// The playhead at `tick` of a clip whose current segment started at `start_tick` on `start_frame` with
    /// `loops` whole loops already complete; `looping` wraps instead of ending (rule 4). `start_frame` is
    /// clamped to `frames - 1` first for both looping and non-looping clips; a looping clip then wraps the sum
    /// modulo `frames` as it advances.
    pub fn playhead(
        &self,
        start_tick: u32,
        start_frame: u32,
        loops: u32,
        tick: u32,
        tick_rate: u32,
        looping: bool,
    ) -> Playhead;
    /// The clip's audio sample position (in `audio_rate` stereo frames) at `elapsed_ticks` since the segment
    /// started: `floor(elapsed_ticks * audio_rate / tick_rate.max(1))` in `u64` (0 when the clip is silent;
    /// `tick_rate = 0` is treated as 1 like everywhere in the timeline). Frame rate does not appear: audio runs
    /// on the tick clock at the clip's sample rate.
    pub fn audio_frame_at(&self, elapsed_ticks: u32, tick_rate: u32) -> u64;
    /// The audio sample of a display frame: `audio_frame_at(ticks_at_frame(frame, tick_rate), tick_rate)`. This
    /// is the sample the director anchors on resume and seek (rule 17).
    pub fn sample_at_frame(&self, frame: u32, tick_rate: u32) -> u64;
    /// The caption cues active at `frame`: those with `from <= frame < to`, in table order.
    pub fn captions_at(&self, frame: u32) -> &'static [CaptionCue];
    /// The clip's duration in whole milliseconds for menus and logs: `frames * 1000 * fps_den / fps_num`.
    pub fn duration_ms(&self) -> u32;
}

/// A recorded video command. Each variant encodes to one reserved event (rule 6): kind `video.*`, id is the
/// `VideoId` index as `u32`, value is the variant's argument (`looping` as 0 or 1, the frame number, or the
/// volume 0 to 255).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum VideoCmd {
    Play { video: VideoId, looping: bool },
    Pause { video: VideoId },
    Resume { video: VideoId },
    Stop { video: VideoId },
    Seek { video: VideoId, frame: u32 },
    Volume { video: VideoId, volume: u8 },
}

/// The largest valid seek frame / display frame count the game side accepts; `video` re-exports and uses it.
pub const MAX_VIDEO_FRAMES: u32 = 216_000;

/// The six reserved event kinds, in `VideoCmd` variant order (`VIDEO_EVENT_KINDS[i]` is variant `i`);
/// `from_event` matches the kind and validates the value; tests cover every variant and every bad value.
pub const VIDEO_EVENT_KINDS: [&str; 6] = [
    "video.play",
    "video.pause",
    "video.resume",
    "video.stop",
    "video.seek",
    "video.volume",
];

impl VideoCmd {
    pub fn kind(self) -> &'static str;
    pub fn id(self) -> u32;
    pub fn value(self) -> i32;
    pub fn event(self) -> Event;
    /// Parses a reserved `video.*` event; `None` for any other event or a bad value: `id` above `u16::MAX`,
    /// seek frame outside `0..=MAX_VIDEO_FRAMES - 1`, `looping` not 0 or 1, volume above 255, or a non-zero value on a
    /// valueless kind (`pause`, `resume`, `stop`). Every valid `VideoCmd` encodes and decodes as the same value.
    pub fn from_event(event: Event) -> Option<VideoCmd>;
}
```

### `game` additions (all defaulted, so every existing game compiles unchanged)

```rust
impl Game {
    /// The game's clips, generated as `static VIDEOS: VideoSet` in its `src/videos.rs` (rule 21). The default
    /// is `VideoSet::EMPTY`, so a game without video compiles and draws as before. Presentation only: sessions,
    /// hashing and replays never read it.
    fn videos() -> &'static VideoSet {
        &VideoSet::EMPTY
    }
}

/// What a frame is drawn for besides the state. Gains the state tick (rule 3): the number `Session::tick_index`
/// returns after the step, the same number `GameFrame.tick` carries and the one events emitted during that step
/// are recorded under. `DrawCtx::plain()` sets it to 0.
impl DrawCtx {
    pub tick: u32,
}

impl TickCtx {
    /// Records `cmd` as this tick's reserved `video.*` event through `emit`, so it lands in `Session::events`,
    /// the replay and the event log exactly like any other event (rule 6).
    pub fn video(&mut self, cmd: VideoCmd) {
        self.emit(cmd.kind(), cmd.id(), cmd.value());
    }
}

/// One decoded video frame drawn like `Target` or `Sprite`: stretched to `half` on each side of `center`,
/// sampling `source` in clip pixels (`None` draws the whole frame), turned by `angle`, flipped, tinted
/// (straight alpha, as `Sprite`; `Clear` draws nothing), in `layer` with sprites and fills, in whichever
/// `Space` the item is pushed with (`World` for an in-world screen, `Screen` for a cutscene). A `frame` at or
/// past `ClipMeta.frames` draws nothing and is reported as omitted; the game should pass `playhead().frame`,
/// never raw `frame_at`.
DrawItem::Video {
    center: WorldPos,
    half: Vec2Fx,
    video: VideoId,
    frame: u32,
    source: Option<SourceRect>,
    angle: Angle,
    flip_x: bool,
    flip_y: bool,
    tint: Rgba,
    layer: i8,
}
```

The renderer resolves the pixels of `(video, frame)` through a `VideoFrames` provider (see `render` below); the draw list carries only the clip id and frame number, never pixels, so a draw list is cheap to clone and the same list draws the same frame in a window, a screenshot or a clip.

### A game that uses video

```rust
use linterna::prelude::*;

// Generated by `cargo xtask assets <game>` into `src/videos.rs` (one committed clip, reused for both modes):
//   pub static VIDEOS: VideoSet = VideoSet::new(&[ClipMeta { .. }]);
//   pub const INTRO: VideoId = VideoId(0);
mod videos;
use videos::{INTRO, VIDEOS};

#[derive(Clone, Serialize, Deserialize)]
struct State {
    /// The one clip id, `Some(INTRO)` once the cutscene has started (and stays for the attract loop).
    clip: Option<VideoId>,
    start_tick: u32,
    /// True after the cutscene ends or is skipped: the same clip id plays looping on the menu television.
    attract: bool,
    screen: Vec2Fx,
}

impl Game for MyGame {
    type State = State;
    const NAME: &'static str = "My Game";
    const TICK_RATE: u32 = 60;

    fn videos() -> &'static VideoSet {
        &VIDEOS
    }

    fn tick(state: &mut Self::State, inputs: &Inputs, ctx: &mut TickCtx) {
        // The state tick this step produces; events emitted now apply at it (rule 3).
        let at = ctx.tick() + 1;
        let pressed = inputs.players[0].buttons;
        if state.clip == Some(INTRO) && !state.attract {
            let meta = VIDEOS.get(INTRO).unwrap();
            let skip = pressed & (buttons::START | buttons::BACK) != 0;
            // Skipping is game policy over recorded input: it records and replays (rule 7).
            let ended = at >= state.start_tick + meta.ticks(Self::TICK_RATE);
            if skip {
                // Skip sends Stop (which suppresses Ended) and restarts the same clip id as the attract loop.
                ctx.video(VideoCmd::Stop { video: INTRO });
                ctx.video(VideoCmd::Play { video: INTRO, looping: true });
                state.clip = Some(INTRO);
                state.start_tick = at;
                state.attract = true;
            } else if ended {
                // Natural end sends no Stop, so the director's Ended fires at this tick; Play restarts the loop.
                ctx.video(VideoCmd::Play { video: INTRO, looping: true });
                state.clip = Some(INTRO);
                state.start_tick = at;
                state.attract = true;
            }
        }
        // Restart the attract loop from frame 0 when a button starts a new loop from the menu.
        if state.attract && pressed & buttons::ACTION != 0 {
            ctx.video(VideoCmd::Seek { video: INTRO, frame: 0 });
            state.start_tick = at;
        }
    }

    fn draw_with(state: &Self::State, ctx: &DrawCtx, out: &mut DrawList) {
        // The frame is the integer playhead at ctx.tick, never the decoder's or clock's position (rule 4).
        let Some(video) = state.clip else { return };
        let meta = VIDEOS.get(video).unwrap();
        let frame = meta
            .playhead(state.start_tick, 0, 0, ctx.tick, Self::TICK_RATE, state.attract)
            .frame;
        if !state.attract {
            // playhead().frame clamps at frames - 1 and ends at ticks(); never pass raw frame_at.
            out.push_in(Space::Screen, 1, true, DrawItem::Video {
                center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
                half: Vec2Fx::new(Fx::from_int(640), Fx::from_int(360)),
                video, frame, source: None, angle: Angle::ZERO, flip_x: false, flip_y: false,
                tint: Rgba::rgb(255, 255, 255), layer: 0,
            });
        } else {
            // The same clip id and the same director playhead draw the looping attract loop on the television.
            out.push(7, false, DrawItem::Video {
                center: WorldPos::from_units(state.screen.x + Fx::from_int(4), state.screen.y),
                half: Vec2Fx::new(Fx::from_int(2), Fx::from_int(1)),
                video, frame, source: None, angle: Angle::ZERO, flip_x: false, flip_y: false,
                tint: Rgba::rgb(255, 255, 255), layer: 2,
            });
        }
    }
}
```

For pause, resume and seek the game keeps the anchor integers in its state (or uses the host's `VideoDirector` timeline as the reference) and calls `ClipMeta::playhead(start_tick, start_frame, loops, ctx.tick, TICK_RATE, looping)`; the director derives the same numbers from the recorded `video.*` events. The game's `tick` starts the intro with `ctx.video(VideoCmd::Play { video: INTRO, looping: false })` and records `start_tick = ctx.tick() + 1`; its end is `start_tick + VIDEOS.get(INTRO).unwrap().ticks(Self::TICK_RATE)`, known without any host callback (rule 8). Captions need no game code: `Play::captions(true)` (or `web::set_captions(true)`) turns on the existing caption overlay, which shows the clip's cues at the tick's frame and merges them with sound captions (rule 19).

### Host hooks

As built (VP-28): `ClipRequest` gained `run_in(videos)` instead of a field, there is no `--video-dir` flag (`LINTERNA_VIDEO_DIR` covers the tools), and `bug_report`/`app_store` entry points are reached through `linterna::runtime` and `linterna::app_store`.

```rust
// crates/runtime/src/game_runner.rs
pub struct PlayOptions {
    // ... existing fields ...
    /// The videos root folder: the folder holding the clip files named by `ClipMeta.file` directly (for a
    /// crate that is `crates/<game>/videos`). `None` resolves `LINTERNA_VIDEO_DIR`, the packaged `videos` folder,
    /// or `videos/` under the current folder (rule 21). Set by `linterna::Play::video_dir`.
    pub videos: Option<std::path::PathBuf>,
}

// crates/linterna/src/lib.rs
impl<G: Game> Play<G> {
    /// The videos root folder `run` and every capture path it starts load the game's `.ogv` files from
    /// (`CLIP_ENV` clips, app store screenshots, F9 bug reports and the agent capture tool all receive the same
    /// folder), overriding `LINTERNA_VIDEO_DIR` and the packaged folder. In development this is the crate's `videos` folder (for
    /// example `concat!(env!("CARGO_MANIFEST_DIR"), "/videos")`); `asset_dir` is the crate folder, this is the
    /// media folder inside it. The simulation is never touched.
    pub fn video_dir(mut self, path: impl Into<std::path::PathBuf>) -> Self;
    /// The videos folder `video_dir` set, if any (for tests and tools).
    pub fn videos_dir(&self) -> Option<&std::path::Path>;
}

// crates/runtime/src/screenshot.rs
impl Screenshots {
    /// The videos root folder captures resolve clips from (the same layout as `Play::video_dir`). `None` uses
    /// `LINTERNA_VIDEO_DIR`, the packaged folder, or `videos/` under the current folder. The cache is kept
    /// across `image::<G>` calls while `G::videos()` and the folder are unchanged, and reset when either changes
    /// (so warming or evicting the cache across calls is observable and deterministic).
    pub fn video_dir(&mut self, path: impl Into<std::path::PathBuf>);
}

// crates/runtime/src/clip.rs, re-exported by linterna::clip
/// `clip_frames` and `clip_each` with an explicit videos folder (`None` uses the default roots). The existing
/// functions keep their signatures and use `None`, so existing callers and tests compile unchanged.
pub fn clip_frames_in<G: Game>(replay: &GameReplay, spec: &ClipSpec, videos: Option<&std::path::Path>) -> anyhow::Result<Vec<RgbaImage>>;
pub fn clip_each_in<G: Game>(replay: &GameReplay, spec: &ClipSpec, videos: Option<&std::path::Path>, each: impl FnMut(u32, RgbaImage) -> anyhow::Result<()>) -> anyhow::Result<()>;
```

The desktop and iOS runner (`runtime::game_runner`), the web player (`web::player`) and every headless capture (`Screenshots`, `runtime::clip`, F9 bug reports, app store captures and the agent `capture` tool) call the same `Game::draw_with` with `DrawCtx.tick`, attach the same `VideoFrames` provider to the frame, and resolve clips through `runtime::video::VideoStore`. The videos folder is threaded through every capture path: `Play::video_dir` sets `PlayOptions.videos`, and the runner passes that folder (or `LINTERNA_VIDEO_DIR`, or the platform default) to the `CLIP_ENV` clip request, `Play::app_store_screenshots`/`play_store_screenshots`, F9 `bug_report::save_with`, and the agent capture tool in `crates/app`; a shared `runtime::video::capture_dir(option: Option<&Path>) -> VideoStore` helper applies the same root order (explicit, `LINTERNA_VIDEO_DIR`, packaged, `videos/`). `Play` exposes the resolved folder through `Play::videos_dir` and a testable options builder, so tests check that `Play::video_dir` reaches `PlayOptions.videos` and the clip/app-store capture requests without opening a window. `Screenshots::image` and `GameFrame::still` keep their signatures; `GameFrame` gains `pub videos: Option<&'a dyn VideoFrames>` set by `GameFrame::with_videos(self, frames: &'a dyn VideoFrames) -> Self` (`still` sets `None`).

### `video` (new crate, `crates/video`, `#![forbid(unsafe_code)]`)

The pure decode crate: Ogg demux, Theora decode, Vorbis decode, integer YCbCr to RGBA, streaming bytes, probe, hashing, caps and the bench. It depends on `audio` (workspace path) for the `stream::PcmSource` trait (from VP-2) and on `game` (workspace path, added in VP-18) for `MAX_VIDEO_FRAMES`; its external dependencies are `oxideav-theora` 0.0.14, `oxideav-core` 0.1.44 (transitive), `ogg` 0.9.2, `lewton` 0.10.2 and `thiserror` 2, with `vorbis-enc` 0.1.2 as a dev-dependency for the test clip. It also owns the offline test clip generator.

```rust
/// Limits checked by `probe` and again at `open`, before any allocation sized from the file (rule 13).
pub const MAX_CLIP_BYTES: u64 = 256 << 20;      // 256 MiB
pub const MAX_WIDTH: u16 = 1920;
pub const MAX_HEIGHT: u16 = 1080;
pub const MAX_PIXELS: u32 = 2_073_600;          // 1920 * 1080
pub const MAX_FRAMES: u32 = 216_000; // VP-2 declares this constant; VP-18 replaces this line with
// `pub use game::video::MAX_VIDEO_FRAMES as MAX_FRAMES;` (same value; VP-2 tests unchanged)
pub const MAX_FPS: u32 = 240;                   // fps_num <= MAX_FPS * fps_den
pub const MIN_AUDIO_RATE: u32 = 8_000;
pub const MAX_AUDIO_RATE: u32 = 192_000;
pub const MAX_AUDIO_CHANNELS: u8 = 2;
pub const MAX_CAPTION_CUES: usize = 512;
pub const MAX_CAPTION_BYTES: usize = 200;
pub const MAX_OPEN_CLIPS: usize = 4;
pub const FRAME_CACHE: usize = 3;
pub const MAX_ACTIVE_CLIPS: usize = 2;
pub const READ_BUFFER: usize = 64 << 10;        // 64 KiB streaming read buffer
pub const MAX_OGG_PAGE_BYTES: usize = 27 + 255 + 255 * 255; // largest Ogg page, 65,307 bytes (counted in rule 13/15)

/// Every failure a clip can produce, typed so callers and tests can tell them apart (rule 14).
#[derive(Debug, thiserror::Error)]
pub enum VideoError {
    #[error("video io: {0}")]
    Io(String),
    #[error("video not found: {0}")]
    NotFound(String),
    #[error("unknown video id {0}")]
    UnknownVideo(u16),
    #[error("unsafe video path: {0}")]
    UnsafePath(String),
    #[error("unsupported video container: {0}")]
    UnsupportedContainer(String),
    #[error("unsupported video codec: {0}")]
    UnsupportedCodec(String),
    #[error("corrupt video: {0}")]
    Corrupt(String),
    #[error("video hash mismatch: {0}")]
    HashMismatch(String),
    #[error("video limit exceeded: {0}")]
    LimitExceeded(String),
    #[error("video bytes not fetched yet: {0}")]
    Pending(String),
    #[error("video decoder panicked: {0}")]
    Panicked(String),
}

/// Random-access bytes of one clip, read in bounded chunks; never whole-file. Implementations: `FileBytes`
/// (std, native and tests), `WebClipBytes` (web fetch window, in the web crate; `Send`, using `Arc`/`Mutex`, no
/// `Rc`) and test doubles (also `Send`). `VideoDecoder` and `AudioDecoder` are `Send`; runtime tests assert
/// `fn assert_send_sync<T: Send + Sync>() {}` for `VideoCache`.
pub trait ClipBytes: std::fmt::Debug + Send {
    fn len(&self) -> u64;
    fn is_empty(&self) -> bool { self.len() == 0 }
    /// Reads up to `out.len()` bytes at `offset`, short at the end of the file, 0 at the end; `Pending` on the web
    /// when the range is not fetched yet.
    fn read_at(&mut self, offset: u64, out: &mut [u8]) -> Result<usize, VideoError>;
}

/// A file read with `seek` and `read` (std only; the Android copy and iOS bundle both sit behind this).
pub struct FileBytes { .. }
impl FileBytes {
    pub fn open(path: &std::path::Path) -> Result<FileBytes, VideoError>;
}
impl ClipBytes for FileBytes { .. }

/// Buffered cursor over any `ClipBytes`, with a `READ_BUFFER` buffer and one bounded Ogg page buffer
/// (`MAX_OGG_PAGE_BYTES`): Ogg page and packet parsing and small reads go through it, so a decoder touches the
/// bytes in 64 KiB blocks. A page read is atomic: the cursor reads a complete header and body into the page
/// buffer and only then advances its position and hands the page out; if any `read_at` returns `Pending` (or
/// an error), the cursor position, buffer and pending page are unchanged and the read can be retried later.
pub struct BytesCursor<B: ClipBytes> { .. }
impl<B: ClipBytes> BytesCursor<B> {
    pub fn new(bytes: B) -> BytesCursor<B>;
    pub fn len(&self) -> u64;
    pub fn position(&self) -> u64;
    pub fn seek(&mut self, offset: u64) -> Result<(), VideoError>;
    pub fn read_exact(&mut self, out: &mut [u8]) -> Result<(), VideoError>;
    pub fn read_some(&mut self, out: &mut [u8]) -> Result<usize, VideoError>;
    /// Reads the next Ogg page into the bounded page buffer; `Ok(None)` at the end of the stream, `Pending`
    /// without changing any state when bytes are not fetched yet.
    pub fn next_page(&mut self) -> Result<Option<&[u8]>, VideoError>;
}

/// Bounded store of open clips keyed by clip index, capped at `MAX_OPEN_CLIPS`; inserting past the cap closes
/// the least recently used entry. Shared by the store, the cache and the worker.
pub struct ClipStore { .. }
impl ClipStore {
    pub fn new(cap: usize) -> ClipStore;
    pub fn insert(&mut self, key: u16, bytes: Box<dyn ClipBytes>) -> Option<Box<dyn ClipBytes>>;
    pub fn get_mut(&mut self, key: u16) -> Option<&mut dyn ClipBytes>;
    pub fn remove(&mut self, key: u16) -> Option<Box<dyn ClipBytes>>;
    pub fn len(&self) -> usize;
}

/// Header-only facts from the Ogg Theora and Vorbis headers, checked against the caps; no hash and no read past
/// the header pages. Returned by `read_headers` and used by `VideoDecoder::open`. `frames` is 0 from
/// `read_headers`, because the header pages carry no frame count: `probe` fills it from the last Theora page
/// granule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClipHeaders {
    pub width: u16,
    pub height: u16,
    pub fps_num: u32,
    pub fps_den: u32,
    pub frames: u32,
    pub audio_rate: u32,
    pub audio_channels: u8,
}

/// What `probe` reads from a clip: the headers, the audio length from the Vorbis last granule (0 silent), the
/// length and the SHA-256.
pub struct ClipProbe {
    pub width: u16,
    pub height: u16,
    pub fps_num: u32,
    pub fps_den: u32,
    pub frames: u32,
    pub audio_rate: u32,
    pub audio_channels: u8,
    /// Stereo frames in the Vorbis sound track from the last granule; 0 for a silent clip.
    pub audio_frames: u64,
    pub bytes: u64,
    pub sha256: String,
}

/// Reads only the Ogg pages carrying the Theora and Vorbis headers, checks the caps those headers carry
/// (dimensions, frame rate, audio rate and channels) and returns `ClipHeaders` with `frames` 0; no hash, no scan
/// to the end and no frame decode. `VideoDecoder::open` uses this, so a web clip opens once its first pages are
/// in the window and a fallback decoder never hashes a file on the main thread.
pub fn read_headers(bytes: &mut dyn ClipBytes) -> Result<ClipHeaders, VideoError>;

/// `read_headers` plus `frames` from the last Theora page granule (0 when there are no video pages),
/// `audio_frames` from the last Vorbis page granule, the byte length and a streaming SHA-256 over the whole file
/// in `READ_BUFFER` chunks; it scans page headers only (no payload decode). Used by the asset build
/// (`cargo xtask assets`, `--check`) and tests; not by runtime `VideoStore::bytes`, `VideoDecoder::open` or the
/// capture path.
pub fn probe(bytes: &mut dyn ClipBytes) -> Result<ClipProbe, VideoError>;

/// Streaming SHA-256 checked against an expected lowercase hex digest; `Ok(())` when equal, `HashMismatch`
/// otherwise. Used by `probe`, the native worker's optional one-time check, the Android copy marker and tests.
pub fn verify_hash(bytes: &mut dyn ClipBytes, expected: &str) -> Result<(), VideoError>;

/// Lowercase hex SHA-256 of `bytes`, implemented in `crates/video/src/sha256.rs` (pure Rust, about 120 lines, no
/// dependency) so provenance needs no new crate.
pub fn sha256(bytes: &[u8]) -> String;
pub fn sha256_bytes(bytes: &mut dyn ClipBytes) -> Result<String, VideoError>;

/// One decoded Theora picture as 8-bit planes, cropped to display size: `y` is `width * height` bytes, `u` and
/// `v` are the chroma planes at the subsampling named by `chroma` (`C420`, `C422` or `C444`), all top-down with
/// no padding between rows. `VideoDecoder::frame_planes` fills this; `VideoDecoder::frame` (RGBA8) is exactly
/// `frame_planes` followed by the integer YCbCr conversion.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlaneFrame {
    pub y: Vec<u8>,
    pub u: Vec<u8>,
    pub v: Vec<u8>,
    pub width: u16,
    pub height: u16,
    pub chroma: ChromaFormat,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChromaFormat { C420, C422, C444 }

/// One Theora + Vorbis `.ogv` decoder: Ogg pages and packets, Theora frames, integer conversion to RGBA8.
/// `VideoDecoder: Send` (owns only `Send` state: `Box<dyn ClipBytes>`, cursor and Theora frame decoder), so the
/// shared `VideoCache` fallback decoder can live behind `Arc<Mutex<..>>`; a runtime test asserts it.
pub struct VideoDecoder { .. }
impl VideoDecoder {
    /// Opens `bytes` by reading only the headers (`read_headers`), checks caps and keeps the demuxer at the
    /// first video packet. Never hashes the file and never scans to the end; on the web it returns `Pending`
    /// until the header pages are fetched.
    pub fn open(bytes: Box<dyn ClipBytes>) -> Result<VideoDecoder, VideoError>;
    pub fn headers(&self) -> &ClipHeaders;
    /// Decodes display frame `frame` into `out` as 8-bit `PlaneFrame` planes (`frame_planes`), reusing buffers;
    /// VP-8/9 tests use this accessor. `frame` below wraps it with the integer YCbCr conversion. `Pending` and
    /// clamping rules are the same as `frame`.
    pub fn frame_planes(&mut self, frame: u32, out: &mut PlaneFrame) -> Result<(), VideoError>;
    /// Decodes display frame `frame` into `out` as RGBA8 (`width * height * 4`, alpha 255), reusing `out`'s
    /// allocation; it is `frame_planes(frame)` followed by the integer conversion (VP-10). `frame` is clamped to `frames - 1` for direct callers; `VideoCache::get` rejects frames at or
    /// past `frames` before calling (rule 11). Decodes forward from the current position when `frame` is
    /// ahead, otherwise seeks to the nearest Theora keyframe at or before `frame` (scanning Ogg granules, no
    /// decode) and decodes forward. A `Pending` read from the web never commits state: each page read is atomic, and when a
    /// later page of the target returns `Pending` the decoder sets a saved resume target (the target frame and
    /// the nearest keyframe at or before it), returns `Pending` without committing, and the next call for the
    /// same frame re-seeks to that keyframe and replays the bounded GOP to the exact target (or the cursor
    /// buffers whole pages for the target first). Retrying after the fetch completes decodes the target frame. The decoder itself holds
    /// one RGBA output (`out`); with the cache's `FRAME_CACHE` (3) slots that is the 4 RGBA frames per active
    /// clip counted in rule 15. Never loads the whole file (rule 12).
    pub fn frame(&mut self, frame: u32, out: &mut Vec<u8>) -> Result<(), VideoError>;
    pub fn current_frame(&self) -> Option<u32>;
}

/// The Vorbis sound track of one clip, fed from the same Ogg demux as the video and decoded with `lewton`'s
/// low-level headers and audio packet API (not its single-stream reader, which cannot demux a multiplexed .ogv).
/// `MAX_DIRECTED_FRAMES` is defined once in `audio::stream` and re-exported here as `video::MAX_DIRECTED_FRAMES`.
pub struct AudioDecoder { .. }
impl AudioDecoder {
    /// Opens the Vorbis serial from `bytes`; a silent clip (no Vorbis stream) gives an empty decoder with rate 0.
    pub fn open(bytes: Box<dyn ClipBytes>) -> Result<AudioDecoder, VideoError>;
    pub fn sample_rate(&self) -> u32;
    pub fn channels(&self) -> u8;
    pub fn frames(&self) -> u64;
    /// Decodes up to `max_frames` stereo frames into `out` as interleaved L,R f32 (mono duplicated); returns
    /// frames written, 0 at the end. At most one Vorbis packet of samples is decoded per call.
    pub fn read(&mut self, out: &mut [f32], max_frames: usize) -> Result<usize, VideoError>;
    /// Seeks to stereo frame `frame`, clamped to `frames`, dropping packets and samples up to it; lands on
    /// `frame` whether it scanned a granule or decoded forward, or returns a typed error.
    pub fn seek(&mut self, frame: u64) -> Result<(), VideoError>;
    /// Fills `source` without blocking; returns stereo frames pushed. It reads `source.generation()`; when that
    /// differs from the generation this decoder last produced for (always on the first call, and whenever a new
    /// `PcmSource` replaces an old one because generations are unique), it seeks the decoder to
    /// `source.origin_sample()` (the buffer is empty right after a seek) and drops its pending samples (those
    /// belonged to the old origin). While the generation matches, it keeps a pending remainder `Vec<f32>` of at
    /// most one Vorbis packet (<= 8192 stereo frames, about 64 KiB): it decodes a packet only when the pending
    /// buffer plus a packet fits, or pushes the pending samples through the all-or-nothing
    /// `PcmSource::push_if(samples, generation)`. `push_if` returning 0 (ring full, or the host seeked between
    /// check and push) leaves the samples pending; on the next call with the same generation they are retried in
    /// order (on a generation change they are dropped as old-origin), so no sample is lost or duplicated. When the
    /// decoder reaches the end: if `source.looping()` it seeks the decoder to 0 and keeps pushing seamlessly
    /// (same generation, no buffer drop, no gap); otherwise it calls `source.end()` once pending is flushed and
    /// stops until a new generation. Never overfills `PcmSource`.
    pub fn fill(&mut self, source: &audio::stream::PcmSource) -> Result<usize, VideoError>;
}

/// The test clip generator is `crates/video/examples/make_test_clip.rs` (VP-5), not library API: examples may
/// use dev-dependencies (`vorbis-enc`), while library code may not. Running it with a path writes the clip;
/// running it with `--check` regenerates in memory and compares the SHA-256 with the committed
/// `crates/samples/videos/intro.ogv`, failing on any difference. The generator is deterministic: same bytes on
/// every machine and run. It builds 2 s, 24 fps, 320x180, 48 frames of colour bars with a per-frame counter
/// bar and 48 kHz stereo Vorbis with an 880 Hz beep every 24 frames, using oxideav-theora's MIT encoder,
/// `vorbis-enc` and the `ogg` writer; validated against ffmpeg 8.0.1 at authoring time.

/// The headless bench (rule 15 and conformance test 4), modelled on `physics::stream::bench`:
/// `video::bench::{run, BenchReport, BUDGETS}`. `run` probes, decodes every frame, seeks to several frames,
/// decodes the audio into a bounded `PcmSource` and reports deterministic counts plus wall times; the test
/// checks counts and peak bytes against frozen `BUDGETS`, wall times are printed and never asserted.
pub mod bench {
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct BenchCounts {
        pub frames_decoded: u64,
        pub packets_decoded: u64,
        pub pages_read: u64,
        pub seek_keyframes: u64,
        pub seek_decodes: u64,
        pub audio_packets: u64,
        pub audio_frames_pushed: u64,
        pub peak_rgba_bytes: u64,
        pub peak_compressed_bytes: u64,
        pub peak_audio_bytes: u64,
    }
    pub const BUDGETS: BenchCounts;
    #[derive(Clone, Debug)]
    pub struct BenchReport { pub counts: BenchCounts, pub sections: Vec<(&'static str, std::time::Duration)> }
    pub fn run(clip: &[u8]) -> Result<BenchReport, VideoError>;
}
```

### `audio` additions

```rust
// crates/audio/src/stream.rs
pub const MAX_DIRECTED_FRAMES: usize = 8192; // stereo frames buffered ahead, about 170 ms at 48 kHz

/// A bounded, seekable stereo PCM ring shared by a producer (the video host on its own thread on native, the
/// browser pump on the web) and one directed voice in the `Mixer` (rule 17). Cloning shares the same ring.
#[derive(Clone)]
/// A FIFO ring of stereo frames with a logical start position. `origin_sample` and `consumed` (stereo frames
/// read since the last seek) define `position() = origin_sample + consumed`, which can exceed `frames` while
/// looping. The ring never wraps by itself: looping is the producer's job (`AudioDecoder::fill`), so a loop is
/// seamless (no generation bump, no buffer drop, no gap).
pub struct PcmSource { .. }
impl PcmSource {
    /// A source starting at stereo frame 0 (`origin_sample = 0`). Its `generation` comes from a process-wide
    /// `AtomicU64` in `audio::stream`, so two sources (including `new` vs `new_at`) never share a generation.
    pub fn new(sample_rate: u32, frames: u64) -> PcmSource;
    /// A source whose stream starts at stereo frame `start` (clamped to `frames`), for a `Resync` at a non-zero
    /// sample or a seek before play: the buffer is empty, `origin_sample = start` and a fresh unique `generation`
    /// from the same `AtomicU64`, so even an `AudioDecoder` that saw the previous source's generation sees a
    /// change and seeks to `start`.
    pub fn new_at(sample_rate: u32, frames: u64, start: u64) -> PcmSource;
    pub fn sample_rate(&self) -> u32;
    /// Total stereo frames in one pass of the clip (`audio_frames`), 0 when unknown.
    pub fn frames(&self) -> u64;
    /// Interleaved stereo samples currently buffered (0 to `2 * MAX_DIRECTED_FRAMES`).
    pub fn buffered(&self) -> usize;
    /// Interleaved stereo sample slots free for `push`.
    pub fn free(&self) -> usize;
    /// Appends interleaved stereo samples into free space; returns samples taken (0 when full or ended).
    pub fn push(&self, samples: &[f32]) -> usize;
    /// The atomic, all-or-nothing producer step: under one lock it checks `self.generation() == generation` and
    /// `free() >= samples.len()`, and only then appends ALL of `samples`; otherwise it takes nothing and returns
    /// 0 (never a partial push). `AudioDecoder::fill` keeps the un-pushed remainder in its own pending buffer (at
    /// most one Vorbis packet, about 64 KiB) and retries on the next call, so no sample is ever lost or reordered
    /// and a host `seek` between check and push can never leave old-origin samples in a cleared buffer.
    pub fn push_if(&self, samples: &[f32], generation: u64) -> usize;
    /// The mixer's read: pops up to `out.len()` interleaved samples, advances `consumed`, fills silence on
    /// underrun and returns samples. Returns 0 once ended and drained.
    pub fn read(&self, out: &mut [f32]) -> usize;
    /// Clears the buffer, sets `origin_sample` to `frame` (clamped to `frames`), resets `consumed` to 0 and bumps
    /// `generation`. Used by host seeks and `Resync` before `play_directed`; never called on a loop wrap.
    pub fn seek(&self, frame: u64);
    /// `origin_sample + consumed` in stereo frames; can exceed `frames` on a looping source.
    pub fn position(&self) -> u64;
    /// The sample the empty buffer logically starts at; equal to `position()` immediately after a seek.
    pub fn origin_sample(&self) -> u64;
    /// Unique across all sources (process-wide `AtomicU64`; each `seek` allocates the next value).
    /// `AudioDecoder::fill` remembers the generation it is producing for; a different value (a new source or a
    /// `seek`) makes it seek its decoder to `origin_sample` and drop pending samples.
    pub fn generation(&self) -> u64;
    pub fn pause(&self);
    pub fn resume(&self);
    pub fn paused(&self) -> bool;
    pub fn set_looping(&self, looping: bool);
    pub fn looping(&self) -> bool;
    /// The producer reached the end without looping: play out what is buffered, then `ended` is true.
    pub fn end(&self);
    pub fn ended(&self) -> bool;
}

// crates/audio/src/backend.rs, re-exported from audio
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DirectedCmd {
    /// Recorded by `play_directed` (the `PcmSource` itself is not stored in the command log).
    Start { bus: Bus, volume: f32, looping: bool },
    Pause,
    Resume,
    Seek(u64),
    Loop(bool),
    Volume(f32),
    Stop,
}

pub enum AudioCommand {
    // ... existing variants ...
    Directed { id: u32, cmd: DirectedCmd },
}

pub trait AudioBackend {
    // ... existing methods ...
    /// Starts or replaces directed voice `id` reading `source` on `params.bus` at `params.volume` (before bus and
    /// master volumes and bus effects). Default does nothing, so existing test backends compile unchanged.
    fn play_directed(&mut self, _id: u32, _source: PcmSource, _params: PlayParams) {}
    /// Applies a control to directed voice `id`; `Stop` removes it. `Start` is ignored here (only
    /// `play_directed` starts a voice and records `DirectedCmd::Start`). Default does nothing.
    fn control_directed(&mut self, _id: u32, _cmd: DirectedCmd) {}
}

// The explicit blanket impl must forward both new methods (otherwise `AudioPlayer<Box<dyn AudioBackend>>`,
// which the runners and `PlayOptions.audio` use, would hit the no-op defaults):
impl AudioBackend for Box<dyn AudioBackend> {
    fn play_directed(&mut self, id: u32, source: PcmSource, params: PlayParams) {
        (**self).play_directed(id, source, params);
    }
    fn control_directed(&mut self, id: u32, cmd: DirectedCmd) {
        (**self).control_directed(id, cmd);
    }
}

// NullBackend records `AudioCommand::Directed { id, cmd }` for all seven AudioPlayer methods: `play_directed`
// records `DirectedCmd::Start { bus, volume, looping }`, and the six controls record their variant. DesktopBackend,
// WebBackend and NullBackend keep working through their `Mixer`/recording state.

// Mixer gains at most MAX_DIRECTED (4) directed voices, mixed after streams with the same bus volumes and effect
// chains as one-shots and streams; DesktopBackend, WebBackend and NullBackend forward the two methods (Null records
// `AudioCommand::Directed`).
impl Mixer {
    pub const MAX_DIRECTED: usize = 4;
    /// Starts or replaces directed voice `id`; `params.bus` routes it, `params.volume` scales it, `params.looping`
    /// sets the source's looping. When every directed voice is in use and `id` is new, the oldest directed voice
    /// is evicted and its `PcmSource` dropped (never silently dropped, never mixed into another slot). The voice
    /// resamples the source rate to the mixer's output rate with `StreamVoice`'s step logic and applies bus
    /// volumes and bus effects.
    pub fn play_directed(&mut self, id: u32, source: PcmSource, params: PlayParams);
    pub fn control_directed(&mut self, id: u32, cmd: DirectedCmd);
    pub fn active_directed(&self) -> usize;
}

// AudioPlayer<B> gains seven forwarding methods, each calling the backend and recording nothing itself:
impl<B: AudioBackend> AudioPlayer<B> {
    pub fn play_directed(&mut self, id: u32, source: PcmSource, params: PlayParams);
    pub fn pause_directed(&mut self, id: u32);
    pub fn resume_directed(&mut self, id: u32);
    pub fn seek_directed(&mut self, id: u32, frame: u64);
    pub fn set_directed_looping(&mut self, id: u32, looping: bool);
    pub fn stop_directed(&mut self, id: u32);
    pub fn set_directed_volume(&mut self, id: u32, volume: f32);
}

// crates/audio/src/captions.rs
impl Captions {
    /// Replaces the video caption block for this tick (rule 19). The stored order is always `[sound captions,
    /// oldest first by arrival][video lines, in cue order]`. Video entries have `side: None`, `left_ns: u64::MAX`
    /// (a sentinel skipped by `advance`) and a private `video: true` marker; sound captions keep their usual
    /// wall-time decay. `set_video` removes the old video block, drops empty lines and deduplicates within the
    /// video lines only (a video line with the same text as a sound caption still shows; dedupe is within each
    /// kind), then appends the remaining lines after the sound block. `hear` removes a repeated same-text-same-side
    /// sound caption and inserts the new sound caption at the end of the sound block, before the video block (so
    /// sound captions stay oldest first and video entries stay last). After either call, while `shown().len() >
    /// MAX_CAPTIONS` the oldest sound caption is removed first, then the oldest video line. `set_video(&[])`
    /// clears only video; `clear()` clears both.
    pub fn set_video(&mut self, lines: &[String]);
}
```

`Caption` gains a private `video: bool` marker (no code outside the module constructs `Caption` literals; tests read its public fields). `lines()` and `shown()` return the same stored order: sound captions oldest first, then video lines.

### `render` additions

```rust
// crates/render_core/src/video.rs, re-exported as `render::video` (the frame builder lives in `render_core`,
// which other renderers build on directly)
/// One decoded RGBA8 frame ready for upload; `pixels.len() == width * height * 4`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameRgba { pub width: u16, pub height: u16, pub pixels: std::sync::Arc<Vec<u8>> }

/// The key of one video texture slot: a clip and one of its frames. Two items with the same clip and different
/// frames get different keys and different slots.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct VideoKey { pub video: VideoId, pub frame: u32 }

/// The most distinct `(video, frame)` pairs one frame can draw; rule 13. More pairs in a frame draw nothing for
/// the extra items and are reported as omitted.
pub const MAX_VIDEO_TEXTURES: usize = 4;

/// Pixels for video items, supplied by the host. Called synchronously while a frame is built; it must not block
/// on a worker (the runtime provider decodes synchronously on a cache miss) and returns `None` when the clip or
/// frame is unavailable, in which case the item draws nothing. `Debug` is required so `GameFrame` keeps its
/// derived `Debug`.
pub trait VideoFrames: std::fmt::Debug {
    fn frame(&self, video: VideoId, frame: u32) -> Option<FrameRgba>;
    /// Why `(video, frame)` cannot be drawn, for `Composer::videos` and capture descriptions; `None` when it
    /// is available or the provider does not track errors.
    fn error(&self, _video: VideoId, _frame: u32) -> Option<String> { None }
}

// crates/render_core/src/game_frame.rs, re-exported from `render::compose`
pub struct GameFrame<'a> {
    // ... existing fields ...
    /// Pixels for `DrawItem::Video`; `None` draws no video items.
    pub videos: Option<&'a dyn VideoFrames>,
}
impl<'a> GameFrame<'a> {
    /// The same frame with `frames` as its video pixel source; `still` leaves `videos` as `None`.
    pub fn with_videos(self, frames: &'a dyn VideoFrames) -> GameFrame<'a>;
}

// crates/render_core/src/video.rs
/// One `DrawItem::Video` in a frame and what the renderer does with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VideoDraw {
    pub video: VideoId,
    pub frame: u32,
    /// The texture slot (0 to `MAX_VIDEO_TEXTURES - 1`) it samples, or `None` when omitted.
    pub slot: Option<u8>,
    /// Why it was omitted: no provider, the provider's error, or over `MAX_VIDEO_TEXTURES` distinct keys.
    pub omitted: Option<String>,
}
pub struct VideoSlots { pub frames: Vec<(VideoKey, FrameRgba)>, pub draws: Vec<VideoDraw> }
pub fn video_slots(curr: &DrawList, videos: Option<&dyn VideoFrames>) -> VideoSlots;

// crates/render/src/compose.rs. `FrameReport` is unchanged (a protected test builds it field by field).
impl Composer {
    /// Every video item of the frame last drawn, in draw order.
    pub fn videos(&self) -> &[VideoDraw];
}

// crates/render/src/capture.rs
/// The plan description plus one line per omitted video item, named through the game's `VideoSet`:
/// `video <name> frame <n>: <reason>` (`<unknown #id>` when the set has no entry). `describe(draw)` stays for
/// callers without videos. Items only in `prev` and not drawn are not listed.
pub fn describe_with(draw: &DrawList, set: &VideoSet, videos: &[VideoDraw]) -> String;

// crates/render_core/src/frame.rs, re-exported as `render::frame`
pub enum Pipe {
    // ... existing variants ...
    /// `DrawItem::Video` quads for one distinct key, sampling the 2D video texture bound to its slot
    /// (`VideoInstance`, a quad per item).
    Video(VideoKey),
}
```

The `MAX_VIDEO_TEXTURES` (4) slots are reset per frame and assigned in draw order: slot `n` is the `n`th distinct `VideoKey` in the current list. A fifth distinct key in the same frame draws nothing and gets `VideoDraw { omitted: Some("more than MAX_VIDEO_TEXTURES distinct video frames") }`; nothing is evicted within a frame, and a key that appears in a later frame gets a fresh slot in that frame's order (a fifth key in a later frame draws normally). For each assigned slot `Composer` asks `videos.frame(video, frame)`; `Some(frame_rgba)` is uploaded through `SpriteRenderer::set_video_textures` when `(slot, key)` differs from the upload table for that slot (or the pixels changed), and `None` leaves the item omitted with `videos.error(video, frame)` or `"no video pixels"` as the reason. `frame.rs::push_video` batches the quads by `Pipe::Video(VideoKey)` with the same transform, source rect, flip and tint rules as `Target`; texture slots are looked up from the key. `GameFrame::is_legacy` is false when either list contains a `DrawItem::Video`. Every exhaustive `DrawItem` match (`render/src/frame.rs`, `capture.rs::extent`, `plan.rs`, `plan/select.rs`, `pipeline.rs`, `game`, `ui`, `app`) gains the variant and every `Pipe` match handles `Pipe::Video`; `push_material` on video items is out of scope for VP (materials do not apply to `DrawItem::Video`).

The whole-frame canvas renderers in `crates/port` pass no video provider, so they draw no video items; video on a ported system is outside VP.

`Plans::frame` keeps its current signature and leaves `GameFrame.videos` at `None` (no provider exists when VP-20 lands); the provider is attached through `GameFrame::with_videos` at the call sites that have a `VideoCache`: `Screenshots`/`Capturer` in VP-23, the desktop runner in VP-27 and the web player in VP-34. `Plans::frame` callers were checked: only `runtime/src/game_runner.rs` and `crates/web/src/player.rs` call it (source, updated in their steps); no test calls `Plans::frame` directly, so no protected test edits arise. `Screenshots::described` returns `Some` whenever the plan is not default OR `Composer::videos` has any omitted entry: it calls `describe_with(&list, G::videos(), composer.videos())` (plus the plan description) so a default-plan game with a failed or over-limit clip still gets the `video <name> frame <n>: <reason>` line.

### `runtime::video`, `web`, `devtools` and native helpers

```rust
// crates/runtime/src/video.rs (new module, compiled on every target; never names the web crate)
/// Builds the `ClipBytes` for one clip opened under `root` (the first existing videos root, or `None` when no
/// root has the file). `runtime` does not reference `web`: the web player injects `WebOpener` here.
pub trait BytesOpener: Send + Sync {
    /// `expected_len` is `meta.bytes`; native openers may ignore it and let `VideoStore::bytes` compare the
    /// opened length, while the web opener passes it to `WebClipBytes` so `len()` answers before any fetch.
    fn open(&self, meta: &ClipMeta, root: Option<&Path>, expected_len: u64) -> Result<Box<dyn ClipBytes>, VideoError>;
}
/// The default opener: `FileBytes::open(root.join(meta.file))`, `NotFound` when `root` is `None`.
pub struct FileOpener;
impl BytesOpener for FileOpener { .. }

pub struct VideoStore { .. }
impl VideoStore {
    /// Default roots in order: `LINTERNA_VIDEO_DIR`, the packaged `videos` folder (rule 21), `videos/` in the
    /// current folder (development and tests); default opener `FileOpener`. An explicit folder set by
    /// `play`/`Screenshots` is checked before all of them and overrides `LINTERNA_VIDEO_DIR`.
    pub fn new() -> VideoStore;
    /// The default roots from given values, so tests need not change the process environment.
    pub fn from_sources(env: Option<PathBuf>, exe: Option<&Path>, current: &Path) -> VideoStore;
    pub fn in_dir(dir: impl Into<PathBuf>) -> VideoStore;
    /// A store with a custom opener (the web player passes `WebOpener`); the opener replaces `FileOpener`.
    pub fn with_opener(opener: Box<dyn BytesOpener>) -> VideoStore;
    pub fn set_opener(&mut self, opener: Box<dyn BytesOpener>);
    pub fn set_dir(&mut self, dir: impl Into<PathBuf>);
    /// The first existing path for `meta.file` across the roots; `None` when no root has it. `meta.file` is
    /// validated first: relative, no `..`, no leading `/`, otherwise `None` (`bytes` turns that into `UnsafePath`).
    pub fn path_for(&self, meta: &ClipMeta) -> Option<PathBuf>;
    /// Validates `meta.file` first (relative, no `..`, no leading `/`) -> `UnsafePath`. On native it resolves the
    /// first root holding `meta.file` (explicit > `LINTERNA_VIDEO_DIR` > packaged > `videos/`), calls the opener
    /// (`FileOpener` by default) with that root and `meta.bytes`, and rejects a `len() != meta.bytes` with
    /// `Corrupt`. On wasm (`cfg(target_arch = "wasm32")`) it skips `path_for` and makes no `std::fs` call: it
    /// calls the opener with `root = None` (the player installed `WebOpener`), then compares `len()` with
    /// `meta.bytes`. It never hashes a whole file synchronously. Full SHA-256 verification happens at
    /// asset build and `--check` (`probe`), in `video::verify_hash` when a host opts in (the native worker once
    /// per clip, the Android copy marker, tests), never on the capture path. `bytes` returns `UnsafePath`,
    /// `NotFound`, `LimitExceeded`, `Corrupt` (when the opened length differs from `meta.bytes`) or `Io`; a hash check mismatch is `HashMismatch`.
    pub fn bytes(&mut self, meta: &ClipMeta) -> Result<Box<dyn ClipBytes>, VideoError>;
    /// Streams the clip through `video::verify_hash` against `meta.sha256`, returning `HashMismatch` on a
    /// difference; optional for hosts (the worker calls it once before decoding a clip on native).
    pub fn verify_hash(&mut self, meta: &ClipMeta) -> Result<(), VideoError>;
}

/// Decode failures collected once per clip per run (bounded queue, at most 16 distinct clip ids): `VideoCache`
/// and `VideoWorker` push `(video, error)`; the first error per clip wins and later ones are dropped. The
/// runner drains the queue each tick and turns entries into `VideoNotice::Failed` and one log line; tests and
/// captures drain or read it directly. `clear()` runs on session restart/config reload/save load.
pub struct VideoFailures { .. }
impl VideoFailures {
    pub fn new() -> VideoFailures;
    pub fn push(&mut self, video: VideoId, error: String);
    pub fn drain(&mut self) -> Vec<(VideoId, String)>;
    pub fn get(&self, video: VideoId) -> Option<&str>;
    pub fn clear(&mut self);
}
pub type VideoFailuresHandle = std::sync::Arc<std::sync::Mutex<VideoFailures>>;

/// Synchronous tick-frame provider with a bounded cache (`FRAME_CACHE` frames per clip, `MAX_ACTIVE_CLIPS` clips),
/// shared as `Clone` (`Arc<Mutex<..>>`): captures hold one directly; the window holds one shared with the worker
/// and implements `render::video::VideoFrames` for both. The cache owns a `VideoStore`, at most one main-thread
/// fallback decoder in total (opened on a cache miss and replaced when a different clip misses) and the failure
/// queue; the worker owns one decoder per active clip and inserts finished frames through `insert`, so the
/// fallback decoder and a worker decoder are separate (a miss never waits on the worker) and the worker's output
/// lands in the same `FRAME_CACHE` slots. `insert` evicts the least recently used other-clip bucket when the
/// `MAX_ACTIVE_CLIPS` buckets are full. Clips past `MAX_ACTIVE_CLIPS` are allowed: a third `Play` is legal and
/// such clips are not worker-cached, drawing through the sync fallback uncached (memory bound unchanged). A frame at or past `meta.frames` returns `None` before reaching the
/// decoder; an id with no `VideoSet::get` entry records `UnknownVideo(id.0)`.
pub struct VideoCache { .. }
impl Clone for VideoCache { .. }
impl VideoCache {
    pub fn new(store: VideoStore, set: &'static VideoSet) -> VideoCache;
    /// Cache hit, forward decode, or seek to the nearest keyframe; a decode error is pushed to the shared
    /// `VideoFailures` once per clip and returns `None`; the frame returned is always `frame`, never a wall-clock
    /// or nearest frame (rule 11).
    pub fn get(&self, video: VideoId, frame: u32) -> Option<FrameRgba>;
    /// Stores a frame the worker finished; when the `MAX_ACTIVE_CLIPS` clip buckets are full and `video` has no
    /// bucket, evicts the least recently used other-clip bucket first (the same rule as the struct doc).
    pub fn insert(&self, video: VideoId, frame: u32, rgba: FrameRgba);
    pub fn failures(&self) -> VideoFailuresHandle;
    pub fn error(&self, video: VideoId, frame: u32) -> Option<String>;
}
impl render::video::VideoFrames for VideoCache { .. }
impl std::fmt::Debug for VideoCache { .. }

/// Native decode worker (VP-26): std::thread(s), one decoder per active clip (at most `MAX_ACTIVE_CLIPS`),
/// frames decoded ahead into the shared `VideoCache` and audio fed into `PcmSource`s. The worker only prepares
/// requested `(video, frame)` pairs; it never chooses a frame. The ahead request window is the current tick's
/// target frame plus up to `FRAME_CACHE - 1` upcoming distinct frames per clip (at most `FRAME_CACHE` frames in
/// flight per clip). On opening a clip the worker may call `verify_hash` once.
pub struct VideoWorker { .. }
impl VideoWorker {
    /// Takes only the shared cache; failure handles come from `cache.failures()` so they cannot diverge.
    pub fn new(store: VideoStore, set: &'static VideoSet, cache: VideoCache) -> VideoWorker;
    /// Requests ahead-of-time decode of `(video, frame)`; bounded to `FRAME_CACHE` queued frames per clip.
    pub fn request(&self, video: VideoId, frame: u32);
    /// `#[cfg(feature = "audio")]`; attaches the clip's `PcmSource` (replacing any previous one for `video`): every worker loop turn refills
    /// attached sources from `AudioDecoder::fill` whenever they have free space, even when no frame requests
    /// arrive. `Stop` calls `detach_audio`. The worker loop waits with `recv_timeout(5 ms)` while any source is
    /// attached (and blocks on the channel when none is), so a draining ring refills within about 5 ms.
    #[cfg(feature = "audio")]
    pub fn attach_audio(&self, video: VideoId, source: PcmSource);
    #[cfg(feature = "audio")]
    pub fn detach_audio(&self, video: VideoId);
    /// A frame the worker has finished and put in the shared cache, if ready (same as `cache.get` without the
    /// sync fallback).
    pub fn cached(&self, video: VideoId, frame: u32) -> Option<FrameRgba>;
    pub fn failures(&self) -> VideoFailuresHandle;
    pub fn shutdown(&mut self);
}
impl std::fmt::Debug for VideoWorker { .. }

/// What the host reports and acts on once; the game never receives a notice (rule 8). `Ended` and the unknown-id
/// `Failed` come from `VideoDirector.after_tick`; decode `Failed` comes from draining `VideoFailures`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VideoNotice { Ended { video: VideoId }, Failed { video: VideoId, error: String } }
/// What the director asks of the audio player for one clip; the host maps each to a directed stream call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VideoAudio {
    /// Play from sample 0 (Play always anchors frame 0).
    Start { video: VideoId, looping: bool },
    Pause { video: VideoId },
    /// Resume at the anchor's frozen sample (host seeks to `sample`, then resumes).
    Resume { video: VideoId, sample: u64 },
    /// Seek to the anchor's sample for `frame` (`ClipMeta::sample_at_frame`).
    Seek { video: VideoId, sample: u64 },
    /// Re-sync after a rebuild (rewind or equal-tick call): stop any voice and start this clip at `sample`, or
    /// start it paused when `running` is false. Idempotent.
    Resync { video: VideoId, sample: u64, running: bool, looping: bool },
    Loop { video: VideoId, looping: bool },
    Volume { video: VideoId, volume: u8 },
    Stop { video: VideoId },
}
/// One tick's output of the director: notices, audio instructions and the caption lines active at the tick.
#[derive(Default, Debug, PartialEq)]
pub struct VideoTick { pub notices: Vec<VideoNotice>, pub audio: Vec<VideoAudio>, pub captions: Vec<String> }

/// The presentation state machine: one playhead per clip id (rule 18), pure integer arithmetic, driven only by
/// recorded `video.*` events. Its anchor per clip is `(start_tick, start_frame, start_sample, loops, running,
/// looping, volume)`; it logs every video event for the session with its tick (no cap; bounded by the session's
/// recorded events). It never decodes and never sees decode errors.
pub struct VideoDirector { .. }
impl VideoDirector {
    pub fn new(set: &'static VideoSet, tick_rate: u32) -> VideoDirector;
    /// Applies `events` at state tick `tick`. When `Some(last) = last_tick` and `tick <= last`, it truncates the
    /// event log to ticks `< tick`, resets playheads, and rebuilds by replaying the log (marking unknown ids as
    /// reported without emitting); then applies `events` and stores the log entry for `tick`. Outputs are a pure
    /// function of the log before `tick` plus `events`. Calling again with the last tick and the same events returns the
    /// cached `VideoTick` unchanged (equal-tick safe). A rebuild also emits `Stop` for clips that had a voice and no
    /// longer exist, and `Volume` after a `Resync` whose gain is not 255. Notices: `Ended` is evaluated from the pre-event playhead: a
    /// non-looping running clip with `tick >= start + ticks` emits `Ended` on the transition tick `E` unless the tick's
    /// events contain `Stop` for it (Stop wins at `E`; a Play restart at `E` does not suppress Ended). The
    /// director keeps an `ended_reported` flag per playhead: `Ended` is emitted only when `E` is reached and the
    /// flag was false, then the flag is set, so tick `E + 1` and later (even with no events) never emit it again;
    /// a new `Play` or `Seek`/`Resume` that starts a fresh run clears the flag;
    /// unknown-id `Failed` once per unknown id at the tick it first appears in the rebuilt timeline (cleared by
    /// `reset`/rebuild). Audio: event instructions for `tick`, plus `Stop` on a newly ended clip; when a rebuild
    /// happened, the event instructions are followed by a trailing `Resync` for every active clip, and a
    /// `Resync` replaces that clip's active voice (idempotent double stop/start). Captions: active cue lines of
    /// showing clips at `tick`, deduplicated across clips and cues (same text once per tick, in play/cue order).
    /// Unknown clip ids change nothing else. The event log is unbounded `O(video commands)`, in the same order as
    /// the session's recorded events, and is never truncated except by the rebuild rule above.
    pub fn after_tick(&mut self, events: &[Event], tick: u32) -> VideoTick;
    /// The playhead of `video` at `tick`; `None` when no play has been seen for it or it has stopped.
    pub fn playhead(&self, video: VideoId, tick: u32) -> Option<Playhead>;
    /// Clips currently showing at `tick` with the frame to draw, in play order (the order their current play
    /// started; after a rebuild/restart it follows the rebuilt log order). Frames are clamped to `frames - 1`;
    /// a stopped or ended clip is not active.
    pub fn active(&self, tick: u32) -> Vec<(VideoId, u32)>;
    /// Forgets all playheads, the event log and the reported-unknown set (session restart, config reload, save
    /// load). Development rewind does not call this; `after_tick` rebuilds from its log.
    pub fn reset(&mut self);
}

// crates/web/src/video.rs (wasm32 only, window arithmetic compiled on the host for tests)
pub const WEB_FETCH_WINDOW: usize = 1 << 20;  // 1 MiB retained window
pub const WEB_FETCH_CHUNK: usize = 256 << 10; // 256 KiB per fetch chunk
pub const WEB_DECODE_SLICE_PACKETS: usize = 8; // packets decoded ahead per animation frame
/// The fetch pump shared by the player, `WebOpener` and every `WebClipBytes`: `Arc<Mutex<FetchQueue>>` (Send,
/// no `Rc`). The player builds one `WebPump::new()`, polls `pump.poll()` once per animation frame to advance
/// in-flight chunks, and passes a clone to `WebOpener::new(pump.clone())`. Host tests pass a fake pump that
/// serves chunks from memory.
pub struct WebPump { .. }
impl WebPump {
    pub fn new() -> WebPump;
    pub fn poll(&self);
    pub fn clone(&self) -> WebPump; // also Clone
    /// `#[cfg(feature = "audio")]`; attaches a clip's `PcmSource` (replacing any previous one for `video`); each
    /// `WebPump::poll()` (once per animation frame) refills attached sources from `AudioDecoder::fill` whenever
    /// they have free space, so web audio loops and seeks use the same producer protocol as native.
    pub fn attach_audio(&self, video: VideoId, source: PcmSource);
    pub fn detach_audio(&self, video: VideoId);
}
/// `video::ClipBytes` over the bounded fetch window: `len()` returns the expected length (`meta.bytes`, or the
/// `Content-Length` once known) before any fetch completes; `read_at` returns `Pending` for unfetched ranges and
/// `Corrupt` if the fetch completes with a different total length. `Send` (Arc/Mutex).
pub struct WebClipBytes { .. }
/// The web `BytesOpener`: ignores the root and builds `WebClipBytes` for `meta.file` as the page-relative URL
/// `videos/<meta.file>` with `expected_len` and the shared pump (the `web` crate depends on `runtime` for the
/// trait and never the reverse).
pub struct WebOpener { .. }
impl WebOpener {
    pub fn new(pump: WebPump) -> WebOpener;
}
impl runtime::video::BytesOpener for WebOpener {
    fn open(&self, meta: &ClipMeta, _root: Option<&std::path::Path>, expected_len: u64) -> Result<Box<dyn video::ClipBytes>, VideoError>;
}
/// Host-compiled per-tick playback step (unconditional, no `#[cfg]`), used by the wasm player and by
/// `web/tests/video_player.rs`: each call pumps fetch progress, advances the director/captions, decodes at most
/// `WEB_DECODE_SLICE_PACKETS` packets ahead and returns the tick's target frame (`None` while `Pending` or
/// failed). The wasm `player` calls this same helper.
pub struct VideoPlayback { .. }
impl VideoPlayback {
    /// It builds its stores over `WebOpener::new(pump)` and drives `VideoHost::inline`, the runtime's host with
    /// no thread (`VideoWorker::inline`, VP-34a); the composer draws from `frames()`, decoded frames only.
    pub fn new(set: &'static VideoSet, tick_rate: u32, pump: WebPump) -> VideoPlayback;
    /// Drives the director, then maps `VideoTick.audio` to the `AudioPlayer` (`play_directed`, `pause_directed`,
    /// `seek_directed`+`resume_directed` on `Resume`, `stop_directed` on `Stop`/`Ended`, `set_directed_looping`,
    /// `set_directed_volume`) and `WebPump::attach_audio` on `Start`/`Resync`/`Resume`, `detach_audio` on
    /// `Stop`/`Ended` (`#[cfg(feature = "audio")]`, which the web player enables).
    pub fn after_tick(&mut self, events: &[Event], tick: u32) -> VideoTick;
    /// Pumps fetch progress, decodes at most `WEB_DECODE_SLICE_PACKETS` packets ahead and returns the tick's
    /// target frame (`None` while `Pending` or failed); calls `pump.poll()` (which refills attached audio).
    pub fn frame(&mut self, tick: u32) -> Option<FrameRgba>;
    pub fn captions(&self) -> Vec<String>;
}
// In the web player:
//   let pump = web::video::WebPump::new();
//   let mut play = web::video::VideoPlayback::new(G::videos(), G::TICK_RATE, pump);
//   each frame: pump.poll(); ...; play.after_tick(events, tick); play.frame(tick);
// The runtime never names the web crate.

// crates/devtools/src/assets.rs
pub struct VideoSpec {
    /// Relative to the game's videos root `crates/<game>/videos`: relative, no `..`, no leading `/`, ends `.ogv`.
    pub path: String,
    pub bus: VideoBusSpec,          // "music" (default) or "sfx"
    pub volume: u8,                 // default 255
    /// Optional sidecar JSON path, relative to the same videos root: relative, no `..`, no leading `/`, `.json`.
    pub captions: Option<String>,
    pub license: String,
    pub attribution: String,        // default ""
}
/// The loose source files named by the manifest's `videos`, in name (BTreeMap) order, each
/// `root/crates/<game>/videos/<spec.path>`.
pub fn video_files(root: &Path, game: &str) -> Result<Vec<PathBuf>>;
/// Copies every manifest video from `root/crates/<game>/videos/<spec.path>` to `<dest>/<spec.path>` (creating
/// parents); manifest-driven, never a glob. `dest` is the target's `videos` root.
pub fn copy_videos(root: &Path, game: &str, dest: &Path) -> Result<Vec<PathBuf>>;

// crates/android_native/src/assets.rs (Android only)
// The destination is under `app::internal_data_dir()` (Context.getFilesDir()).
/// Streams the APK asset `name` (for example `videos/intro.ogv`) into `dest` in 64 KiB chunks and returns its
/// length; JNI only, no NDK. The runtime copies to app data once when the hash marker does not match, then
/// reads through `FileBytes` so seeking is cheap.
pub fn copy_asset(name: &str, dest: &Path) -> std::io::Result<()>;
```

The `linterna` facade re-exports the `video` crate (`linterna::video`), adds `Play::video_dir`, wires `PlayOptions.videos`, re-exports `clip_frames_in`/`clip_each_in` in `linterna::clip`, and puts `VideoId`, `VideoSet`, `ClipMeta`, `CaptionCue`, `VideoBus`, `Playhead` and `VideoCmd` in its prelude.

## Format and codec choice

All metadata below was checked live on 2026-12-20 on this machine against crates.io, the downloaded crate sources and rustc 1.95.0; source-level facts (unsafe sites, build scripts, MSRV, cross-target checks) were verified by inspecting the tarballs and running `cargo check` for `wasm32-unknown-unknown`, `aarch64-apple-ios` and `aarch64-linux-android`. Decode quality was checked by building and running all three pure-Rust Theora decoders over the same 12 libtheora-generated `.ogv` clips from `theora_nrp`'s tests/data and comparing per-frame Y-plane FNV hashes.

| Candidate | Version | License | Language and unsafe | MSRV and targets | Verdict and evidence |
| --- | --- | --- | --- | --- | --- |
| `oxideav-theora` | 0.0.14 | MIT | Pure Rust, `#![deny(unsafe_code)]`, 0 unsafe sites, no `build.rs`, about 59k lines including an encoder | `rust-version = 1.95` (exact match), edition 2024; builds on 1.95.0; `cargo check` passed for wasm32-unknown-unknown, aarch64-apple-ios and aarch64-linux-android | Chosen. Packet-level Theora decoder (ident/setup headers, `FrameDecoder`, `decode_frame`, `crop_for_display`, granule helpers for seeking), serial by default (`std::thread::scope` only when `set_threads(>1)`), no floats on the decode path. Sample-exact against libtheora: byte-identical Y planes with `theora_nrp` (whose golden hashes are checked against libtheora 1.1.1) on all 12 clips, including 4:2:0, 4:2:2, 4:4:4, intra, inter, 2560x1600 and a zero-byte duplicate frame start. 14 releases since 2026-05, updated 2026-12-13, 4368 downloads. |
| `oxideav-core` | 0.1.44 | MIT | Pure Rust; 11 `unsafe` sites in `src/arena/{mod,sync}.rs` (an arena allocator: `Send`/`Sync`, `alloc_zeroed`, `dealloc`, slice from raw parts, all with SAFETY comments) | `rust-version = 1.95`; builds on 1.95.0 | Transitive dependency of `oxideav-theora`, approved with it and documented here. This is third-party unsafe in a dependency, never first-party: every Linterna crate stays `#![forbid(unsafe_code)]`, and existing approved dependencies (`wgpu`, `winit`, `cpal`, `gilrs`) already contain unsafe. The only alternative with zero unsafe anywhere (`theora_nrp`) refuses rustc 1.95 (below). |
| `ogg` | 0.9.2 | BSD-3-Clause | Pure Rust, zero unsafe sites, no `build.rs` | `rust-version = 1.61`; all targets | Chosen for Ogg page and packet demux, and for writing the test clip. The lock already carries `ogg` 0.8.0 transitively through `lewton` 0.10.2; the direct dependency is 0.9.2 because it is the current release and the two pure-Rust copies coexist until `lewton` updates. `lewton` is still used (unchanged) for Vorbis decode. |
| `lewton` | 0.10.2 | MIT/Apache-2.0 | Pure Rust, already approved and in the tree | Already building on all targets | Chosen for Vorbis decode, through its low-level header and audio-packet API so Theora and Vorbis packets come from one Ogg demux (its `OggStreamReader` reads a single logical stream and cannot demux a multiplexed `.ogv`). Adds no new dependency. |
| `vorbis-enc` | 0.1.2 | MIT/Apache-2.0 | Pure Rust, already approved and in the tree | Host tooling | Test clip audio only, already used by `cargo xtask audio`. Dev-dependency of `video`. |
| `thiserror` | 2 (already approved) | MIT/Apache-2.0 | Pure Rust | All targets | `VideoError`. |
| `js-sys` | 0.3 (wasm-bindgen family) | MIT/Apache-2.0 | Rust bindings, already in the wasm-bindgen ecosystem | wasm32 only | Web fetch only: `Uint8Array`/`ArrayBuffer` helpers for `ReadableStream` chunks read through `web-sys`; `web-sys` does not re-export typed-array helpers. Approved with the video crates in VP-1. |
| `theora_nrp` + `ogg_nrp` | 0.3.0 | BSD-3-Clause | Pure Rust, `#![forbid(unsafe_code)]`, no `build.rs`, `OgvReader` with keyframe seek and RGBA conversion | `rust-version = "1.100"` on every version (0.1.0 to 0.3.0) | Rejected for VP: cargo 1.95.0 refuses it (`rustc 1.95.0 is not supported by the following packages`). It does compile and run with `--ignore-rust-version` on 1.95, so the MSRV is a declaration, but the gate cannot pass that flag; using it means vendoring and forking about 10k lines of two crates with lowered MSRVs as new workspace members and inheriting their maintenance. Revisit if upstream lowers the MSRV or the toolchain moves. |
| `theora-rs` | 0.1.0 | MPL-2.0 | Pure Rust, 0 unsafe, about 20.6k lines including an encoder | Builds on 1.95 | Rejected: MPL-2.0 is not in `deny.toml`'s allow list (MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, Zlib, Unicode-3.0) and would need a per-crate exception and owner sign-off; weakest tests of the three; a poor fit for an MIT engine. |
| `theora` | 0.0.0 | Reserve | None | None | Not a decoder: the crates.io name is reserved for adoption only. |
| C libtheora bindings (`theora-sys`, `libtheora-sys`, `theorafile-rs`) | various | BSD-3 (libtheora) plus binding licenses | C FFI, unsafe, needs a native crate exception | No wasm32-unknown-unknown without a new emscripten/C toolchain | Rejected: breaks the web target, adds a C build for every mobile target, and needs a new unsafe exception outside `ios_native`/`android_native`. |
| libvpx/VP9 (including `env-libvpx-sys`, `webm-sys`, `webm`, `vpx-encode`) | various | BSD-3 (libvpx) | C or stale bindings | No wasm32-unknown-unknown | Rejected: no pure-Rust VP9 decoder found in a crates.io search (`vp9` sorted by downloads returns only C bindings, hardware decoders such as `cros-codecs` for Linux VAAPI and `shiguredo_video_toolbox` for Apple hardware, and WebRTC/MoQ stacks). VP9 has no safe pure-Rust cross-wasm option. |
| AV1 (`dav1d`, `dav1d-sys`, `aom-sys`, `libaom-sys`, `rav1e`, `re_rav1d`, `scuffle-av1`) | 0.12.1/0.9.1, 0.8.1, 0.1.3, 0.1.4 | BSD-2/BSD-3 | `dav1d` and `aom` are C; `rav1e` 0.8.1 is an encoder only; `re_rav1d` 0.1.3 (last updated 2024-10-15) has 563 unsafe sites and a `build.rs` with cc and nasm, x86_64/aarch64 only; `scuffle-av1` 0.1.4 only parses headers | No safe pure-Rust AV1 decoder for wasm32 | Rejected: no viable safe pure-Rust cross-wasm AV1 decoder; C dav1d/libaom break wasm32 and need a native crate exception. |
| Ogg Opus (`opus`, `audiopus`, `opus-sys`, `opus-pure`, `rusty-opus`) | 0.2.6 / 1.2.1 (pure Rust) | BSD-3 | The first three are C bindings; `opus-pure` 0.2.6 and `rusty-opus` 1.2.1 are BSD-3 pure Rust | Pure-Rust Opus builds on host; not tested cross-target | Rejected for VP: pure-Rust Opus exists now, but the container is Ogg and Vorbis through the already-approved, already-shipped `lewton` needs no new crate, no new approval and no second audio path; Opus only matters for a deferred WebM/AV1/VP9 stack. |
| Matroska/WebM demuxers (`matroska-demuxer` 0.8.2, `webm-iterable` 0.7.1, `ebml-iterable` 0.7.1) | 0.8.2 / 0.7.1 | Zlib/MIT/Apache-2.0 / MIT | Pure Rust | All targets | Rejected for VP: the demuxers are usable, but every WebM video codec (VP9, AV1) fails the safe pure-Rust cross-wasm test above; kept as the first building block if WebM is revisited. |
| Symphonia / mp4 / mp4parse | 0.6.1 | MPL-2.0 | Pure Rust | All targets | Rejected: MPL-2.0 is outside `deny.toml`'s allow list and Symphonia has no video decoder crates (its experimental video codecs are only core traits). |
| H.264 / HEVC | n/a | Patent-encumbered | n/a | n/a | Rejected by the project rule: royalty-free formats only, no H.264/HEVC in an MIT engine. |
| HTML `<video>` element | browser API | n/a | Not Rust, not decodable into pixels deterministically | Not available for Ogg Theora in Safari/iOS | Rejected as the web path; see "Web decision" below. |

Chosen stack: Ogg container (`.ogv`), Theora video (8-bit 4:2:0, 4:2:2 or 4:4:4) and Vorbis audio (mono or stereo), decoded by `oxideav-theora` plus `ogg` and `lewton`, with `vorbis-enc` and `oxideav-theora`'s MIT encoder used only to author the test clip. All five licenses are on `deny.toml`'s allow list; there is no GPL, LGPL or MPL code and no C compiler in the build.

Container rules: a clip must start with an Ogg capture pattern (`OggS`) and carry one Theora logical stream; anything else with a known non-Ogg magic (Matroska `1A45DFA3`, MP4 `ftyp`, RIFF, PNG and so on) is `UnsupportedContainer`, an Ogg without Theora headers is `UnsupportedCodec`, and an Ogg with no Vorbis serial is a valid silent clip. Theora header packets give dimensions, picture offsets (cropped to display size with `crop_for_display`), the rational frame rate and pixel format; Vorbis identification gives sample rate and channels (more than two channels or a rate outside 8 to 192 kHz is `UnsupportedCodec`). Ogg pages are read through the `ogg` crate; malformed page structure, mismatched serials, truncated headers and decode errors are `Corrupt`. The decoder tolerates leading zero-byte duplicate Theora packets (they map to duplicate display frames and do not decode again) and counts display frames from Theora granule positions so frame indices match the file's timeline. The Theora decode path and our YCbCr to RGBA conversion are integer only: 8-bit BT.601 limited range (Y 16 to 235, C 16 to 240) to full-range sRGB, 4:2:0 and 4:2:2 chroma replicated to each luma sample (no filtering, no floats), 4:4:4 direct, output RGBA8 with alpha 255 and cropped to `width` by `height`. The same conversion runs on every target and in both the window and headless paths.

## Determinism model

Video is presentation and never simulation state. The state hash, replay hashes, save files, netplay sync tests and rollback never read a clip, a frame, a decoder position, a volume or a caption; drawing a clip cannot change a hash, and `Game::videos` is not read by sessions, hashing or `game::replay::verify` (rule 2). Which frame is shown is an integer function of the state tick and the recorded `video.*` events; the decoder, its worker, the audio device and the wall clock only decide how fast that frame arrives, never which frame it is.

Ticks. The timeline tick is the state tick: the number `Session::tick_index()` returns after a step, the `GameFrame.tick` field, `DrawCtx.tick`, and the tick under which `Session` records the events emitted during the step. Events emitted by `tick` while `ctx.tick() == k` are recorded for state tick `s = k + 1`, so a game that anchors a clip during `tick` uses `let at = ctx.tick() + 1;` (rule 3). `Play { video, looping }` at tick `s` anchors the clip at `s` on frame 0, so the draw of state tick `s` shows frame 0. `DrawCtx.tick` is filled from `session.tick_index()` by the desktop/iOS runner, the web player and every capture; before any step it is 0.

Formulas. Let `meta` be `ClipMeta`, `r = tick_rate.max(1)`, `fn = fps_num`, `fd = fps_den`, `frames = meta.frames`, `rate = meta.audio_rate`, all integer, with 64-bit intermediates and saturation to `u32`:

- `frame_at(elapsed, r) = floor(elapsed * fn / (r * fd))` (`elapsed = 0` gives 0).
- `ticks_at_frame(frame, r) = ceil(frame * r * fd / fn) = floor((frame * r * fd + fn - 1) / fn)`, the first tick offset showing `frame`.
- `ticks(r) = ticks_at_frame(frames, r)`, the end tick offset: a non-looping clip started at `s` shows its last frame (index `frames - 1`) up to `s + ticks(r) - 1` and has ended at `s + ticks(r)`. For the test clip (48 frames at 24/1 fps, 60 ticks per second) `ticks = 120` ticks = 2 s, each frame lasts either 2 or 3 ticks: frame 0 shows at offsets 0 to 2, frame 1 at 3 to 4, and frame 47 at offsets 118 to 119 (`ticks_at_frame(47, 60) = ceil(47 * 60 / 24) = 118`).
- `playhead(start_tick, start_frame, loops, tick, r, looping)`: clamp `start_frame` to `frames - 1` first (same rule for looping and non-looping). Let `elapsed = tick.saturating_sub(start_tick)`, `adv = u64(frame_at(elapsed, r))`, `total = u64(start_frame) + adv`. If `looping`: `frame = (total % frames) as u32`, `loops = loops + (total / frames) as u32`, `ended = false`. If not looping: `ended = total >= frames`, `frame = total.min(frames - 1) as u32`, `loops = 0`.
- `audio_frame_at(elapsed, r) = floor(u64(elapsed) * u64(rate) / u64(r))`, the sample position in the clip's own rate; 0 for a silent clip. Frame rate does not appear: audio runs on the tick clock at `audio_rate`. At 48 kHz and 60 ticks per second, tick 60 is sample 48000 and the 2 s end tick 120 is sample 96000, matching test 5. The video frame at a tick and the audio sample at that tick both come from the same tick duration, so they agree to within one frame or sample.
- `sample_at_frame(frame, r) = audio_frame_at(ticks_at_frame(frame.min(frames - 1), r), r)`: the sample at the start of a display frame, used to anchor `Seek` and a `Seek` before `Play` (for frame 47 at 60 Hz it is `audio_frame_at(118, 60) = 94400`).
- `captions_at(frame)` returns cues with `from <= frame < to`; frame `frames` or beyond returns none.
- `duration_ms = frames * 1000 * fd / fn` (whole milliseconds, for UI only).

Commands and anchors. `ClipMeta::playhead` is the stateless reference used by tests, games and the director. The director's per-clip state keeps the anchor `(start_tick, start_frame, start_sample, loops)`, `running`, `looping`, `stopped` and `volume` (255 by default); the audio sample target at tick `t` while running is `start_sample + audio_frame_at(t - start_tick, r)`, wrapped modulo `meta.audio_frames` when looping and clamped to `meta.audio_frames` (then stopped) when not (0 means silent, no audio instructions). `Play { looping }` at tick `s` sets the anchor to `(s, 0, 0, 0)`, `running = true`, `looping`, `stopped = false`, `volume = 255` and restarts the clip even if it was playing (rule 18). `Pause` at tick `t` freezes both the playhead (`playhead(anchor, t)`) and the audio sample at `t` and sets `running = false`; a paused clip keeps showing that frozen frame and sample for every later tick until resume. `Resume` at tick `u` sets the anchor to `(u, frozen.frame, frozen.sample, frozen.loops)` and `running = true`. `Seek { frame }` at tick `t` clamps the frame to `frames - 1`, sets the anchor to `(t, frame, sample_at_frame(frame, r), loops)` and keeps the loop count and the running or paused state; on a stopped or unknown clip it creates a paused playhead at that frame (running = false, looping = false), which `Resume` later starts. `Stop` at tick `t` clears the playhead (no clip active, audio stopped, captions off); a later tick shows nothing unless a new `Play` arrives. `Volume { volume }` on an active playhead sets the clip's gain 0 to 255, multiplying `ClipMeta::volume`; it persists across pause/resume/seek and resets to 255 on `Play`; `Volume` before any `Play` or `Seek` is ignored. `Pause`, `Resume` and `Stop` before any `Play` or `Seek` are ignored. A second `Play` while running is a restart, not a second voice (rule 18). Looping never makes the director emit a seek per wrap: `PcmSource` is a FIFO and the producer's `AudioDecoder::fill` silently seeks its decoder to 0 at the clip's `audio_frames` and keeps pushing seamless samples (rule 17).

The game writes the same anchors into its own state when it cares about pause/seek/loop, or simply computes `meta.playhead(start_tick, 0, 0, ctx.tick, TICK_RATE, looping)` for straight playback; the director derives its anchors from the events alone. Both call `ClipMeta::playhead`, so they cannot disagree; conformance tests 1, 9 and 10 compare them tick by tick. A `Seek` before `Play` followed by `Resume` is tested in test 9 (paused playhead at the seek frame, then running from it).

Events, input and replay. `TickCtx::video(cmd)` emits one reserved event (`video.play`, `video.pause`, `video.resume`, `video.stop`, `video.seek`, `video.volume`), which is recorded in `Session::events`, in `GameReplay.events` and compared by `game::replay::verify` like any other event (rule 6). Starting, pausing, resuming, stopping, seeking and volume are therefore game events: they are recorded, replayed, and appear in bug reports and agent traces. Skip is game policy over recorded `Inputs`: a game checks a button or `Inputs.ui` action and emits `Stop` (or `Seek` for `Intro` skipping), so the skip is inside the hashed state and recorded input path, never an engine key or host callback (rule 7). Nothing outside `tick` can inject a video event into a session or replay; the host only reads `Session::events()` after each step and never writes state, events or hashes.

End of clip. The game owns the end: it knows the start tick it recorded and `ClipMeta::ticks(TICK_RATE)`, or calls `Playhead::ended` from `ClipMeta::playhead`. A non-looping clip's last frame draws for ticks `s + ticks - 1` and the clip is ended from `s + ticks`; the game can end its cutscene state on that tick with no host involvement, so replays, seeks and headless runs agree without any injected event (rule 8). The host's `VideoDirector` computes the same tick from the same events and evaluates `Ended` from the pre-event playhead: a non-looping clip running before the tick with `tick >= start + ticks` emits `VideoNotice::Ended { video }` on its transition tick `E` only (`ended_reported` is set, so `E + 1` never emits again), unless the tick's events contain `Stop` for that video (Stop suppresses Ended at `E`, and a tick without Stop that restarts the clip with `Play` still emits Ended). The runner stops the directed audio voice and clears the clip's captions on that notice (audio and captions only when the `audio` feature is on). Decode failures do not pass through the director: `VideoCache` and `VideoWorker` push the first `(video, error)` per clip into the bounded `VideoFailures` queue, and the runner drains it each tick into `VideoNotice::Failed { video, error }` and one stderr or `console.error` line. Captures and tools read the same events from `Composer::videos` and `capture::describe_with` (there is no debug-overlay video panel in VP). A looping clip never produces `Ended`. If a game wants its own recorded end event (for sound cues or achievements), it emits its own `Event` when its counter reaches `ticks`; the engine never does.

Seek, rewind and load. A `Session::seek` back to earlier ticks reproduces the same state, events and hashes because they are a pure function of config, seed and inputs. The director logs every `video.*` event with its tick for the session (no cap; bounded by the session's recorded events); the generated set is name-ordered and `VideoSet::get` rejects an entry whose `id` is not its index. When called with `tick <= last_tick` (development rewind, replay seek, an equal-tick re-ask, or a restart into the log), `after_tick` truncates the log to ticks `< tick`, rebuilds playheads from the remaining log (marking unknown ids seen there), applies the given events and stores the tick's log entry; its `VideoTick` outputs are a pure function of that state, so calling again with the same tick and events returns an equal `VideoTick` (equal-tick safe). On a rebuild it emits the tick's event instructions followed by a trailing `Resync` for every active clip (which replaces that clip's voice, so any replayed `Start` is stopped and replaced idempotently) so the host resets directed audio to the rebuilt playhead. On a session restart, config reload or save load the runner calls `VideoDirector::reset` (playheads, log and reported-unknown set cleared) and `VideoFailures::clear`: frames still draw because the game's own state drives `DrawItem::Video`, while audio and captions resume on the next `Play`, `Resume` or `Seek` event the game emits (the runner also resets on `LiveSession` cycling and when a replay starts). Rewind and load never touch the state hash.

Sync decode fallback on a cache miss. A capture, clip, bug report, test or any call without a ready worker frame resolves `(video, frame)` synchronously through `VideoCache::get`: it hits the cache, decodes forward, or scans to the nearest keyframe and decodes forward to exactly `frame`. A worker miss in a window frame takes the same synchronous path, so the displayed frame is always the tick's frame and never a neighbouring frame or a wall-clock decoder position (rule 11). A decode error returns `None` and the item draws nothing; it never blocks, retries per frame or picks another frame. The web player is the one exception where bytes may not have arrived yet: it shows nothing for that tick's item while `Pending` (never a different frame) and the next frame redraws the same tick once the window holds the bytes (rule 20).

Same pixels on repeated runs and capture paths. Every capture path and the window use `Game::draw_with` with the same `DrawCtx.tick` and build the same `GameFrame` with the same `VideoFrames` pixel bytes for each `(video, frame)`, and upload those bytes as RGBA8 with the same sampler state. Headless captures on the same build and machine are byte-identical across repeated runs and across `Screenshots`, `clip` and bug reports; the window uses the same bytes and upload path, but its surface format and quality tier can differ (`Reduced` on WebGL2/iOS) and no window readback is tested in VP. No blending between video frames occurs: the frame index in the draw list at tick `t` is the only frame shown, and between ticks the renderer keeps the later tick's frame index, never interpolating frame numbers (rule 10); placement (`center`, `angle`, `scale` through `half`) interpolates by the same rules as `Target` when paired by id, and a video item is drawn with `snap` when the game wants no placement interpolation. `Composer::videos` and `capture::describe_with` name every video item drawn or omitted. Conformance tests 10, 11 and 12 compare RGBA bytes across two headless runs, across capture paths and between worker-cache and sync decode.

Cross-platform identity. Frame identity (which clip is at which frame on which tick, loop counts, end tick, caption cue and audio sample target) is identical on every target by construction: it is integer arithmetic over `ClipMeta`, ticks and recorded events, with no float and no clock. Pixel identity is stronger: for the same `video` crate version and clip, the Theora decode path in `oxideav-theora` uses no floats (all floats in that crate are in its encoder), our YCbCr to RGBA conversion is integer, and the decoder is serial by default, so the same RGBA bytes are expected on every target. The contract promises frame-index identity everywhere and byte-identical pixels for repeated runs and capture paths on the same build and machine (what the gate and conformance tests check); cross-architecture pixel identity is expected but is not yet a gate check, because the remote cross-platform proof currently hashes only the `sim` scenario. A later remote check can decode a fixed frame on macOS and Linux and compare its SHA-256 to promote pixel identity to a checked guarantee; until then the caveat is stated here and in the GUIDE.

## Web decision

The web player self-decodes in wasm with the same `video` crate; it does not hand frames to or from the HTML `<video>` element. No `HtmlVideoElement`, `MediaElement` or media API is added to `web-sys`. Reasons: `<video>` plays on wall time, so frame selection is not a function of the sim tick and a capture at tick `n` cannot ask for frame `n`; it cannot be read back into the renderer reliably (async seek, frame availability, canvas readback timing and tainting rules); it bypasses the audio buses (clip volume, bus volumes and effects would not apply) and the existing captions system; it cannot be driven by recorded `video.*` events or paused/seeked by tick; and support for Ogg Theora is absent in Safari and iOS browsers, so a `<video>` path would not work on every web target anyway. Self-decoding gives one decoder, one timeline and one pixel path for every target, and matches how the wasm player already renders everything else through wgpu on WebGL2.

Fetching. `cargo xtask web` copies each manifest video from `crates/<game>/videos/<path>` into `dist/web/<game>/videos/<path>` as loose files next to the wasm (and `xtask::bundle`'s web target copies them into `dist/web-bundle/<game>/videos/<path>` too), and the player fetches `videos/<file>` relative to the page. The web player has the `audio` feature on, so directed audio and captions work there; `runtime::video` itself compiles without it. The fetch is a bounded window, not a whole-file load: `WebClipBytes` keeps at most `WEB_FETCH_WINDOW` (1 MiB) of the clip in memory, filled in `WEB_FETCH_CHUNK` (256 KiB) pieces from the `Response` body's `ReadableStream` (`web-sys` features `Response`, `Request`, `RequestInit`, `Headers`, `ReadableStream`, `ReadableStreamDefaultReader`, `RequestMode`). Reads inside the window are synchronous; a read past the fetched end returns `VideoError::Pending`. `VideoDecoder::frame` treats `Pending` as resumable: it validates the page it needs against the cursor and saved decoder position before mutating them, and when a `read_at` returns `Pending` it restores both and returns `Pending` unchanged, so the same `frame` call succeeds after the fetch window advances. On wasm `VideoStore::bytes` validates `meta.file` and calls the injected `WebOpener::new(pump)` with `root = None` (no `path_for`, no filesystem root, no `std::fs` call) at page-relative `videos/<file>`; `WebClipBytes::len()` returns `expected_len` (`meta.bytes`, or `Content-Length` once known) so `VideoStore::bytes` compares `len() == meta.bytes` before any fetch, and a fetch that completes with a different length reports `Corrupt` on completion/`read_at`; the player's `WebPump` (`Arc<Mutex<FetchQueue>>`) is polled once per animation frame and its `VideoCache` shares that pump. Opening a clip on the web reads headers only (`read_headers`, no hash and no scan to the end): `VideoDecoder::open` returns `Pending` until the header pages are fetched, then decodes from the same window. The player drives the fetch from the animation loop and requests the next chunk when the decoder approaches the window end. A backward seek past the window start reopens the fetch for that offset (the browser HTTP cache usually serves it), using a `Range` request when the server answers with `Accept-Ranges: bytes` and otherwise reading forward from 0 and discarding earlier chunks; memory stays bounded at one window either way. `MAX_CLIP_BYTES` still caps what is accepted, and a clip larger than the cap is rejected at probe. The web never hashes a whole file before playback: the SHA-256 is guaranteed by asset build and `--check`, and `WebClipBytes` checks the length only; `video::verify_hash` remains available if a page chooses to verify in the background.

Single-thread limitation and bounded-slice decode. This repository's web build has no wasm threads and no `SharedArrayBuffer` (`devtools::web::cargo_args` builds a plain cdylib; the player says the browser is single threaded). Web decode therefore runs on the main thread, in bounded slices: each animation frame the player decodes at most `WEB_DECODE_SLICE_PACKETS` (8) Ogg packets ahead of the tick's target frame and returns to the browser. When the draw needs the target frame and it is not decoded yet, the player decodes forward to exactly that frame synchronously (the target is normally 1 to 2 frames ahead, and the test clip decodes in well under a millisecond per frame), then draws it. If the needed bytes are not fetched yet (`Pending`), the item draws nothing for that tick and the same tick's target frame is drawn on a later animation frame once the window arrives. This is an honest limitation of the first cut: large clips at high resolution can cause main-thread hitches on slow devices because there is no worker. It is recorded in the GUIDE's Known gaps and the sample's notes. A Web Worker is a follow-up, not part of VP: the `video` crate has no global state, `ClipBytes` and the decoders are not bound to the main thread, so a later step can move `WebClipBytes` plus `VideoDecoder` into a worker without changing the timeline, the API or the determinism model. The design keeps the door open without paying for it now.

Determinism and capture on the web. Frame selection is still `ClipMeta::playhead` called with the sim tick and the recorded `video.*` events, so the target frame for a tick is identical to native; `Pending` fetch or a slow decode can only delay showing that frame (showing nothing meanwhile), never substitute a different one. Web playback is not part of the engine's headless capture path: `linterna::screenshot`, `runtime::clip`, F9 bug reports and the agent `capture` all run natively and use the native decoder, so the identical-frame guarantees (rule 9 and conformance tests 10 to 12) are proved natively. `web` host tests cover the window arithmetic, the `Pending` behaviour, the bounded slice and the fact that the target frame comes only from `playhead`; `cargo check --target wasm32-unknown-unknown -p video -p web --features video_demo` must pass (conformance test 19), and the wasm player is compile-checked, not run, by the gate.

## Platform plan and packaging

Video files are large, so they are never embedded with `include_bytes!` in shipped binaries (rule 21). A game's `.ogv` files live as loose files under `crates/<game>/videos/<path>` (plural `videos`; `VideoSpec.path` and `ClipMeta.file` are relative to that videos root), the generated `src/videos.rs` carries only metadata, captions, license and hashes, and each packaging command copies the loose files into the target's media folder. `devtools::assets::video_files(root, game)` returns the manifest's source files `crates/<game>/videos/<path>` in name order; `copy_videos(root, game, dest)` is manifest-driven: for each `videos` entry it copies `root/crates/<game>/videos/<spec.path>` to `<dest>/<spec.path>` (never a glob, creating parents, keeping relative paths), and every platform step calls it with the target's `videos` root. `Play::video_dir`, `Screenshots::video_dir` and `LINTERNA_VIDEO_DIR` all name that `videos` root directly and override the lookup for development and tests.

| Target | Packaged location | Build and copy step | Runtime lookup (`runtime::video::VideoStore`) | Status and tests |
| --- | --- | --- | --- | --- |
| macOS | `dist/mac/<Name>.app/Contents/Resources/videos/<path>` | `xtask::bundle::build_mac` calls `copy_videos(root, game, Contents/Resources/videos)` after creating `Resources`; `bundle_paths` includes the copied files | `current_exe()` -> `Contents/MacOS` -> sibling `Contents/Resources/videos` | Supported; xtask test on the copy helper and path rules (temp-dir unit tests, since neither bundled game has videos). |
| Linux | `<exe dir>/videos/<path>` beside the binary | Manual release packaging for Linux copies the manifest videos next to the executable with `copy_videos(..., <exe dir>/videos)`; there is no engine packaging command for Linux in VP | `current_exe()` parent + `videos/`; also checks `../Resources/videos` for a macOS-style layout | Supported by the same std path code; tested on the host. |
| Windows | `<exe dir>\videos\<path>` beside the binary | None until a Windows host exists; README lists Windows as not supported yet | `current_exe()` parent + `videos/` (the same code as Linux) | Compile-check only; path rules tested through the host-independent logic. Owner decision: when Windows ships, add `xtask bundle --target windows` and copy the same folder. |
| Web | `dist/web/<game>/videos/<path>` and `dist/web-bundle/<game>/videos/<path>`, fetched as `videos/<path>` relative to the page | `cargo xtask web` and `xtask::bundle` call `copy_videos(root, game, dist/web/<game>/videos)` (and the bundle's own `videos`) and list the files in the output | Page-relative fetch through `WebClipBytes` from the `videos/` root (bounded window, rule 20) | Self-decode; host tests for the window and compile check; not run by the gate. |
| iOS | `<Name>.app/videos/<path>` (main bundle resources) | `devtools::ios::build` calls `copy_videos(root, game, dist/ios/<target>/<Name>.app/videos)`; `devtools::ios_xcode`'s `build-rust.sh` calls the same manifest copy into `$TARGET_BUILD_DIR/$CONTENTS_FOLDER_PATH/videos` so the Xcode Run Script phase packages them, and `project.yml` stays source-free | `<exe dir>/videos` (the executable is at the bundle's root); development `Play::video_dir` still wins | Supported; generator tests in xtask, `cargo check --target aarch64-apple-ios` compile check; not run on a device by the gate. |
| Android | `app/src/main/assets/videos/<path>` inside the APK | `devtools::android_gradle::write_project` (and `devtools::android`) calls `copy_videos(root, game, app/src/main/assets/videos)` on every project write and adds `app/src/main/assets/videos/` to the generated `.gitignore`; AGP's default assets source set packages it | `android_native::assets::copy_asset("videos/<path>", dest)` streams the APK asset into `filesDir/videos/<path>` on first open (or when the recorded SHA-256 marker differs), then `FileBytes` reads it | Supported; generator tests in xtask, `cargo check --target aarch64-linux-android` compile check; not run on a device by the gate. |

Android reads from app data rather than straight from the APK because `AssetInputStream` has no cheap seek and the decoder seeks to keyframes; the one-time copy is bounded (64 KiB chunks, no whole-file buffer), idempotent and keyed by the clip's SHA-256. Packaging coverage is honest: `xtask::bundle::Game` stays `Pong | Lantern` (neither has videos), so no gate test builds a video-bearing macOS, iOS or Android app; the copy helpers, generator outputs and `bundle_paths` are tested with temporary video-bearing fixtures, the sample runs with `cargo run -p samples --bin video_demo`, and the web demo is built with `cargo xtask web video_demo` (wired in VP-35 via the `video_demo` feature and `xtask::web::GAMES`/`web::GAMES`); Linux and Windows have no packaging commands in VP. iOS bundle resources are read-only and seekable through `FileBytes`, so no copy is needed there. On macOS the existing `runtime::platform::data_dir` (Application Support) is writable storage for saves and is not where read-only bundle media lives; the new lookup walks from `current_exe` instead. `docs/ios.md` and `docs/android.md` gain a short packaging paragraph in their steps.

## Asset pipeline and test clip

`crates/<game>/assets.json` gains an optional `videos` map (`#[serde(default)]`, so existing manifests and every existing `assets.json` test keep working, and `deny_unknown_fields` still rejects typos); `images` stays required, so a video-only game writes `"images": {}`. Videos are stored in a `BTreeMap`, so their order, `VideoId` and the generated constants are always name order:

```json
{
  "images": {},
  "videos": {
    "intro": {
      "path": "intro.ogv",
      "bus": "music",
      "volume": 255,
      "captions": "intro.json",
      "license": "CC0-1.0",
      "attribution": "Linterna test clip, generated by crates/video/examples/make_test_clip.rs"
    }
  }
}
```

`VideoSpec` rules: the name is a lowercase identifier other than `videos` (reserved because the generated static is `VIDEOS`), becomes a `VideoId` constant in `src/videos.rs` (uppercase name), and its `VideoId` is its index in name order; `path` is relative to the game's videos root `crates/<game>/videos`, is relative (no leading `/`, no `..`), ends in `.ogv` and exists at `crates/<game>/videos/<path>`; `bus` is `"music"` (default) or `"sfx"`; `volume` is 0 to 255 (default 255); `license` is a non-empty string; `attribution` defaults to empty; `captions` is an optional sidecar path with the same relative/no-`..`/no-leading-`/` rules and a `.json` extension, relative to the same videos root; two names may not point at the same path. The sidecar is `{ "cues": [ { "from_frame": 0, "to_frame": 24, "text": "..." } ] }`, where `from_frame`/`to_frame` are inclusive-exclusive display frame numbers; `from`/`to` decimal seconds (strings or JSON numbers read as exact decimal text, never through `f64`) are accepted instead and converted at asset build time to `floor(seconds * fps_num / fps_den)` frames using integer math. Cues are sorted by `from_frame`, must have `from_frame < to_frame <= frames`, at most `MAX_CAPTION_CUES`, and `text` at most `MAX_CAPTION_BYTES` bytes.

`cargo xtask assets <game>` (in `crates/devtools/src/assets.rs`) probes every video in the manifest with `video::probe` (streaming, no decode), checks the caps, converts caption seconds to frames, and writes `<game>/src/videos.rs` (checked in like `src/sprites.rs`), in name order:

```rust
// Generated by `cargo xtask assets samples`. Do not edit.
use linterna::prelude::*;

pub const INTRO: VideoId = VideoId(0);
pub static VIDEOS: VideoSet = VideoSet::new(&[ClipMeta {
    id: INTRO,
    name: "intro",
    file: "intro.ogv",
    width: 320,
    height: 180,
    fps_num: 24,
    fps_den: 1,
    frames: 48,
    audio_rate: 48000,
    audio_channels: 2,
    audio_frames: 96000,
    bus: VideoBus::Music,
    volume: 255,
    captions: &[CaptionCue { from: 0, to: 48, text: "Original test clip, no dialogue." }],
    license: "CC0-1.0",
    attribution: "Linterna test clip",
    sha256: "<64 lowercase hex>",
    bytes: 36644,
}]);
```

The generator checks that each `ClipMeta.id` equals its index (`VideoId(0)` is the first entry and so on) and rejects the name `videos`; `VideoSet::get` re-checks `id == index` at runtime. `audio_frames` comes from the Vorbis last granule (96000 for the 2 s test clip, 0 for a silent clip). `bytes` above is illustrative; the real number comes from the committed clip.

The generated file imports through the facade (`linterna::prelude::*`) for games, or `game::video::*` for engine crates, following the existing `uses_facade` rule; it contains no `.ogv` bytes and no `include_bytes!` of a video. `cargo xtask assets --check` (the existing `check_game` path) fails when a `.ogv` hash differs from the committed `src/videos.rs`, when `src/videos.rs` is missing, stale or not generated from the current manifest and cues, when a caption sidecar is invalid, or when a manifest has an invalid `videos` entry. A new `xtask` test checks the probe, generated file, `--check` staleness and hash mismatch using unique temporary directories (`AtomicU32` counter plus `process::id()`), never the repository's real files. The existing `every_committed_pack_matches_its_inputs` test keeps passing because `videos` defaults to empty; the samples commit adds its `src/videos.rs` and `assets.json` entry together.

Test clip. `crates/samples/videos/intro.ogv` is an original, synthetic 2 s clip: 24 fps, 320x180, 48 display frames, Theora 4:2:0 8-bit video plus 48 kHz stereo Vorbis. The picture has fixed colour bars and a frame counter drawn as a bright moving block plus binary bars whose position and pattern encode the frame number, so frame identity is checkable by pixels; the audio has an 880 Hz beep over the first 0.25 s of each second and silence between, so audio timing is checkable by sample ranges. It is generated deterministically by `crates/video/examples/make_test_clip.rs` (the generator lives in the example, not in the library, because it uses the dev-dependency `vorbis-enc`). The example writes the file (`cargo run -p video --example make_test_clip -- crates/samples/videos/intro.ogv`) and checks it (`cargo run -p video --example make_test_clip -- --check`, regenerating in memory and comparing the SHA-256 with the committed clip), using `oxideav-theora`'s MIT encoder, `vorbis-enc` and the `ogg` writer; no ffmpeg or libtheora is needed to build it. It is licensed CC0-1.0 (original synthetic work, no third-party imagery or audio), with the generator command, tool and crate versions and SHA-256 recorded in `crates/samples/videos/README.md`, a `CaptionCue` sidecar `crates/samples/videos/intro.json` for the sample, and a line in the root `README.md` license section beside the bundled font. It is validated at authoring time with ffmpeg 8.0.1's raw YUV output (`ffmpeg -i intro.ogv -f rawvideo -pix_fmt yuv420p -`), from which the tests compute Y-plane hashes with the same algorithm; RGBA goldens and the integer YCbCr conversion vectors (Y/C extremes for 4:2:0, 4:2:2, 4:4:4) come from our decoder, since ffmpeg's swscale output is not our conversion. Those hashes are recorded as constants, so no ffmpeg is needed at test time. The clip lives outside every `tests/` directory (test directories allow only `.json`, `.txt`, `.png`, `.wgsl` or `.csv` data). New test files cannot `include_bytes!` a `.ogv` (the gate's `DATA` list lacks `.ogv`); decoder tests in `crates/video/tests` read the clip at runtime with `std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../samples/videos/intro.ogv"))`, and tests in other crates use their own `CARGO_MANIFEST_DIR`-relative path. They still fail fast on their parent through missing `video::` symbols (`probe`, `VideoDecoder`, `AudioDecoder`, `bench`).

## Audio integration

The clip's sound track enters through the existing audio player and mixer as a directed stream: a bounded, seekable stereo PCM ring (`audio::stream::PcmSource`) filled by the video host and drained by a directed voice in `Mixer` (rule 17). `PcmSource` is a FIFO ring with `origin_sample`, `consumed` and `generation` (protocol A): `seek(frame)` clears the buffer, sets `origin_sample = frame`, resets `consumed` and bumps `generation`; `new_at(rate, frames, start)` builds a source that starts at nonzero `start`. `AudioDecoder::fill` compares `generation` with the last value it saw (initially unknown, so the first fill always seeks), re-seeks to `origin_sample()` and drops pending samples when it changes. A loop wrap never bumps `generation` or drops the buffer: when the decoder ends and `source.looping()`, `fill` seeks its own decoder to 0 and keeps pushing seamlessly, so `position()` honestly grows past `frames`. The voice is a normal mixer voice for routing: it goes on the clip's bus (`VideoBus::Music` by default, `VideoBus::Sfx` when the manifest says so), is scaled by the clip's `ClipMeta.volume`, the per-clip `video.volume` command, the bus volume from `BusVolumes` (and the shell's `Game::audio_settings`), the master volume and any bus effect chain, exactly as one-shots, music and streamed sounds are. This is preferred over a separate sidecar audio player because it reuses the bus volumes, effect chains, WebAudio script-processor mixer and `NullBackend` recording that already exist on every target, and it needs no new device or backend; a sidecar player would duplicate bus routing and break volume/effect consistency with the rest of the game.

Lifecycle per tick (the runner applies `VideoTick.audio` after the step, only when the `audio` feature is on): `Start { looping }` creates a `PcmSource::new(rate, meta.audio_frames)` (sample 0; `Play` always anchors frame 0), calls `worker.attach_audio(video, source.clone())` (native; the web player registers it with its pump) and then `AudioPlayer::play_directed(id, source.clone(), PlayParams { bus, volume, pan: 0, looping })`; the worker or web pump fills the ring from `AudioDecoder::fill`. `Pause` calls `pause_directed`; `Resume { sample }` always calls `seek_directed(id, sample)` (which calls `source.seek(sample)`, bumping generation) and then `resume_directed`, where `sample` is the frozen sample the director kept at pause (no drift threshold; the tick-anchored frozen sample wins); `Seek { sample }` calls `seek_directed(id, sample)` where `sample` is `ClipMeta::sample_at_frame(frame, TICK_RATE)` of the seek target; `Resync { sample, running, looping }` (rewind or equal-tick rebuild) stops the voice if any, builds a fresh `PcmSource::new_at(rate, meta.audio_frames, sample)` (or `source.seek(sample)` on the existing one) and attaches/plays it at `sample`, paused when `running` is false; `Loop` calls `set_directed_looping`; `Volume` calls `set_directed_volume(id, f32::from(meta.volume) / 255.0 * f32::from(volume) / 255.0)` (float math, never integer division on `u8`); `Stop` calls `stop_directed` and `worker.detach_audio(video)`. A silent clip (`audio_channels == 0`) skips the audio instructions entirely. The voice id is the clip's `u16` index; there is at most one voice per clip (rule 18) and at most `Mixer::MAX_DIRECTED` (4) at once; a fifth distinct id replaces the oldest directed voice (never silently dropped or mixed into another slot). The ring holds at most `MAX_DIRECTED_FRAMES` (8192) stereo frames, that is `2 * MAX_DIRECTED_FRAMES * 4 = 65,536` bytes per clip, so audio memory is bounded independently of clip length. Directed voices resample the source rate to the mixer's output rate with the same stepping logic as `StreamVoice` (so a 48 kHz clip plays at the right pitch on a 44.1 kHz device), and positions, seeks and frozen samples are kept in source stereo frames. On an underrun the mixer outputs silence for that block, never noise or stale samples; the frame timeline is unaffected because audio is presentation only. Looping is internal to the producer: `PcmSource` is a plain FIFO and `AudioDecoder::fill` re-seeks its decoder to 0 when a loop reaches the end and keeps pushing seamlessly; the director emits no `Seek` per wrap and there is no generation bump, buffer drop or gap.

Backends: `DesktopBackend` (cpal) runs the same `Mixer` on its audio callback and gains directed voices in the mixer block (no allocation or disk IO on the callback; it only pops from the ring); `WebBackend` runs the same `Mixer` through its script processor, so directed streams work in the browser; `NullBackend` records `AudioCommand::Directed { id, cmd }` for all seven methods: `play_directed` records `DirectedCmd::Start { bus, volume, looping }` and the six controls record their variant. `impl AudioBackend for Box<dyn AudioBackend>` forwards both new methods, so `AudioPlayer<Box<dyn AudioBackend>>` (used by the runners and `PlayOptions.audio`) plays directed voices; the default trait methods keep the three existing external `AudioBackend` implementations in the test suite compiling unchanged. `AudioPlayer` records and forwards without touching session state. A headless capture, screenshot, clip or test decodes no audio unless it explicitly drives `AudioDecoder`; nothing in the frame-selection path waits for audio.

## Captions integration

Captions for video use the existing `audio::captions::Captions` state and `runtime::captions::draw_on` drawing (rule 19), behind the runtime's `audio` feature. `runtime::video` itself is unconditional and `VideoDirector` computes `VideoTick.captions` on every target, but the runner only creates a `Captions`, calls `set_video` and draws captions when `feature = "audio"` is on. Without the `audio` feature the game still ticks, draws video frames and receives `Ended`/`Failed` notices, with no audio and no captions; the `linterna` default features and the web build enable `audio`. Each tick the director computes the active lines from every showing clip's `ClipMeta::captions_at(frame)` at that tick's playhead frame, in play order and cue order, skips empty lines and removes duplicates, and returns them as `VideoTick.captions`. After the step the runner calls `Captions::set_video(&tick.captions)` when captions are on (`Play::captions(true)` on desktop/iOS, `web::set_captions(true)` in the browser) and `Captions::set_video(&[])` when they are off. The existing draw path does the rest: the runner copies the frame list and calls `runtime::captions::draw_on` with `captions.lines()`, at layer 125 in screen space at the player's text scale and safe area, so video captions appear in the same place and style as sound captions on every target. No text is localized, as with sound captions.

Merging with sound captions follows the stored order defined on `Captions::set_video`: `shown()` and `lines()` are `[sound captions, oldest first][video lines, in cue order]`. `hear` still adds sound captions during the same tick, replacing a same-text-same-side repeat and inserting the new sound caption at the end of the sound block, before the video block. `set_video` replaces the video block each tick and deduplicates within the video lines only (a video line with the same text as a sound caption still shows; dedupe is within each kind). `MAX_CAPTIONS` (3) applies to both together: while over the limit the oldest sound caption is removed first, then the oldest video line. `advance(ns)` decays only sound captions by their three seconds of wall time; video entries carry `side: None`, the sentinel `left_ns: u64::MAX` skipped by `advance` and a private `video: true` marker, are tick-driven, and hold while the clip is paused on a frame. They disappear when the cue ends, the clip stops, the clip ends or is skipped (the director sends no lines once a clip is stopped or ended), or captions are turned off. `clear()` clears both kinds. A game that draws its own captions can read the same lines from `VideoDirector::after_tick(..).captions` or from `ClipMeta::captions_at(frame)`; it never needs to touch `Captions`.

## Failure behaviour

A bad, missing or hostile video file never panics and never stops the game (rule 14). All parsing and decoding sits behind `VideoError` and a `catch_unwind(AssertUnwindSafe(..))` boundary around the third-party decoder calls (as `audio::sound::catch_decode_panic` does for Vorbis), mapping a panic to `VideoError::Panicked`; both closures and results keep `#![forbid(unsafe_code)]`. The variants and what produces them: `Io` for a read error, `NotFound` for a missing file, `UnknownVideo` for an id neither `VideoSet::get` nor the director knows (id >= `VideoSet::len` or `ClipMeta.id != index`; `VideoCache::get` records it in `VideoFailures`, the director emits `Failed`), `UnsafePath` for a `meta.file` or manifest path that is absolute or contains `..`, `UnsupportedContainer` for a non-Ogg file (Matroska, MP4, PNG, text and so on), `UnsupportedCodec` for Ogg without Theora headers, a Vorbis-only Ogg, or audio outside mono/stereo and 8 to 192 kHz, `Corrupt` for truncated pages, malformed headers, missing setup data, a Theora/Vorbis decode error or a wrong file length, `HashMismatch` when `verify_hash` finds a SHA-256 different from `ClipMeta.sha256`, `LimitExceeded` when any cap in rule 13 is exceeded (headers only; the timeline saturates `u128` to `u32`/`u64` and never returns a `Result`), `Pending` only on the web while fetch bytes are in flight, and `Panicked` for the caught boundary. `VideoStore::path_for` validates `meta.file` (relative, no `..`, no leading `/`) before joining it to any root and returns `None` for an unsafe path; `VideoStore::bytes` turns that into `UnsafePath`, a missing file into `NotFound`, an over-cap length into `LimitExceeded`, and never hashes the whole file synchronously; `verify_hash` is the separate streaming check that returns `HashMismatch`. Caps are checked from the headers before any frame buffer is sized from the file, so a tiny file claiming 100000x100000 or 10^9 frames fails with `LimitExceeded` and allocates nothing large.

Failure producers are split and deduplicated per run. The director emits `VideoNotice::Ended` and, for an unknown clip id in the events, `VideoNotice::Failed { video, error: "unknown video id" }` once for that id in the rebuilt timeline. Decode failures are recorded by `VideoCache` and the worker in the bounded `VideoFailures` queue, one `(video, error)` per clip under a mutex-shared handle (the first error wins; at most 16 distinct clip ids). The runner keeps a `BTreeSet<VideoId>` of reported failures per run and merges both channels (director notices and drained queue entries): the first failure for a video id emits one `VideoNotice::Failed { video, error }` and prints one `video <name>: <error>` line (stderr, or `console.error` on the web); later failures for that id are dropped until the runner resets on session restart/load. A bogus id played and drawn produces exactly one notice/log line, not two. After a clip's first failure `VideoCache::get` returns `None` without retrying until `VideoFailures::clear()` (session restart, config reload or save load). The draw item is simply not drawn: no placeholder texture, no magenta box, no last good frame from a previous run, because a stale or synthetic frame would make captures depend on decode history (rule 14).

Reporting: `Composer::videos` lists every video item in the frame with its slot or `omitted` reason, `capture::describe_with(&list, G::videos(), composer.videos())` turns omissions into `video <name> frame <n>: <reason>` lines, and `Screenshots::described` returns `Some` whenever the plan is non-default or any video item was omitted (even on a default plan). There is no debug-overlay video panel or receive path in VP; the runner's stderr line, `VideoTick.notices`, `Composer::videos` and `described` are the observable channels. Everything else in the game keeps ticking, drawing, playing audio and taking screenshots: `Screenshots::image` still returns `Ok` with the video item absent and the reason in `described`, `linterna::clip` still writes its other frames, and a replay still verifies because video is not in the hash. On the web, `Pending` is not a failure: the item draws nothing for that tick, the fetch continues, and the same tick's target frame is drawn when the bytes arrive; only a real `VideoError` becomes one queue entry. Asset-time failures (bad manifest entry, unreadable or oversized clip, bad caption sidecar) fail `cargo xtask assets` with the clip name and reason, never writing a partial `src/videos.rs`.

## Performance and bench

Off the main thread. On native targets (macOS, Linux, Windows, iOS, Android) decoding runs on `std::thread` workers owned by `runtime::video::VideoWorker`: one worker per active clip, at most `MAX_ACTIVE_CLIPS` (2), with no new threading crate. The worker has its own `VideoStore` and `VideoDecoder` and shares only the `VideoCache` (for finished frames) and the `VideoFailures` handle with the main thread; the cache in turn owns its own `VideoStore` and sync decoder. Each worker receives `(video, frame)` requests, decodes forward from the last frame it produced, and inserts finished RGBA frames into the shared cache's `FRAME_CACHE` slots; for a clip with audio it also fills that clip's `PcmSource` from `AudioDecoder` in the same thread. The runner requests the current tick's frame plus up to `FRAME_CACHE - 1` upcoming distinct frames per clip (the request window is `FRAME_CACHE` frames). The main thread only requests frames, uploads ready RGBA bytes to the renderer's video textures when a slot's `VideoKey` changes, and draws. A frame that is not ready when the draw needs it is decoded synchronously on the main thread through the cache's own `VideoDecoder` (rule 11), never by waiting on the worker, so slow decode can cost time but never changes which frame shows (rule 16). The web player runs the same decoder on the main thread in bounded slices (rule 20).

Streaming and bounded memory. Nothing loads a whole clip: `FileBytes` reads with seek and read through a `READ_BUFFER` (64 KiB) buffer in `BytesCursor`, the Ogg page reader asks for page headers and bodies on demand (one transient page body of at most `MAX_OGG_PAGE_BYTES` = 27 + 255 + 255 * 255 = 65,307 bytes per reader), probing hashes the file in 64 KiB chunks, and seeking scans Ogg granules for the nearest keyframe before `FrameDecoder` decodes forward. The decoder reuses one RGBA `Vec<u8>` and the cache reuses its slots, so steady-state playback allocates no per-frame buffers; `SpriteRenderer` uploads only when a slot's `VideoKey` changes. Bounded memory: each active clip holds at most `FRAME_CACHE` + 1 = 4 RGBA frames (three cache slots plus the one transient decoder output, 4 * 1920 * 1080 * 4 = 33,177,600 bytes at 1080p) and one audio ring (`2 * MAX_DIRECTED_FRAMES * 4 = 65,536` bytes); each decoder holds at most 3 Theora reference pictures (4:4:4 worst case 3 * 1920 * 1080 * 3 = 18,662,400 bytes; 4:2:0 9,331,200 bytes) and a `READ_BUFFER` plus an Ogg page buffer (`READ_BUFFER + MAX_OGG_PAGE_BYTES`). Ownership of decoders: `VideoWorker` owns one decoder per active clip (at most two), each with its own `VideoStore`; `VideoCache` owns at most one main-thread fallback decoder in total, opened only on a cache miss and replaced when a different clip misses. On top of the per-clip bound the renderer holds `MAX_VIDEO_TEXTURES` (4) RGBA texture slots at the frame size (4 * 1920 * 1080 * 4 = 33,177,600 bytes) shared by all clips, and the web target holds one 1 MiB fetch window per open clip. Totals at the caps: with two active clips, 9 RGBA frames (six cache slots plus three transient decoder outputs: two workers and one fallback, 9 * 8,294,400 = 74,649,600 bytes), three decoder reference sets (two worker plus one fallback, 55,987,200 bytes at 4:4:4 or 27,993,600 at 4:2:0), three read buffers plus three Ogg page buffers (392,529 bytes), two 64 KiB audio rings (131,072 bytes), two pending-packet buffers (about 131,072 bytes) and the four GPU texture slots (33,177,600 bytes) give about 164 MB (156 MiB) for 4:4:4 and about 136 MB (130 MiB) for 4:2:0. A single 1280x720 4:2:0 clip at steady state (one worker decoder, no miss) holds 4 RGBA frames (three cache slots plus its output, 14,745,600), three reference pictures (4,147,200), one read/page pair (130,843), its audio ring (65,536) and one pending packet (65,536): about 19.15 MB (18.3 MiB), and the 320x180 test clip under 2 MiB. 4:2:2 lies between 4:2:0 and 4:4:4 and is budgeted by the 4:4:4 worst case. These bounds are independent of clip length. No `Vec` is sized from an untrusted header before the caps are checked (rule 13).

Headless bench. `video::bench::run(&clip)` in the `video` crate runs without a window or GPU on the committed test clip and returns `BenchReport { counts, sections }`, in the style of `physics::stream::bench`: deterministic counts plus wall times per section (probe, sequential decode of all 48 frames, seeks, audio decode into a bounded `PcmSource`). `BenchCounts` holds exact operation counts (`frames_decoded`, `packets_decoded`, `pages_read`, `seek_keyframes`, `seek_decodes`, `audio_packets`, `audio_frames_pushed`) and peak bytes (`peak_rgba_bytes`, `peak_compressed_bytes`, `peak_audio_bytes`); `BUDGETS` freezes the counts, which the test compares for equality, and the peak-byte bounds, which the test compares with `<=` (the same struct, different comparisons). For the test clip: `peak_compressed_bytes <= READ_BUFFER + MAX_OGG_PAGE_BYTES = 130,843`, `peak_rgba_bytes <= (FRAME_CACHE + 1) * 320 * 180 * 4 = 921,600`, `peak_audio_bytes <= 2 * MAX_DIRECTED_FRAMES * 4 = 65,536` (the ring's f32 bytes). `crates/video/tests/bench.rs` checks them with the wall times printed, never asserted. The bench step's LOG entry records the first measured counts and wall times and sets `BUDGETS` from them; a later change that decodes more packets, reads more pages or holds more bytes updates the frozen numbers in its own commit with the reason. `cargo run -p video --example bench` prints the same report for a local run; there is no `xtask` command for it.

## Fixed rules

1. Format: only Ogg Theora video with optional Ogg Vorbis audio is accepted (`.ogv`); a silent Theora-only Ogg is valid, a Vorbis-only Ogg is `UnsupportedCodec`, and every other container or codec is refused with a typed error. H.264, HEVC, VP9, AV1, Opus and WebM/Matroska are out of scope for VP.
2. Video is presentation only: no clip, frame, playhead, caption or volume enters `Game::State`, the state hash, replay hashes, saves, netplay or rollback; drawing or playing video cannot change a hash; `Game::videos` is never read by `Session`, `HashState`, `game::replay::verify` or save code.
3. Ticks: the timeline tick is the state tick (`Session::tick_index`, `GameFrame.tick`, `DrawCtx.tick`); events emitted during the step from tick `k` apply at `s = k + 1`; `Play` at `s` shows frame 0 in the draw of tick `s`; `DrawCtx.tick` is 0 before any step.
4. Frame selection is the integer formulas of the Determinism model (`frame_at`, `ticks_at_frame`, `ticks`, `playhead`, `audio_frame_at`, `sample_at_frame`, `captions_at`), computed in `u128` (or overflow-checked `u64`) and saturated to `u32`, with no float and no wall clock; `tick_rate = 0` is treated as `r = 1` everywhere; every path (game draw, director, cache, worker, captures, web) uses the same `ClipMeta` methods.
5. Command semantics: `Play` resets the anchor to frame 0, sample 0, loops 0, volume 255 and the given `looping`; `Pause` freezes both frame and audio sample at the pause tick; `Resume` anchors the frozen frame and frozen sample at the resume tick; `Seek` clamps to `frames - 1`, anchors at the seek tick and `sample_at_frame(frame)`, keeps the running or paused state, and on a stopped or unknown clip creates a paused playhead (`running = false`, `looping = false`) that `Resume` starts; `Stop` clears the playhead; on an active playhead `Volume` scales the clip gain 0 to 255 until the next `Play` (which resets it to 255), and `Volume` before any `Play` or `Seek` is ignored; `Pause`, `Resume` and `Stop` before any `Play` or `Seek` are ignored.
6. Recorded commands: `TickCtx::video(VideoCmd)` emits exactly one of the six reserved events `video.play`, `video.pause`, `video.resume`, `video.stop`, `video.seek`, `video.volume`, with `id` = the clip index and `value` = its argument; `VideoCmd::from_event` is its inverse; events record, replay and verify like any other event; no host or engine path injects a video event into a session or replay.
7. Skip is input: games implement skipping over recorded `Inputs` (a button or `Inputs::ui`) and state, emitting `video.stop` or `video.seek` themselves; the engine adds no skip key, callback or host hook; a skipped run replays and seeks identically.
8. End is computed, not injected: a game learns the end from its recorded start tick and `ClipMeta::ticks(TICK_RATE)` or `Playhead::ended`; the director emits `VideoNotice::Ended` once when the clip newly ends at `s + ticks`, and the runner uses it to stop directed audio and clear captions (with the `audio` feature); there is no debug-overlay video panel in VP; the game never waits for the notice to change state; the last frame shows through `s + ticks - 1` and loops never end.
9. Frame identity and pixels: frame index, loops, end tick, caption cue and audio target are identical on every target; pixels are byte-identical across repeated runs, capture paths and worker/sync decode for the same build and clip; cross-architecture pixel identity is expected because both decode and conversion are integer, but only frame-index identity is contractual across targets until a remote frame-hash check is added.
10. No frame interpolation: the displayed frame is the timeline frame of the draw tick; the renderer never blends two video frames; between ticks the later tick's frame index is used; only placement (`center`, `angle`, `half`) interpolates like `Target`, and `snap` suppresses that.
11. Sync fallback: any capture, clip, bug report, test, window cache miss or web target-frame miss decodes synchronously to exactly the tick's frame through the cache's own decoder (never by waiting on the worker; the worker has a separate decoder); it never picks a nearest or time-based frame, and returns `None` plus draws nothing on failure or `Pending`. Frames at or past `frames` return `None` and draw nothing (no out-of-range frame reaches the decoder).
12. Streaming: probe, demux and decode read `ClipBytes` in `READ_BUFFER` chunks and never load a whole file; seeks scan Ogg granules for the keyframe at or before the target and decode forward; a clip of any accepted length uses the same bounded buffers.
13. Caps: `MAX_CLIP_BYTES` 256 MiB, `MAX_WIDTH` 1920, `MAX_HEIGHT` 1080, `MAX_PIXELS` 2,073,600, `MAX_VIDEO_FRAMES` 216,000, `width >= 1`, `height >= 1`, `frames >= 1`, `1 <= fps_den <= 1_000_000` and `fps_den <= fps_num <= 240 * fps_den` (so the rate is between 1 and 240 fps and both terms are bounded), audio rate 8 to 192 kHz and channels 1 or 2, captions at most 512 cues of 200 bytes, `MAX_OPEN_CLIPS` 4, `FRAME_CACHE` 3, `MAX_ACTIVE_CLIPS` 2, `MAX_VIDEO_TEXTURES` 4, `MAX_OGG_PAGE_BYTES` 65,307, `MAX_DIRECTED_FRAMES` 8192 (defined in `audio::stream`, re-exported by `video`); exceeding any cap is `LimitExceeded` before any allocation sized from the file, and the caps are rechecked at decoder open. Timeline arithmetic uses `u128` intermediates, so extreme accepted `fps_den` and `frames` cannot overflow.
14. Failure: every failure is a typed `VideoError`; third-party decoder calls sit behind `catch_unwind` mapped to `Panicked`; no panic escapes decode. The director reports unknown ids once in the rebuilt timeline; decode failures go to the bounded `VideoFailures` queue (first error per clip) and are drained by the runner into `VideoNotice::Failed` and one log line; after the first failure a clip returns `None` without retrying until the queue is cleared, draws nothing, and never stops the game, captures or replays. `Screenshots::described` returns `Some` when any video was omitted; there is no debug-overlay video panel in VP.
15. Memory: per active clip at most `FRAME_CACHE + 1` (4) RGBA frames (3 shared cache slots plus one transient decoder output), a worker decoder per active clip and at most one main-thread fallback decoder in total (each at most 3 reference pictures, budgeted at 4:4:4 worst case), one 64 KiB read buffer and one Ogg page per decoder, one 64 KiB audio ring and a pending-packet buffer of at most one Vorbis packet (about 64 KiB) per active clip; plus `MAX_VIDEO_TEXTURES` (4) RGBA texture slots reset per frame in draw order. At the caps with two active clips: 9 RGBA frames (six cache slots plus three transient outputs), three reference sets, read/page buffers, two audio rings and four GPU slots give 4:4:4 worst case about 164 MB (156 MiB) and 4:2:0 about 136 MB (130 MiB); a single 1280x720 4:2:0 clip at steady state holds 19,089,179 bytes (18.2 MiB). Buffers are reused; the headless bench's frozen peak-byte budgets and operation counts must hold.
16. Off the main thread: native decode, seek and audio fill run on `VideoWorker`'s `std::thread` worker(s), at most two active workers; the worker has its own store and decoder and shares the `VideoCache` slots, `VideoFailures` and attached `PcmSource`s with the main thread; it prepares requested `(video, frame)` pairs (current tick plus up to `FRAME_CACHE - 1` upcoming distinct frames per clip), never chooses a frame, and while a source is attached polls with `recv_timeout(5 ms)` to refill it whenever it has free space; the main thread requests, attaches/detaches audio, uploads, draws, and on a miss decodes synchronously with the cache's own decoder (rule 11); the web is the documented single-thread exception of rule 20.
17. Audio: the sound track is a directed stream from a bounded `PcmSource` through the existing `Mixer`, on the clip's `VideoBus` (Music default, Sfx optional), scaled by clip volume, `video.volume` (computed in `f32`), bus volumes and master volume, and processed by the bus effect chain; positions come from `audio_frame_at` on the tick clock, pause freezes the sample, resume and seek anchor `sample_at_frame` or the frozen sample, `PcmSource` is a FIFO ring with `origin_sample`/`consumed`/`generation` and `AudioDecoder::fill` loops silently by re-seeking its decoder to 0 at `ClipMeta.audio_frames` with no generation bump, buffer drop or per-wrap director seek; the director wraps/clamps the sample target against `ClipMeta.audio_frames`; the directed voice resamples to the mixer's output rate; `Box<dyn AudioBackend>` forwards both methods and `NullBackend` records `DirectedCmd::Start` for play; audio is presentation only and never blocks or influences frame selection. Audio and captions apply only when the runtime's `audio` feature is on; without it frames and notices still work.
18. One playhead per clip id: the director keeps at most one playhead and one directed audio voice per `VideoId`; a second `Play` restarts that clip (frame 0, loops 0, volume 255) instead of creating another; an in-world copy and a full-screen draw of the same clip id show frames of the same playhead; playing two different clips at once is allowed, and clips past `MAX_ACTIVE_CLIPS` (2) are also allowed but draw through the sync fallback uncached while the memory bound and `MAX_VIDEO_TEXTURES` still hold; at most `Mixer::MAX_DIRECTED` (4) directed voices exist.
19. Captions: cues are clip display-frame ranges `[from, to)` fed each tick through `Captions::set_video` when the runtime's `audio` feature is on (the director still computes `VideoTick.captions` without it), shown through the existing `runtime::captions::draw_on`; stored order is `[sound captions oldest first by arrival][video lines in cue order]`, `hear` inserts sound captions before the video block, both kinds deduplicate within their own kind (`set_video` within video lines, `hear` within sound captions), `MAX_CAPTIONS` 3 is shared with the oldest sound dropped first then the oldest video, video entries have `side: None` and the sentinel `left_ns: u64::MAX` skipped by `advance` so they never decay with wall time; cleared when off, stopped or ended; no localization or styling changes.
20. Web: decode in wasm with the `video` crate, no HTML `<video>` element or media API; fetch `<file>` from `videos/` into a bounded `WEB_FETCH_WINDOW` (1 MiB) window in `WEB_FETCH_CHUNK` pieces with `Pending` for unfetched ranges; single-threaded bounded-slice decode (`WEB_DECODE_SLICE_PACKETS` 8 per animation frame) with a synchronous target-frame decode; frame selection is still the tick playhead; `Pending` shows nothing for that tick, never another frame; captures and determinism proofs are native.
21. Packaging: `.ogv` files are loose, never embedded in shipped binaries; `src/videos.rs` holds metadata only; source files live at `crates/<game>/videos/<path>` and `copy_videos` copies `crates/<game>/videos/<spec.path>` to `<dest>/<spec.path>` for each media root (macOS `Contents/Resources/videos`, Linux/Windows beside the executable, web `dist/web/<game>/videos` and the web bundle, iOS app bundle `videos`, Android APK assets at `assets/videos` copied to app data); `VideoStore` roots are that `videos` folder: explicit `video_dir`/`Screenshots::video_dir` first, then `LINTERNA_VIDEO_DIR`, the packaged folder, then development `videos/` under the current folder.
22. Asset pipeline: `assets.json` `videos` entries live in a `BTreeMap` (name order; `VideoId` is the index and `ClipMeta.id == index`; name `videos` reserved) and are validated (`path` and `captions` relative to `crates/<game>/videos`, no `..`, no leading `/`, `.ogv`/`.json`, bus, volume, license, attribution, cues); `cargo xtask assets` probes with streaming hash and writes `src/videos.rs` without embedding; `cargo xtask assets --check` fails on any hash, metadata, caption or generated-file mismatch; the committed test clip records generator command, versions, license and SHA-256 in `crates/samples/videos/README.md`.
23. Dependencies and safety: only `oxideav-theora` 0.0.14, `oxideav-core` 0.1.44 (transitive), `ogg` 0.9.2, `lewton` 0.10.2, `thiserror` 2, `js-sys` 0.3 (web typed arrays) and dev-only `vorbis-enc` 0.1.2 are added; all are on `deny.toml`'s allow list; no C toolchain and no GPL/LGPL/MPL code; every Linterna crate stays `#![forbid(unsafe_code)]` and no unsafe is added outside `ios_native` and `android_native`.
24. Compatibility, softened: the new hooks are additive or defaulted, so existing games, tests and backends compile unchanged except code that builds a full struct literal of `PlayOptions` (no `Default`; none in tests) or edits `devtools::assets::Manifest` (none in tests). `DrawCtx` and `GameFrame` literals in tests use struct update syntax (`crates/runtime/tests/progress_draw.rs:111` `DrawCtx { record, ..DrawCtx::plain() }`; `crates/render/tests/list_targets_draw_their_own_lists.rs:74` `GameFrame { prev_plan, alpha, ..GameFrame::still(..) }`), so adding `DrawCtx.tick` and `GameFrame.videos` does not break them; the full literals that do change are all source (`runtime/src/game_runner.rs` two `DrawCtx`, `runtime/src/plans.rs` one `GameFrame`, `runtime/src/screenshot.rs` `capture_ctx`, `web/src/player.rs` one `DrawCtx`, `app/src/game_cmd.rs` and `linterna/src/lib.rs` `PlayOptions`) and are updated in VP-19, VP-20, VP-27 and VP-28 (including `crates/app/src/game_cmd.rs` in VP-27 and `crates/linterna/src/lib.rs` in VP-28); `GameFrame::still` and `Screenshots::image` keep their signatures; no protected test edit is expected. Windows is compile-check only until the owner decides its host and packaging.

## Steps and landing order

One commit per step on `step/VP-video-playback`, each with tests written first and seen to fail on its parent (compile error with an error code or an assertion failure, never a hang), and a `docs/LOG.md` entry with Plan, first failing test, Results and `Gate flags:`. Gate prompts are the reviewer's; the flags below are what each step needs. VP-1 (dependency approvals) must land in `develop` before any step that depends on `oxideav-theora`, `oxideav-core`, `ogg` or `js-sys` passes the remote gate, because the judge is the develop tip and a branch cannot approve itself; VP-0, VP-2, VP-3 and VP-4 can land before or after it; VP-5 onward need the approvals in develop. Borderline steps and their named fallback splits if a diff exceeds 300 non-test engine lines (each split is a new commit with a new test file, never an edit to a previous step's test): VP-6 Ogg page demux vs header parsing; VP-7 granule scan vs streaming hash; VP-20 frame batching vs exhaustive match sites; VP-21 `describe_with` vs Composer slots; VP-23 cache vs capture wiring; VP-26 frame worker vs audio refill; VP-29 schema validation vs probe call; VP-32 window vs pump. No step uses `--allow-large-step` unless its LOG records one of these splits being impossible. New test files follow the gate rules: no `#[cfg]`, `#[ignore]`, `macro_rules!`, rename imports or `use super::<test module>`, helpers in the same file or a non-test module, temp paths built from a static `AtomicU32` counter and `process::id()`, and new files listed as sorted `#[path = "../X.rs"]` / `mod X;` pairs in any existing `tests/suite/main.rs` (added pairs for new files need no override; edited harness lines do).

| Step | Commit subject | What it does | Tests and LOG | Gate flags |
| --- | --- | --- | --- | --- |
| VP-0 | `[VP-0] Video playback contract` | This document, in `docs/superpowers/specs/2026-12-20-video-playback-contract.md` | Docs only; LOG entry with the contract path | `--no-test-reason "docs only: VP video playback contract"` |
| VP-1 | `[VP-1] Approve the video codec crates` | Add `oxideav-theora`, `oxideav-core`, `ogg` and `js-sys` to `APPROVED` in `xtask/src/gate/checks/static_checks.rs`; add `xtask/tests/gate_approves_video.rs`; land first in develop | New test `gate_approves_video.rs` (new harness entry): `unapproved_dependencies` accepts normal and dev deps on the four crates; fails on parent | `--allow-protected-edits xtask/src/gate/checks/static_checks.rs` only if `docs/BASELINE.md` has frozen `xtask/` by then (absent at 0cd71353, so usually none) |
| VP-2 | `[VP-2] Add the video crate foundation` | New `crates/video` (`#![forbid(unsafe_code)]`, `[lints] workspace = true`, no protected manifest keys, path dep `audio`): `VideoError` (including `UnsafePath`, `HashMismatch`), caps (including `MAX_FRAMES` 216_000 and `MAX_OGG_PAGE_BYTES`), in-crate SHA-256 and `sha256_bytes` | `crates/video/tests/bytes_hash.rs`: SHA-256 vectors, streaming hash, cap values, error display; LOG | `--allow-new-member video` |
| VP-3 | `[VP-3] Add clip byte sources` | `ClipBytes: Debug + Send`, `FileBytes`, `BytesCursor` with atomic page reads (bounded `READ_BUFFER` + page buffer; `Pending` leaves cursor and page buffer unchanged) | `crates/video/tests/bytes_cursor.rs`: bounded reads, short reads, atomic page read, `Pending` retry leaves cursor unchanged, `Send` assertion; LOG | None |
| VP-4 | `[VP-4] Add the clip store and hash check` | `ClipStore` (LRU, bounded), `verify_hash` over `ClipBytes` returning `HashMismatch` | `crates/video/tests/clip_store.rs`: LRU eviction, `verify_hash` pass/mismatch; LOG | None |
| VP-5 | `[VP-5] Generate the video test clip` | Example `crates/video/examples/make_test_clip.rs` (generator in the example so it may use dev-dependency `vorbis-enc`; no `video::test_clip` library API; about 200 lines), committed `crates/samples/videos/intro.ogv`, `crates/samples/videos/intro.json`, `crates/samples/videos/README.md` with command, versions, license CC0-1.0 and SHA-256; add `oxideav-theora`, `ogg`, dev `vorbis-enc` to `crates/video/Cargo.toml`; ffmpeg 8.0.1 raw YUV validation hashes recorded | `crates/video/tests/test_clip.rs`: reads the clip at runtime via `concat!(env!("CARGO_MANIFEST_DIR"), "/../samples/videos/intro.ogv")` (never `include_bytes!` of `.ogv`), asserts size <= 128 KiB, OggS magic, SHA-256 equals the README value, README/attribution/license text, caption sidecar bounds; LOG records `cargo run -p video --example make_test_clip -- --check`; no decoder assertion here (VP-8) | None |
| VP-6 | `[VP-6] Demux Ogg and read headers` | Ogg demux over `ogg` 0.9.2, Theora and Vorbis header parsing, `ClipHeaders`, `read_headers` (header pages only, no hash, no end scan; `Pending`-safe), caps checks including `width/height >= 1`, `1 <= fps_den <= 1_000_000`, `fps_den <= fps_num <= 240 * fps_den`, overflow-safe u128 checks (the `frames` cap is checked in VP-7: the header pages carry no frame count) | `crates/video/tests/read_headers.rs` (runtime path read): exact headers of `intro.ogv`; 4:2:0/4:2:2/4:4:4 accepted; rejects Matroska/PNG/text, Vorbis-only Ogg, truncated headers, zero/over-cap dimensions/fps/rate/channels with typed variants; `read_headers` stops after header pages and succeeds on a `ClipBytes` that fails reads past them; LOG | None |
| VP-7 | `[VP-7] Probe clips with hash and audio length` | `probe` (headers + `audio_frames` from the Vorbis last granule + byte length + streaming SHA-256), `ClipProbe`; `probe` never decodes | `crates/video/tests/probe.rs` (runtime path read): metadata of `intro.ogv` including `audio_frames == 96000`, SHA-256, byte length; silent clip has `audio_frames == 0`; caps and bad-container errors in probe form; no hash in `read_headers`; LOG | None |
| VP-8 | `[VP-8] Decode Theora frames` | `VideoDecoder` to plane output with `PlaneFrame`/`ChromaFormat` and `frame_planes`: `open` uses `read_headers` only (no hash, no end scan), packet decode via `oxideav-theora`, granule keyframe seek, duplicate-frame handling, `catch_unwind` boundary, reused buffers, one output frame; `frame` clamps to `frames - 1` for direct callers; a `Pending` page read leaves the cursor unchanged so a same-page retry works | `crates/video/tests/decode.rs` (uses `frame_planes`; Y-plane hashes vs ffmpeg 8.0.1 raw YUV, seek forward/backward, duplicate packet decodes to same display frames, `open` on a reader that fails after headers) and `crates/video/tests/failure_corpus.rs` (video crate: probe/decoder bad files and caps, typed errors, no panic); both read the clip at runtime; LOG | None |
| VP-9 | `[VP-9] Resume a frame after a later Pending page` | `Pending` rollback across pages for `frame_planes`: on a later page of the target returning `Pending`, `VideoDecoder::frame_planes` stores a saved resume target (target frame and nearest keyframe at or before it) and returns `Pending` without committing; the next call re-seeks to that keyframe and replays the bounded GOP (or buffers complete pages for the target) to the exact frame | `crates/video/tests/pending.rs` (runtime path read): a `ClipBytes` double returns `Pending` on a later page, the retried `frame_planes` decodes exactly (and matches sequential decode); no panic; LOG | None |
| VP-10 | `[VP-10] Convert Theora planes to RGBA` | Integer BT.601 limited-range to sRGB conversion for 4:2:0, 4:2:2 and 4:4:4 with chroma replication, alpha 255, `VideoDecoder::frame` wrapping `frame_planes` and writing RGBA8 | `crates/video/tests/ycbcr.rs`: unit vectors at Y/C extremes for each subsampling, 48 RGBA golden hashes of `intro.ogv` via `frame` (wrapping `frame_planes`), consecutive frames differ, out-of-range direct frame clamps to last; LOG | None |
| VP-11 | `[VP-11] Add directed PCM sources and commands` | `audio::stream::PcmSource` (FIFO ring, `origin_sample`, `consumed`, process-wide `AtomicU64` `generation`, `new_at`, `seek` clears/bumps, atomic `push_if`), `DirectedCmd` (including `Start { bus, volume, looping }`, ignored by `control_directed`), `AudioCommand::Directed`, defaulted `play_directed`/`control_directed`, forwarding in `impl AudioBackend for Box<dyn AudioBackend>`, seven `AudioPlayer` methods | `crates/audio/tests/pcm_source.rs` (new harness entry): FIFO push/read/free, `new_at`, unique generations across `new`/`new_at` (replacing a source never repeats the previous generation), seek clears/bumps, `push_if` rejects a stale generation, concurrent seek/push thread test, `position` grows past `frames`, pause/resume/loop/end/underrun, local recording backend behind `AudioPlayer<Box<dyn AudioBackend>>` receives all seven; LOG | None |
| VP-12 | `[VP-12] Mix directed audio through the mixer` | Directed voices in `Mixer` (resampling with `StreamVoice` step logic, bus volumes, bus effects, fifth-voice oldest eviction) | `crates/audio/tests/directed_stream.rs` (new harness entry): Music/Sfx bus volumes and effects, 48 kHz and 44.1 kHz output pitch, pause, seek, `Loop` sets looping on the FIFO source, stop, underrun, fifth voice; LOG | None |
| VP-13 | `[VP-13] Forward directed audio in the backends` | `DesktopBackend`, `WebBackend`, `NullBackend` forwarding (`AudioCommand::Directed` incl. `DirectedCmd::Start` recorded by `play_directed`; `Start` ignored in `control_directed`) | `crates/audio/tests/directed_backends.rs` (new harness entry): `AudioPlayer<Box<dyn AudioBackend>>` with `NullBackend::recording()` records `Directed` for all seven methods, desktop/web forwarding compile and keep existing behavior, existing test backends compile unchanged; LOG | None |
| VP-14 | `[VP-14] Add video caption ingress` | `Captions::set_video`, private `Caption.video` marker, stored order `[sounds][video]`, `hear` inserts before video block, within-kind dedupe, oldest-sound-then-video eviction, `left_ns: u64::MAX` sentinel skipped by `advance` | `crates/audio/tests/video_captions.rs` (new harness entry): `set_video(2)` then `hear(2 sounds)` then `set_video`, stored order, within-kind dedupe (same text across kinds both show), shared `MAX_CAPTIONS`, sentinel persistence, `clear`; LOG | None |
| VP-15 | `[VP-15] Decode Vorbis sound tracks` | `AudioDecoder` over `lewton` low-level headers and packets from the shared demux; `seek -> Result<(), VideoError>`; add `lewton` to `crates/video/Cargo.toml` (the `audio` path dep is already in VP-2) | `crates/video/tests/audio_decode.rs` (runtime path read): 48 kHz stereo, 96,000 frames, reference first samples, beep energy, seek exactness, silent clip gives 0 frames; LOG | None |
| VP-16 | `[VP-16] Loop and fill Vorbis into PCM sources` | `AudioDecoder::fill(&PcmSource)` using the all-or-nothing `push_if(samples, generation)` with a pending remainder `Vec<f32>` (at most one Vorbis packet, about 64 KiB): re-seeks to `origin_sample` on a generation change (including a replaced `new_at` source) and drops old-origin pending samples, keeps unpushed samples across calls when the ring is partially full, retries on the next call, calls `end` at the end, loops seamlessly via `seek(0)` at `audio_frames` with no generation bump/drop | `crates/video/tests/audio_fill.rs` (runtime path read): `fill` never exceeds `MAX_DIRECTED_FRAMES`, filling into a partially full ring across calls loses no samples, pending stays <= one packet, seamless loop boundary (concatenated PCM matches two passes), generation change, replaced-source-at-same-value test, concurrent seek during fill leaves old samples pending then drops them on the next generation, end; LOG | None |
| VP-17 | `[VP-17] Add the headless video bench` | `video::bench::{run, BenchReport, BenchCounts, BUDGETS}`, example `bench`, frozen counts and peak-byte budgets from the first measured run | `crates/video/tests/bench.rs` (runtime path read): count fields equal `BUDGETS`, `peak_*` fields `<=` budgets (`peak_compressed_bytes <= READ_BUFFER + MAX_OGG_PAGE_BYTES = 130,843`), wall times printed; LOG records measured counts and `cargo run -p video --example bench`; LOG | None |
| VP-18 | `[VP-18] Add the game video timeline` | `game::video` types and formulas: `VideoId`, `VideoBus`, `CaptionCue`, `ClipMeta` (including `audio_frames`), `VideoSet` (id == index check, name order), `Playhead`, `MAX_VIDEO_FRAMES` 216_000; add `game` path dep to `crates/video` and `pub use game::video::MAX_VIDEO_FRAMES as MAX_FRAMES;` (VP-2 tests unchanged); timeline methods (`frame_at` raw unfolded, `ticks_at_frame`, `ticks`, `playhead` clamp then wrap, `audio_frame_at` on tick clock, `sample_at_frame`, `captions_at`, `duration_ms`), u128/saturating math, no hooks yet | `game/tests/video_timeline.rs` (new harness entry): formulas at 24 fps and 60/30/120, frame 47 at 118-119, end tick and hold, loop wrap, out-of-range start frame loop and non-loop, tick 60 = 48000, `sample_at_frame(47, 60) == 94400`, `audio_frames == 96000`, tick_rate 0, extreme fps_den/frames no overflow, caption boundaries; LOG | None; determinism row runs because `crates/video` changed (game alone is safe-listed) |
| VP-19 | `[VP-19] Add video commands to the game hooks` | `VideoCmd` and `VIDEO_EVENT_KINDS` (kind order matches variant order), `event`/`from_event` ranges using `MAX_VIDEO_FRAMES`, `Game::videos()` default, `TickCtx::video`, `DrawCtx.tick`; fill `tick` in runner `DrawCtx` literals (two), web player literal, and `runtime/src/screenshot.rs` `capture_ctx` from `session.tick_index()` | `game/tests/video_commands.rs` (new harness entry): all six commands encode/decode round trip, bad values rejected (id > u16, frame >= MAX_VIDEO_FRAMES, looping != 0/1, volume > 255, non-zero valueless), recorded in `Session::events` and `GameReplay`, `replay::verify` passes, `DrawCtx.tick == Session::tick_index`, hash unchanged; LOG | None; determinism row runs because `crates/runtime` and `crates/web` changed |
| VP-20 | `[VP-20] Draw video items in the renderer` | `render::video::{FrameRgba, VideoKey, VideoFrames: Debug, MAX_VIDEO_TEXTURES}`, `GameFrame.videos` and `with_videos`, `Pipe::Video(VideoKey)`, `frame.rs::push_video` and `Pipe::Video` batching, `DrawItem::Video` and exhaustive matches in `render`, `game`, `ui`, `app`, and the `GameFrame` literal update in `runtime/src/plans.rs` (`Plans::frame` leaves `videos: None`; no provider exists yet and attaching it is `GameFrame::with_videos` at the VP-23/27/34 call sites) | `render/tests/video_items.rs` (new harness entry): frame builds `Pipe::Video(VideoKey)` per item; same clip two different frames batches two keys; unchanged key not re-batched; `is_legacy` false; `None` provider draws nothing; `DrawItem::Video` with `frame >= frames` omitted; no GPU needed; LOG | None; determinism row runs because `crates/runtime` and `crates/ui` changed |
| VP-21 | `[VP-21] Describe and upload video frames` | `Composer::videos`/`VideoDraw` (current list draw order), `capture::describe_with` (unknown id named `<unknown #id>`), `Composer` per-frame reset 4-slot table (slot n = nth distinct `VideoKey`; fifth key omitted; later frame fresh), `SpriteRenderer::set_video_textures`, upload when `(slot, key)` differs | `render/tests/video_textures.rs` (new harness entry): slot assignment same clip two frames, fifth key omitted in one frame and a fifth key in a later frame draws normally, unchanged `(slot, key)` not re-uploaded, `describe_with` names omissions and unknown ids; GPU test where available, pure slot-table assertions otherwise; LOG | None |
| VP-22 | `[VP-22] Resolve video bytes and record failures` | `runtime::video::{VideoStore, BytesOpener, FileOpener, VideoFailures, VideoFailuresHandle}`, `with_opener`/`set_opener` (default `FileOpener`), `path_for` validation, `bytes` (native resolves roots then opener; wasm validates `meta.file` and calls the opener with `root = None`, no `std::fs`; both compare `len() == meta.bytes` -> `Corrupt`; `UnsafePath`/`NotFound`/`LimitExceeded`/`Io`), `verify_hash` wrapper (`HashMismatch`), `UnknownVideo` queued once for an id with no set entry, `VideoFailures` dedupe/cap 16/`clear` | `runtime/tests/video_store.rs`: root order explicit > env > packaged > dev, `UnsafePath`, `NotFound`, `Corrupt` on wrong length, `verify_hash` `HashMismatch`, injectable test opener receives `expected_len` and `root`, `VideoFailures` first-error-wins and clear; LOG | None; determinism row runs |
| VP-23 | `[VP-23] Cache video frames and capture them` | `runtime::video::VideoCache` (Clone, `Send + Sync` assertion, shared `FRAME_CACHE` slots, `insert` evicts the LRU other-clip bucket when full, one fallback decoder max, Debug/`VideoFrames` impl with `error`), clips past `MAX_ACTIVE_CLIPS` draw uncached via fallback, `Screenshots::video_dir`, cache lifetime keyed by `G::videos()` and reset on folder change, attach `VideoCache` via `GameFrame::with_videos` in `Screenshots`/`Capturer` captures, `Screenshots::described` `Some` on omission | `runtime/tests/video_capture_identical.rs` (Screenshots/Capturer only: ticks 40 and 41 identical beat frame 16, tick 43 differs; warmed/evicted cache identical; `described` no error), `runtime/tests/video_failure.rs` (cache failure once then `None`, UnknownVideo, frame >= frames omission without `VideoFailures` push, third clip fallback uncached, third-clip LRU bucket eviction, `Send + Sync` compile assertion, `described` Some on default plan, game keeps drawing); `CARGO_MANIFEST_DIR/../samples/videos` paths; LOG | None; determinism row runs |
| VP-24 | `[VP-24] Drive video anchors and commands` | `runtime::video::VideoDirector` core: `VideoNotice`/`VideoAudio`/`VideoTick` derives (`Clone, Debug, PartialEq, Eq`), anchors `(start_tick, start_frame, start_sample, loops)`, `ended_reported` flag, `Play`/`Pause`/`Resume`/`Seek`/`Stop`/`Volume`, `Seek` before `Play`, `Ended` pre-event on transition tick `E` with `Stop` suppression and `ended_reported` preventing `E + 1`, audio plan (`Start`, `Pause`, `Resume { sample }`, `Seek { sample }`, `Loop`, `Volume`, `Stop`), caption lines deduped across clips/cues | `runtime/tests/video_director_core.rs`: tick-by-tick playheads equal `ClipMeta::playhead`; pause freezes frame and sample, resume anchors both and emits unconditional `Resume { sample }`, seek anchors `sample_at_frame`; `Seek` then `Resume` starts; `Ended` emitted at `E` only, not `E + 1` (two ticks tested), `Play` restart at end still emits `Ended`, `Stop` at exact end suppresses it; loop no end and no per-wrap seek; audio wraps/clamps against `audio_frames`; captions dedupe; LOG | None; determinism row runs |
| VP-25 | `[VP-25] Rewind and notify in the director` | Event log (unbounded `O(video commands)`, same order as Session events), truncate/rebuild on `tick <= last_tick`, equal-tick idempotence, trailing `Resync` replacing active voices, unknown-id `Failed` once per rebuilt timeline, reset (clears `ended_reported` too) | `runtime/tests/video_director_rewind.rs`: equal-tick call returns equal `VideoTick`; rewinding earlier and past an end tick rebuilds with trailing `Resync` (double stop/start idempotent); long session rewind; unknown id once; reset clears log/notices; LOG | None; determinism row runs |
| VP-26 | `[VP-26] Prepare frames and audio on a worker` | `VideoWorker::new(store, set, cache)` (failures from `cache.failures()`), one decoder per active clip, shared `VideoCache`/attached `PcmSource`s, `attach_audio`/`detach_audio` (replacing a source is detected by its unique generation), `recv_timeout(5 ms)` refill loop when audio is attached, request window current + `FRAME_CACHE - 1`, `#[cfg(feature = "audio")]` around audio attach/fill/public audio methods | `runtime/tests/video_worker.rs`: worker prepares frames ahead, worker-cached bytes equal `VideoCache` sync bytes, a ring drained with no frame requests refills within the poll, replacing the attached source with a new `new_at` seeks to the new origin, worker failure reaches `VideoFailures`, shutdown ends thread; LOG | None; determinism row runs |
| VP-27 | `[VP-27] Run video in the desktop runner` | Runner creates `VideoCache::new(VideoStore... , G::videos())` and `VideoWorker::new(store, G::videos(), cache)` from `PlayOptions.videos` (or the default roots) and `G::videos()`; each tick it requests the current tick's target frame plus up to `FRAME_CACHE - 1` upcoming distinct frames per active clip; `GameRunner` per-tick apply behind `feature = "audio"` (director, `VideoAudio` -> `AudioPlayer` incl. `Resync`/`Resume` seek, `worker.attach_audio` on `Start`/`Resync`/`Resume`, `worker.detach_audio` on `Stop`/`Ended`, `Captions::set_video`, failure dedupe by `VideoId` with `BTreeSet` across director notices and `VideoFailures` into one log line/`VideoNotice::Failed`, rewind rebuild handling), `VideoFailures::clear` on restart/load, attach `GameFrame::with_videos` in the runner's frame builder, update `crates/app/src/game_cmd.rs` `PlayOptions` literal, `worker.shutdown()` on runner close; shared apply helper; no runtime feature edit | `runtime/tests/video_runner_wiring.rs`: apply helper with `AudioPlayer<Box<dyn AudioBackend>>` + `NullBackend::recording()` records directed start/pause/resume+seek/seek/resync/stop and calls `attach_audio`/`detach_audio` on the right transitions; ahead requests cover the current target and the next `FRAME_CACHE - 1` distinct frames; captions gain lines, hold on pause, drop on stop/end; a bogus id played and drawn emits/logs once; failed clip drained once, ticks continue; worker failure reaches `VideoFailures`; `worker.shutdown()` ends the thread on runner close; `cargo check -p runtime --no-default-features` recorded in LOG; LOG | None; determinism row runs |
| VP-28 | `[VP-28] Expose video through linterna and captures` | `pub use video`, prelude additions (`VideoId`, `VideoSet`, `ClipMeta`, `CaptionCue`, `VideoBus`, `Playhead`, `VideoCmd`), `Play::video_dir` and `Play::videos_dir` plus testable options accessor, `PlayOptions.videos` literal in `crates/linterna/src/lib.rs`, additive capture entry points `bug_report::save_with_videos`, `app_store::capture_in`, `ClipRequest::run_in(videos)` (existing signatures delegate with `None`; `Play::video_dir` feeds them), `clip_frames_in`/`clip_each_in` re-exports and `save_gif_in`/`save_png_sequence_in`, `linterna::video` (the runtime video module, which re-exports the `video` crate); `game-capture` and the agent capture tool honour `LINTERNA_VIDEO_DIR` through the default roots. No `ClipRequest` field, `--video-dir` flag or options accessor: protected tests build those types field by field | `linterna/tests/video_facade.rs` (new harness entry): prelude types resolve (generated `videos.rs` compiles); `Play::video_dir` reaches `videos_dir`, `PlayOptions.videos`, `ClipRequest.videos` and `app_store::capture_in`/`bug_report::save_with_videos`; `clip_frames_in` at tick 40 decodes through a test folder and equals `Screenshots::image`; existing capture signatures compile unchanged; LOG | None; determinism row runs (crates/linterna, crates/app) |
| VP-29 | `[VP-29] Add videos to the asset schema and probe` | `assets.json` `videos` schema (BTreeMap name order, reserve `videos`, `path`/`captions` relative to `crates/<game>/videos` with relative/no-`..`/no-leading-`/` rules and `.ogv`/`.json`), `VideoSpec`, validation, probe through `video::probe` (`audio_frames`), caption seconds/frames conversion, `video_files` (name order, source paths); `crates/devtools/Cargo.toml` adds `video` | `xtask/tests/assets_videos.rs` (new harness entry): valid/invalid manifests, name order, `videos` name rejected, absolute/`..` path and caption rejected, duplicates, bad bus/volume/cues, oversized clip, caption conversion, `video_files`; no generated file yet; LOG | None |
| VP-30 | `[VP-30] Generate videos.rs and copy helpers` | Generated `src/videos.rs` without embedding (`INTRO = VideoId(0)` in the single-clip sample, `audio_frames`, id == index checked, consts uppercase, facade or engine import), `cargo xtask assets --check` staleness/hash/metadata checks, manifest-driven `copy_videos(root, game, dest)` mapping `crates/<game>/videos/<path>` to `<dest>/<path>` | New test `xtask/tests/assets_videos_check.rs` (new harness entry, so VP-29's file is never edited): exact generated text for two temp entries in name order, no `include_bytes!`, `--check` (owned by this step) fails on changed clip byte/stale/missing `videos.rs`/cue change, `copy_videos` exact destinations, temp dirs unique per call; LOG | None |
| VP-31 | `[VP-31] Add the video demo and GUIDE video section` | `samples` `video_demo` (the single clip `INTRO`: intro once with skip via input and natural end; skip emits `Stop` + `Play { INTRO, looping: true }`, natural end emits `Play { INTRO, looping: true }` with no `Stop` so `Ended` fires; attract loop; in-world TV draws the same `INTRO` id and same director playhead/frame; captions), `crates/samples/assets.json` `videos` entry (source `crates/samples/videos/intro.ogv`), generated `crates/samples/src/videos.rs`, `crates/samples/src/lib.rs` declares `pub mod videos; pub mod video_demo;`, `src/bin/video_demo.rs` keeps `#[cfg(feature = "window")]` and calls `.video_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/videos"))`, `video_demo.json`, root README clip license line (single clip), GUIDE `## Video` section and Known gaps web/Windows notes | `samples/tests/video_demo.rs` (new harness entry): JSON round-trips to `VideoDemoConfig::default()`; headless intro skip replay verify, natural end emits `Ended` at exact tick (skip suppresses it), seek back reproduces frames/events, loop wrap, attract and in-world draws share id/frame, captions toggle, two fresh runs capture identical PNG at the same tick (with `Play` applying at tick 1: 41 and 42 identical, 44 differs), hash unchanged by video, GUIDE read via `CARGO_MANIFEST_DIR/../../docs/GUIDE.md` contains the Video section and names the API; LOG | None; determinism row runs |
| VP-32 | `[VP-32] Fetch video bytes into a window` | `web::video` unconditional: `WebClipBytes` (`len()` returns expected length; length mismatch on completion/`read_at` -> `Corrupt`), `WebPump` (`Arc<Mutex<FetchQueue>>`, `poll` per animation frame), bounded FIFO fetch window (`Pending` resumable mid-page), pure chunk-copy helper over `&[u8]`/`Vec<u8>`, fetch plan (forward chunk, backward Range or from 0); `crates/web/Cargo.toml` adds `video` (path; `js-sys` comes with VP-33, which first uses it). As built, a `Transport` trait carries `FetchQueue` requests (`WebPump::with_transport`), and a reader dropped by a `Pending` open hands its window to the next open of the same clip | `web/tests/video_window.rs` (new harness entry): window arithmetic, `Pending` reads, advance, backward re-fetch plan, bound, expected-length `len()`, length mismatch `Corrupt`, fake pump, chunk-copy helper on host types; no `js_sys` host call; LOG | None (`js-sys`/`video` dependency lines; add `--allow-protected-edits crates/web/Cargo.toml` if the gate flags the inline web-sys features array) |
| VP-33 | `[VP-33] Fetch and open clips on wasm` | wasm fetch glue (cfg-gated): `ReadableStream`/`Response` fetch driven by `WebPump::poll`, `WebOpener::new(pump)` returning `WebClipBytes` at page-relative `videos/<file>` with `expected_len`, `web-sys` features (Response, Request, RequestInit, Headers, ReadableStream, ReadableStreamDefaultReader, RequestMode) | `web/tests/video_fetch.rs` (new harness entry, host-safe): fake `WebPump` drives chunk copy, `WebOpener::new(pump)` path mapping and expected length, Range fallback plan, `Pending` until header pages; `cargo check --target wasm32-unknown-unknown -p video -p web` recorded in LOG; LOG | None (or `--allow-protected-edits crates/web/Cargo.toml` for the inline web-sys feature array) |
| VP-34 | `[VP-34] Play video on the web` | Host-compiled `web::video::VideoPlayback` (per-tick pump/target-frame/bounded-slice step, unconditional, VP-33 lacks it) and the wasm `player` calls the same helper; player constructs `WebPump::new()`, `VideoStore::with_opener(Box::new(WebOpener::new(pump.clone())))`, pumps per animation frame, shares the cache with the pump; `VideoPlayback::after_tick` maps `VideoTick.audio` to `AudioPlayer` directed commands and `WebPump::attach_audio`/`detach_audio` (filled via `AudioDecoder::fill` on each poll); `set_captions` covers video cues | `web/tests/video_player.rs` (new harness entry): drives `VideoPlayback` with a fake pump to frame 30, target frame only from `playhead`, `Pending` ticks draw nothing, bounded slices (`WEB_DECODE_SLICE_PACKETS`), captions reach `Captions`, store built with `WebOpener::new(pump)`; with `AudioPlayer<Box<dyn AudioBackend>>` + `NullBackend::recording()` it verifies the directed audio commands and that the fake pump fills the attached ring across polls; LOG | None |
| VP-35 | `[VP-35] Wire the web demo and xtask copy` | `crates/web/Cargo.toml` `video_demo` feature with optional `samples` (`[features]` key); `crates/web/src/lib.rs` `GAMES`, a `built_in` registry entry and `xtask::web::GAMES` with its page for `video_demo`; `xtask::web::write_videos` (manifest-driven `copy_videos` into `videos/`) from the web build and `stage_web_bundle` | `xtask/tests/web_videos.rs` (new harness entry): pure planning/copy functions against a temp root (the game's page and `video_demo` feature, `write_videos` into `dist/web/video_demo/videos/intro.ogv` and the web bundle, page dispatch lists the game); never runs cargo/wasm-bindgen inside the test; the real `cargo check --target wasm32-unknown-unknown -p web --features video_demo` is recorded in LOG only; LOG | `--allow-protected-edits crates/web/Cargo.toml` (adds the `video_demo` `[features]` key), `--allow-protected-edits xtask/tests/bundle_games.rs` (its exact list of web games gains `video_demo`) |
| VP-36 | `[VP-36] Package videos on macOS, the web bundle and beside the binary` | `xtask::bundle::bundle_paths_in(root, slug, target)` appending manifest clips as `Contents/Resources/videos/<path>` / `dist/web-bundle/<game>/videos/<path>`; `write_mac_bundle` runs `copy_videos` into `Contents/Resources/videos`; the web bundle copies through `write_videos`. `VideoStore`'s packaged roots (`<exe dir>/videos`, `../Resources/videos`) already exist from VP-23, so Linux and Windows need no change | `xtask/tests/bundle_videos.rs` (new harness entry): a temp video-bearing game packaged by `write_mac_bundle` and listed by `bundle_paths_in` for both targets; LOG | None |
| VP-37 | `[VP-37] Package videos on iOS` | `devtools::ios::build` runs `copy_videos` into `.app/videos`; `XcodeProject::with_videos` makes `build-rust.sh` copy the manifest's clips into `$CONTENTS_FOLDER_PATH/videos`; docs/ios.md paragraph. No `ios_native` change: on iOS the executable sits at the app bundle's root, so the store's `<exe dir>/videos` root already finds them | `xtask/tests/ios_videos.rs` (new harness entry): runs the generated script's video section in a temp folder; compile check `cargo check --target aarch64-apple-ios -p runtime -p video` recorded in LOG; LOG | None |
| VP-38 | `[VP-38] Package videos on Android` | `android_native::assets::copy_asset` JNI copy; `runtime::video::stage_clip` copies `videos/<path>` into `filesDir/videos/<path>` when the SHA-256 marker differs, used by the Android default opener; `devtools::android_gradle::write_project` restages `app/src/main/assets/videos` with `copy_videos` and ignores it; docs/android.md paragraph | `xtask/tests/android_videos.rs` (new harness entry): a fixture Gradle project stages, gitignores and restages the clips; `runtime/tests/video_stage.rs`: copy once per content, a failed copy leaves nothing; compile check for `aarch64-linux-android` recorded in LOG; LOG | None |
| VP-39 | `[VP-39] Sound for registered web games' clips` | a `web::GameEntry` for a game with videos gets an audio player even without sounds | `web/tests/video_registered.rs`: `registered_audio_player` is some for such a game; LOG | None |
| VP-40 | `[VP-40] Package clips of a game at the repository root` | `devtools::assets::game_dir(root, game)` (`crates/<game>`, else `root` when its own package is the game) used by `video_files`, `copy_videos`, the Xcode script (`XcodeProject::with_video_dir`) and the macOS bundle list | `devtools/tests/video_root_package.rs`; LOG | None |
| VP-41 | `[VP-41] Package clips in web and Mac release builds` | `cargo xtask release`: `build_web::stage_videos` copies into `site/videos/`; the Mac builder's `build-rust.sh` copies into `Contents/Resources/videos` (`devtools::assets::video_copy_script`, shared with iOS). The iOS and Android builders already package clips | `build_web/tests/release_videos.rs`, `build_apple/tests/mac_videos.rs`; LOG | None |
| VP-42 | `[VP-42] Videos in a Shell game` | `game::Shell<G>` passes `videos()` through, follows the game's `video.*` events and emits its own: pause on entering the pause menu, resume on leaving it (only clips the game had running), stop on quitting to the title and on run end | `runtime/tests/video_shell.rs`; LOG | None |
| VP-43 | `[VP-43] Copy clips in a game's own web build` | `devtools::web::build` runs `copy_web_videos`: the clips of the web package, or of `<game>` for a `<game>_web` package, into `<out>/videos` | `devtools/tests/video_web_build.rs`; LOG | None |

## Conformance tests

Numbered for reference in the LOG and commit messages; each lives in the crate named and follows the gate's new-test-file rules (unique temp paths via `AtomicU32` plus `process::id()`, no shared helper from another test module, fails fast on its parent). Tests 1 to 22 map to steps VP-5 to VP-38 as noted.

1. Integer timeline and duration (VP-18, `game/tests/video_timeline.rs`): for a 48-frame 24/1 clip and `intro.ogv`'s real metadata, `frame_at`, `ticks_at_frame`, `ticks`, `playhead`, `audio_frame_at`, `sample_at_frame`, `captions_at` and `duration_ms` satisfy the formulas at tick rates 30, 60 and 120 and with `tick_rate = 0` treated as 1; a non-looping clip at 60 Hz ends at offset 120, shows frame 47 at offsets 118 to 119 (`ticks_at_frame(47, 60) = 118`), and reports `ended` from 120; a looping clip wraps at the same point with `loops` 1 and never ends; a seek to frame 30 reaches `ended` at the right later tick; `audio_frame_at(60, 60) == 48000` and `audio_frame_at(120, 60) == 96000` for 48 kHz with `ClipMeta.audio_frames == 96000`, and `sample_at_frame(47, 60) == 94400`; `start_frame` past `frames - 1` clamps to `frames - 1` for both looping and non-looping playheads; extreme accepted values (`frames = 216000`, `fps_den = 1_000_000`) do not overflow; caption cues are inclusive at `from` and exclusive at `to`; no float appears in the API.
2. Decoder matches the reference (VP-8, VP-9 and VP-10, `video/tests/decode.rs`, `video/tests/pending.rs` and `video/tests/ycbcr.rs`; VP-8/9 tests use `VideoDecoder::frame_planes` and the RGBA `frame` in VP-10 wraps it): the test clip is read at runtime from `concat!(env!("CARGO_MANIFEST_DIR"), "/../samples/videos/intro.ogv")` (no `include_bytes!` of `.ogv`); decoding all 48 frames yields 320x180 RGBA8 with alpha 255; each frame's RGBA SHA-256 equals the recorded decoder golden and its Y-plane hash equals the hash computed from ffmpeg 8.0.1's recorded raw YUV frames; the integer YCbCr conversion matches unit vectors at Y/C extremes for 4:2:0, 4:2:2 and 4:4:4; consecutive frames differ (the counter moves); seeking to frame 30 and to frame 5 then 40 equals straight sequential decode byte for byte; a frame index at or past `frames` clamps to `frames - 1` when passed directly to `VideoDecoder::frame`, while `VideoCache::get` rejects it and returns `None` so the item draws nothing (no `VideoFailures` entry); a leading zero-byte duplicate packet file (generated in the test by copying the clip into a unique temp file and inserting one) decodes to the same display frames as the original, never an error; a `ClipBytes` double that returns `Pending` on a later page saves the resume target, then after the pages arrive the retried frame decodes exactly; `VideoDecoder::open` succeeds on a `ClipBytes` that fails reads after the header pages (no hash, no end scan).
3. Probe and caps (VP-6 and VP-7, `video/tests/read_headers.rs` and `video/tests/probe.rs`): `probe` on `intro.ogv` (runtime path) returns 320x180, 24/1, 48 frames, 48000 Hz, 2 channels, `audio_frames == 96000`, the file length and the committed SHA-256; `read_headers` returns the same header facts without the hash, `audio_frames` or `frames` (0, because the header pages carry no frame count) and succeeds on a `ClipBytes` that fails reads after the header pages (no hash, no end scan); 4:2:0, 4:2:2 and 4:4:4 headers are accepted; synthetic headers with 1920x1081, 0 width/height, 0 frames, 216001 frames, `fps_den = 0`, `fps_den = 1_000_001`, `fps_num = 0`, `241/1`, 1/1_000_000, 0 or 200000 Hz audio and 3 channels each return `LimitExceeded`, `UnsupportedCodec` or `Corrupt` with the reason naming the limit; Matroska, PNG, text, raw and truncated files return `UnsupportedContainer` or `Corrupt`; `probe` never allocates more than the cap allows (a tiny file claiming a huge frame count fails before any large allocation).
4. Streaming and bench budgets (VP-17, `video/tests/bench.rs`): `bench::run` on the test clip reports operation counts (`frames_decoded`, `packets_decoded`, `pages_read`, `seek_keyframes`, `seek_decodes`, `audio_packets`, `audio_frames_pushed`) equal to the frozen `BUDGETS`, and peak bytes compared with `<=` (`peak_compressed_bytes <= READ_BUFFER + MAX_OGG_PAGE_BYTES = 130,843`, `peak_rgba_bytes <= (FRAME_CACHE + 1) * 320 * 180 * 4 = 921_600`, `peak_audio_bytes <= 65_536`); decoding all frames reads fewer bytes than the clip length plus one buffer per seek scan; wall times are printed; a second run in the same process gives identical counts.
5. Vorbis audio decode and fill (VP-15 and VP-16, `video/tests/audio_decode.rs` and `video/tests/audio_fill.rs`, runtime path): `AudioDecoder` reports 48000 Hz, 2 channels and 96000 stereo frames for the 2 s clip; the first 2048 stereo frames match a committed CSV reference within 1e-6 (decoder float math differs by a rounding step between platforms, so no hash); the 880 Hz beep energy in frames 0 to 11000 is far above the silence in frames 12000 to 22000; `seek(48000)` then reading matches sequential reading at 48000 byte for byte; `push_if` is all-or-nothing (returns 0 unless free space holds the whole slice and the generation matches); `fill` on a `PcmSource` with `MAX_DIRECTED_FRAMES` never overfills it, keeps a pending remainder of at most one Vorbis packet across calls so filling into a partially full ring loses no samples, calls `end()` at the stream end, and when looping seeks its decoder to 0 at the clip's `audio_frames` and keeps pushing with no gap or duplicate (concatenated PCM across the loop boundary matches two sequential passes); a `fill` after a generation change seeks to `source.origin_sample()`; a replaced `new_at` source has a new unique generation so the decoder seeks to its origin even if the sample equals the old source's; a concurrent `seek` between check and push makes `push_if` return 0 and the packet is discarded (next fill starts at the new origin); a silent Theora-only clip gives an empty decoder with 0 frames and no error.
6. Directed audio streams and buses (VP-11, VP-12 and VP-13, `audio/tests/pcm_source.rs`, `audio/tests/directed_stream.rs` and `audio/tests/directed_backends.rs`): a `PcmSource` rejects writes past `MAX_DIRECTED_FRAMES`, returns silence on underrun, honours seek, pause, resume, looping and end; `new_at(rate, frames, start)` and `seek(frame)` clear the buffer, set `origin_sample`/`position`, leave `generation` bumped only by `seek`, and `position()` grows past `frames` on a looping source; a `Resync`-at-nonzero test builds a source at sample 40000 and the decoder's first `fill` starts at 40000; `Mixer::render_stereo` plays a directed voice on `Music` at 0.5 master and 0.5 music bus volume at a quarter of the amplitude of full volume, at both 48 kHz and 44.1 kHz output (pitch preserved); an `Sfx` voice is unaffected by a music-only bus fade and is scaled by `Bus::Sfx`; a bus effect changes the output; pause silences, seek jumps to the new sample, `Loop` sets looping on the FIFO source (the producer wraps with no buffer drop), stop and `control_directed(Stop)` remove the voice; a fifth distinct id replaces the oldest directed voice; `AudioPlayer<Box<dyn AudioBackend>>` with `NullBackend::recording()` records `AudioCommand::Directed` for all seven methods including `DirectedCmd::Start { bus, volume, looping }`; the three existing test backends still compile without implementing the new methods.
7. Captions merge (VP-14, `audio/tests/video_captions.rs`, and VP-27): `set_video` then `hear` then `set_video` keeps the stored order `[sound captions oldest first][video lines]`; duplicate text within video lines appears once and a video line with the same text as a sound caption both show (dedupe is within kind); `left_ns` of video entries is the sentinel `u64::MAX` and unchanged by `advance(10 s)` while sound captions expire; two sound captions plus two video lines keep at most 3, dropping the oldest sound first; `set_video(&[])` clears only video, `clear()` clears both; with `feature = "audio"` on, `Play::captions(true)` draws the lines through `runtime::captions::draw_on` (layer 125, ids from `0x7d00_0000`) and off draws none; paused/stopped/ended clip cue clearing is checked with the director in test 9 and VP-27.
8. Commands record and replay (VP-19, `game/tests/video_commands.rs`): a game emitting all six `VideoCmd`s through `TickCtx::video` produces the exact `video.*` kinds, ids and values in `Session::events()`; the events are stored per tick in `GameReplay`; `replay::verify` passes for the run; `VideoCmd::from_event` round-trips every valid command and rejects non-video kinds and bad values; the state hash is identical with and without video events; `DrawCtx.tick` in draw and `Screenshots`' context equals `Session::tick_index`.
9. Director timeline, end notice and rewinds (VP-24 and VP-25, `runtime/tests/video_director_core.rs` and `runtime/tests/video_director_rewind.rs`): applying play, pause, resume, seek, volume and stop events at ticks produces playheads equal to `ClipMeta::playhead` for every tick; pause freezes frame and audio sample at the pause tick and resume anchors both at the resume tick; seek anchors `sample_at_frame`; `Seek` before `Play` creates a paused playhead and a later `Resume` starts it; `VideoNotice::Ended` is emitted from the pre-event playhead on the transition tick `E = s + ticks` only and matches `Playhead::ended`; tick `E + 1` (with no events) emits nothing because `ended_reported` is set; `Stop` at the exact end tick suppresses `Ended`, while a `Play` restart at that tick does not (natural end); a looping clip never ends and the director emits no per-wrap `Seek`; stop before the end emits no notice; a second play after end restarts at frame 0; unknown clip ids emit one `Failed` per rebuilt timeline; audio instructions list `Start`, `Pause`, `Resume { sample }` (always seeking to the frozen sample, no drift threshold), `Seek { sample }`, `Loop`, `Volume`, `Stop`, and event instructions followed by a trailing `Resync` on a rebuild (replacing active voices); caption lines dedupe across clips and cues; the director wraps a looping audio target modulo `ClipMeta.audio_frames` and clamps/stopped at it for a non-looping clip; caption lines match `captions_at` and clear on stop/end; calling `after_tick` twice with the same tick and events returns an equal `VideoTick` (equal tick); rewinding to an earlier tick and rewinding past an end tick rebuild the playheads and re-emit the same outputs from the full session log (no cap), including a long session.
10. Two headless runs capture identical frames at the same tick (VP-23, `runtime/tests/video_capture_identical.rs`): a test `Game` draws `DrawItem::Video` from `ctx.tick`; two independent `Session` plus `Screenshots::new()` runs with the same inputs and `Screenshots::video_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../samples/videos"))` capture tick 40 and their RGBA bytes and PNG bytes are identical; ticks 40 and 41 both map to frame 16 at 24 fps and 60 ticks per second (40*24/60 = 16, 41*24/60 = 16; frame 16 spans ticks 40 to 42) and their captures are also identical, proving a held frame; tick 43 (first tick of frame 17, `ticks_at_frame(17, 60) = 43`) differs in the counter region; a second pair of runs that first decodes other frames (warming and evicting the cache across `image::<G>` calls, which keep the cache while `G::videos()` and the folder match) captures tick 40 identically; `described` has no video error.
11. Capture paths agree (VP-23 and VP-28, `runtime/tests/video_capture_identical.rs` (Screenshots/Capturer only) and `linterna/tests/video_facade.rs` (`clip_frames_in`, `Play::video_dir`, `ClipRequest.videos`, `capture_in`, `save_with_videos`)): `Screenshots::image`, `Screenshots::described` and a direct `Capturer::capture_frame` with the same draw list and `VideoCache` provider produce byte-identical pixels; `linterna/tests/video_facade.rs` checks `clip_frames_in` at tick 40 equals `Screenshots::image`; `Play::video_dir` reaches `Play::videos_dir`, `PlayOptions.videos`, `ClipRequest.videos` via `clip_frames_in`, and `app_store::capture_in`/`bug_report::save_with_videos` (additive entry points, existing signatures unchanged; `--video-dir` and `LINTERNA_VIDEO_DIR` tested as inputs without in-process env mutation); a missing clip makes `image` still return `Ok` with the item omitted and `described` returns `Some` with the reason.
12. Window path, slots and sync fallback agree (VP-20, VP-21, VP-23, VP-26 and VP-27, `render/tests/video_items.rs`, `render/tests/video_textures.rs`, `runtime/tests/video_failure.rs` and `runtime/tests/video_runner_wiring.rs`): frame building emits `Pipe::Video(VideoKey)` for each item; the same clip at two different frames gets two slots and both draw; a fifth distinct `(video, frame)` pair in one frame is omitted and reported in `Composer::videos` and by `describe_with`, while a fifth key in a later frame gets a fresh per-frame slot and draws; an unchanged `(slot, key)` is not re-uploaded; `GameFrame::is_legacy()` is false with a video item; a `None` provider draws no video and reports the omission; the worker's prepared frame bytes equal `VideoCache::get`'s sync bytes for the same `(video, frame)`; a cache miss for frame 17 returns frame 17's hash, never frame 16's or 18's, and a failed clip returns `None` without retrying until `VideoFailures::clear()`; a `DrawItem::Video` with `frame >= frames` (for example drawn at `s + ticks`) draws nothing and is reported omitted; a `VideoWorker` with an attached `PcmSource` drains and refills it while receiving no frame requests; `VideoCache::insert` evicts the LRU other-clip bucket when a third clip bucket arrives; `VideoCache: Send + Sync` and `VideoDecoder: Send` compile assertions pass; the runner requests the current target plus `FRAME_CACHE - 1` upcoming distinct frames per tick, attaches/detaches audio on the right transitions and calls `worker.shutdown()` on close.
13. Skip via recorded input replays (VP-31, `samples/tests/video_demo.rs`): `video_demo` plays the single clip `INTRO` as its intro; an input sequence pressing Start at tick 30 skips it (emitting `Stop` then `Play` looping, which suppresses `Ended`); a natural-end run sends no `Stop` and the director's `Ended` fires at `s + ticks`; the replay verifies hashes and events; seeking to tick 20 and re-stepping reproduces the same events, state hash and captured frame at tick 40; a run without the press keeps the intro playing past tick 30 and differs; the skip changes the hashed game state.
14. Loop and attract mode (VP-31 and VP-24/VP-25, `samples/tests/video_demo.rs` and `runtime/tests/video_director_core.rs`): switching to attract emits `Stop { INTRO }` and `Play { INTRO, looping: true }` (the same clip id restarts as the loop) and the director has a running looping playhead for `INTRO`; the clip loops with no end notice; frames at tick `s + k` and `s + ticks(60) + k` for the same `k` have the same frame index and identical pixels; the loop count increments; the director emits no seek on the wrap and `PcmSource`/`AudioDecoder::fill` loop silently in the producer with no gap or duplicate; the sample's in-world television draws the same `INTRO` id and the same frame as the director playhead at the tick (rule 18).
15. Failure corpus never panics (VP-7, VP-8, VP-9, VP-22, VP-23 and VP-27; `video/tests/failure_corpus.rs`, `runtime/tests/video_failure.rs`, `runtime/tests/video_runner_wiring.rs`): a table-driven corpus in the video crate (empty bytes, `hello`, PNG magic, Matroska magic, MP4 magic, Ogg with no Theora, Vorbis-only Ogg, truncated Theora identification header, truncated setup header, truncated page body, corrupt Theora packet, zero and over-cap dimensions/frames/fps, 3-channel Vorbis) each returns the expected `VideoError` variant through `probe` and `VideoDecoder::open`/`frame`, no call panics; the runtime tests cover `Box<dyn ClipBytes>: Send` and `VideoDecoder: Send` compile assertions, a missing file (`NotFound`), absolute and `..` paths (`UnsafePath`), wrong length (`Corrupt`), `verify_hash` `HashMismatch`, an unknown id (`UnknownVideo`), `VideoCache::get` returning `None` for a frame at or past `frames`, and the shared `VideoFailures` holding exactly one entry per clip after repeated gets until `clear()`; the runner deduplicates failures by `VideoId` across both channels with a `BTreeSet` so a bogus id played and drawn logs and emits `Failed` exactly once until reset; a frame >= frames only reports an omission (no `VideoFailures` push); a game drawing the bad clip still steps, hashes and draws its other items; `Screenshots::image` returns `Ok` and `Screenshots::described` returns `Some` naming the omission even on a default plan.
16. Asset pipeline and provenance (VP-29 and VP-30, `xtask/tests/assets_videos.rs` and `xtask/tests/assets_videos_check.rs`): a temp game with `assets.json` `videos` entries in name order (for example `intro` then `outro` in the fixture) and a copy of the test clip plus caption sidecar (frame and decimal-second forms) generates `src/videos.rs` with `INTRO = VideoId(0)`, `OUTRO = VideoId(1)`, `file` relative to `videos/`, metadata including `audio_frames`, cues, license, attribution, SHA-256 and byte length, no `include_bytes!` or `.ogv` bytes; unknown keys, uppercase names, the reserved name `videos`, missing path, non-`.ogv` path, absolute path, `..`, absolute/`..` caption path, duplicate path, bad bus, oversized clip, bad cue bounds and >512 cues are refused with the clip name; VP-29 owns schema/probe/`video_files` (`video_files` lists `crates/<game>/videos/<path>` in name order); VP-30 owns the generator, `--check` and `copy_videos`: `--check` passes on the generated tree and fails when one clip byte changes, when `videos.rs` is stale or missing, or when a cue changes, and `copy_videos` maps each source to `<dest>/<path>`; the committed samples manifest passes `cargo xtask assets samples --check`.
17. Test clip provenance (VP-5, `video/tests/test_clip.rs`): `crates/samples/videos/intro.ogv` is at most 128 KiB and outside any tests directory, read at runtime via `concat!(env!("CARGO_MANIFEST_DIR"), "/../samples/videos/intro.ogv")`; its SHA-256 equals the value recorded in `crates/samples/videos/README.md`; the README records the generator command (`cargo run -p video --example make_test_clip -- crates/samples/videos/intro.ogv` and `--check`), crate versions, CC0-1.0 license and attribution; the root `README.md` license section names the clip and its license; no `attract.ogv` or other clip exists in `crates/samples/videos` (the sample reuses `INTRO` for cutscene and attract mode); `crates/samples/videos/intro.json` cues lie within 0 to 48 frames with sane ordering; the library exposes no `video::test_clip` (checked with `std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/lib.rs"))`, not `include_str!`); the LOG records `cargo run -p video --example make_test_clip -- --check` succeeding; decoder/ffmpeg hashes live in test 2.
18. Sample and GUIDE (VP-31, `samples/tests/video_demo.rs`): `video_demo.json` round-trips to the same `serde_json::Value` as `VideoDemoConfig::default()`; `crates/samples/src/lib.rs` declares `videos` and `video_demo` and the bin keeps `#[cfg(feature = "window")]` with `.video_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/videos"))`; the headless demo exercises the single `INTRO` clip as the intro cutscene (skip and natural end), then the same `INTRO` id as the looping attract mode, and the in-world television drawing the same id and frame as the director playhead, with `Game::videos` returning the generated set; captions toggle and draw; `docs/GUIDE.md` read via `concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/GUIDE.md")` contains a `## Video` section naming `Game::videos`, `DrawItem::Video`, `TickCtx::video`, `Play::video_dir`, `Play::captions`, the asset pipeline and the web/Windows limitations, and its Known gaps lists the single-threaded web decode and Windows status.
19. Web window, slices and determinism (VP-32, VP-33, VP-34 and VP-35, `web/tests/video_window.rs`, `web/tests/video_fetch.rs`, `web/tests/video_player.rs` and `xtask/tests/web_videos.rs`): `WebClipBytes` gets its expected length from `meta.bytes` (`len()` answers before any fetch, a completed fetch with a different length is `Corrupt`), is driven by a fake `WebPump` (`Arc<Mutex<FetchQueue>>`) and reads inside the fetched window, returns `Pending` past its end, never holds more than `WEB_FETCH_WINDOW` bytes, discards behind the read point, and plans a forward chunk of at most `WEB_FETCH_CHUNK`; a backward seek plans a re-fetch of the needed range (Range when available, else from 0); `Pending` injected in the middle of an Ogg page leaves the decoder usable: after the bytes arrive the exact target frame decodes; the bounded slice decodes at most `WEB_DECODE_SLICE_PACKETS` packets per pump; `web/tests/video_fetch.rs` covers `WebOpener::new(pump)` path mapping, expected length and a host chunk-copy helper over `&[u8]`/`Vec<u8>` (no `js_sys::Uint8Array` host call); `web/tests/video_player.rs` drives the host-compiled `web::video::VideoPlayback` (a symbol VP-33 does not have) with a fake pump to frame 30, target frame only from `playhead`, `Pending` ticks drawing nothing, bounded slices `WEB_DECODE_SLICE_PACKETS`, captions reaching `Captions`, store built with `WebOpener::new(pump)`, and maps `VideoTick.audio` to `AudioPlayer<Box<dyn AudioBackend>>` with `NullBackend::recording()` while `WebPump::attach_audio` fills the ring across polls; `xtask/tests/web_videos.rs` tests pure planning/copy functions against a temp root without running cargo or wasm-bindgen; the real `cargo check --target wasm32-unknown-unknown -p video -p web --features video_demo` is recorded in the LOG only and passes where the target is installed.
20. Packaging per target (VP-29, VP-30, VP-36, VP-37 and VP-38, `xtask/tests/bundle_videos.rs`, `xtask/tests/ios_videos.rs`, `xtask/tests/android_videos.rs`, `runtime/tests/video_store_roots.rs`): `copy_videos` maps a temp crate's `crates/<game>/videos/<path>` to `<dest>/<path>` exactly (`Contents/Resources/videos/intro.ogv`, web `dist/web/<game>/videos/intro.ogv` and the web bundle's `videos/intro.ogv`, iOS `<Name>.app/videos/intro.ogv`, Android `app/src/main/assets/videos/intro.ogv`) and `bundle_paths_in(root, game, target)`/web output include them; `WebOpener::open` passes `expected_len = meta.bytes` to `WebClipBytes` and reports a completed-length mismatch as `Corrupt` (appending manifest `video_files` mapped to `Contents/Resources/videos/<path>` or `dist/web-bundle/<game>/videos/<path>`); the iOS generator's `build-rust.sh` contains the manifest copy into `$CONTENTS_FOLDER_PATH/videos`; the Android Gradle project stages them and gitignores `app/src/main/assets/videos/`; `VideoStore` resolves explicit folder > `LINTERNA_VIDEO_DIR` > packaged `Contents/Resources/videos`/`<exe dir>/videos` > development `videos/`, rejects absolute/`..` `meta.file` with `UnsafePath`, a wrong length in `bytes` with `Corrupt`, a `verify_hash` mismatch with `HashMismatch`, and reports `NotFound` once when no root has the file.
21. Platform compile checks (VP-27 and VP-32 to VP-38, LOG evidence): `cargo check -p runtime --no-default-features` (`runtime::video` compiles without `audio`, frames/notices work, no audio/captions), `cargo check -p video --target wasm32-unknown-unknown`, `cargo check -p web --target wasm32-unknown-unknown --features video_demo`, `cargo check -p video --target aarch64-apple-ios`, `cargo check -p video --target aarch64-linux-android`, and the iOS/Android native crate checks are run where the targets are installed and recorded in the LOG; the gate's static check confirms no unsafe was added outside `ios_native` and `android_native`; the gate's targets check confirms no new build scripts or build-time targets.
22. Rewind, save and hash isolation (VP-24, VP-25, VP-27 and VP-31, `runtime/tests/video_director_core.rs`, `runtime/tests/video_director_rewind.rs`, `runtime/tests/video_runner_wiring.rs`, `samples/tests/video_demo.rs`): the state hash with video commands and draws equals the hash with none; `GameReplay::verify` passes for a run with pause, seek, skip and end; `Session::seek` back and forward reproduces the same hashes and events; `VideoDirector` rebuilds the same playhead after a rewind to an earlier tick, an equal-tick re-call, and a rewind past an end tick; a session restart calls `reset` and `VideoFailures::clear`; a save/load mid-cutscene restores the game's drawn frame from state while the director restarts idle with no audio or caption lines until the next video event.

## Decisions and open questions

Calls made in this contract, in addition to the tables at the top: pause freezes both the playhead frame and the audio sample at the pause tick and resume anchors the frozen frame and frozen sample at the resume tick, so no wall time enters the timeline; audio position uses `audio_frame_at(elapsed, r) = floor(elapsed * audio_rate / tick_rate.max(1))` (no frame rate), and seeks anchor `sample_at_frame(frame, r)`; seek keeps the loop count and running state, `Seek` before `Play` creates a paused playhead that `Resume` starts, and `Play` always restarts at frame 0 with sample 0 and volume 255; looping never emits a per-wrap director seek, because `PcmSource` and `AudioDecoder::fill` loop internally; end is computed by the game from `ClipMeta::ticks` and reported by the host once as `VideoNotice::Ended`, never injected; a failed clip draws nothing rather than a placeholder or a last good frame, so captures cannot depend on decode history, and decode failures flow through `VideoFailures` while the director reports only `Ended` and unknown-id `Failed`; there is no debug-overlay video panel; the sound track is a directed stream from a `PcmSource` through the existing `Mixer` (with `Box<dyn AudioBackend>` forwarding and `DirectedCmd::Start` for recording) rather than a sidecar player, so buses, volumes, effects and the web script-processor mixer are shared; video captions live inside the existing `Captions` state and `runtime::captions::draw_on` path rather than a parallel renderer, with stored order `[sounds][video]` and the sentinel `left_ns: u64::MAX` for video; `runtime::video` is unconditional while its audio surfaces (`VideoWorker::attach_audio`/`detach_audio` and the `VideoAudio` -> `AudioPlayer` mapping, which name `audio::stream::PcmSource`) and runner captions are gated by `#[cfg(feature = "audio")]`, so the public API compiles without naming audio types when `audio` is off (the `linterna` default and web enable audio; without it frames and notices still work), and no runtime feature table is edited; SHA-256 is implemented in the `video` crate (about 120 lines, FIPS 180-4 test vectors) so provenance needs no new dependency; `ogg` 0.9.2 is the direct dependency while `lewton`'s transitive `ogg` 0.8.0 stays as it is; `ClipSpec` and `GameFrame::still` keep their signatures (`clip_frames_in`/`clip_each_in` and `GameFrame::with_videos` are the new entry points) to avoid protected test edits; struct literals in tests were checked and none need protected edits; video names and ids follow `BTreeMap` name order (`intro` 0 in the samples set; `videos` reserved); source media lives at `crates/<game>/videos/<path>` and `copy_videos` is manifest-driven; `DrawCtx::tick` is the state tick (`Session::tick_index`), and a game anchoring during `tick` uses `ctx.tick() + 1`; the test clip generator lives in `crates/video/examples/make_test_clip.rs` because `vorbis-enc` is a dev-dependency; tests read the committed `.ogv` at runtime (no `include_bytes!` of `.ogv`); and the web path self-decodes in bounded slices without a worker for this cut.

Owner decisions to confirm before or during the steps:

- Third-party unsafe: approve `oxideav-core` 0.1.44 with its 11 documented unsafe sites in the third-party arena allocator, or fund the alternative of vendoring `theora_nrp` plus `ogg_nrp` (about 10k lines, `rust-version = "1.100"` declarations lowered to 1.95) as workspace members. The contract assumes approval.
- Web single-thread decode: accept main-thread bounded-slice decode and its documented hitch risk for the first cut, with a Web Worker as a later step, or require the Worker in VP. The contract assumes the later step.
- Save/load mid-cutscene: the game's drawn frame restores from state, but audio and captions only resume when the game emits a video event after loading; accept that, or add a game hook so a loaded game can re-announce current playheads to the director.
- Windows: the README says Windows is not supported yet; the contract compile-checks the std path code and uses the Linux-style `<exe dir>/videos` layout. The owner decides when Windows becomes a packaging target and whether `xtask bundle --target windows` is added.
- Caps: 1920x1080, 256 MiB, 216,000 frames and 240 fps are the accepted limits for VP; raise them (with the memory budget and bench updated) if a game needs 4K or longer clips.
- Captions default: video captions follow `Play::captions` and `web::set_captions`, off by default like sound captions; the owner decides if cutscenes should turn caption display on by default in some games.
- Test asset in the repository: accepting a committed CC0-1.0 synthetic `.ogv` of up to 128 KiB plus a root README license line, and keeping ffmpeg validation offline only (no ffmpeg in builds or tests).
- End event shape: the engine reports the end as `VideoNotice::Ended` at the tick the game computes from `ClipMeta::ticks`, and reserves no recorded `video.end` event (a game that wants one emits its own `Event`); confirm that is enough for the "end event" requirement or add a reserved event kind in a later contract revision.
- Runtime without the `audio` feature: frames and notices work, audio and captions do not (matching the existing optional-audio design); confirm this limitation is acceptable or make `audio` non-optional in a separate gated step that edits `crates/runtime/Cargo.toml`.





