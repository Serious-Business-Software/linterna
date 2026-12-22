//! VP-31a: a game with video opens the sound device even without an audio config, so its clips are heard and
//! captioned.

use linterna::prelude::*;

static CLIPS: [ClipMeta; 1] = [ClipMeta {
    id: VideoId(0),
    name: "intro",
    file: "intro.ogv",
    width: 320,
    height: 180,
    fps_num: 24,
    fps_den: 1,
    frames: 48,
    audio_rate: 48_000,
    audio_channels: 2,
    audio_frames: 96_000,
    bus: VideoBus::Music,
    volume: 255,
    captions: &[],
    license: "CC0-1.0",
    attribution: "Linterna",
    sha256: "7e4ccc98840e19bf290c37d70a0969c2fc086b52c30e2ac4ae0b5113d4a6d277",
    bytes: 25_476,
}];
static SET: VideoSet = VideoSet::new(&CLIPS);
static NONE: VideoSet = VideoSet::EMPTY;

struct Screen<const VIDEO: bool>;

impl<const VIDEO: bool> Game for Screen<VIDEO> {
    type Config = ();
    type State = ();
    const NAME: &'static str = "video-audio-test";
    const TICK_RATE: u32 = 60;

    fn init(_: &(), _seed: u32) -> Result<(), ConfigError> {
        Ok(())
    }
    fn tick(_: &mut (), _: &Inputs, _: &mut TickCtx) {}
    fn hash(_: &(), _: &mut StateHasher) {}
    fn draw(_: &(), _: &mut DrawList) {}
    fn view(_: &()) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(9),
        }
    }
    fn videos() -> &'static VideoSet {
        if VIDEO { &SET } else { &NONE }
    }
}

#[test]
fn only_a_game_with_video_or_sounds_opens_the_sound_device() {
    assert!(linterna::play::<Screen<true>>(()).opens_audio());
    assert!(!linterna::play::<Screen<false>>(()).opens_audio());
    let sounds = linterna::Sounds::new("{}");
    assert!(
        linterna::play::<Screen<false>>(())
            .sounds(sounds)
            .opens_audio()
    );
    assert!(
        linterna::Sounds::new("{}")
            .player(linterna::audio::NullBackend::recording())
            .is_ok()
    );
}
