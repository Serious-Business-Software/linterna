//! Video captions follow the Shell phase while sound captions stay available.

use fixed::{Fx, WorldPos};
use game::session::Session;
use game::video::{CaptionCue, ClipMeta, VideoBus, VideoCmd, VideoId, VideoSet};
use game::{
    ConfigError, DrawList, Game, Inputs, Shell, ShellPhase, StateHasher, TickCtx, View, buttons,
};
use runtime::video::VideoDirector;

const fn clip(id: u16, name: &'static str, captions: &'static [CaptionCue]) -> ClipMeta {
    ClipMeta {
        id: VideoId(id),
        name,
        file: "a.ogv",
        width: 320,
        height: 180,
        fps_num: 60,
        fps_den: 1,
        frames: 600,
        audio_rate: 48_000,
        audio_channels: 2,
        audio_frames: 480_000,
        bus: VideoBus::Music,
        volume: 255,
        captions,
        license: "CC0-1.0",
        attribution: "x",
        sha256: "",
        bytes: 1,
    }
}

static CLIPS: [ClipMeta; 2] = [
    clip(
        0,
        "loop",
        &[CaptionCue {
            from: 0,
            to: 600,
            text: "loop",
        }],
    ),
    clip(
        1,
        "held",
        &[CaptionCue {
            from: 0,
            to: 600,
            text: "held",
        }],
    ),
];
static SET: VideoSet = VideoSet::new(&CLIPS);
const A: VideoId = VideoId(0);
const HELD: VideoId = VideoId(1);

/// Starts both clips on its first tick and pauses the second one itself.
struct Clips;

impl Game for Clips {
    type Config = u32;
    type State = u32;
    const NAME: &'static str = "Clips";
    const TICK_RATE: u32 = 60;

    fn init(_: &u32, _: u32) -> Result<u32, ConfigError> {
        Ok(0)
    }

    fn tick(state: &mut u32, _: &Inputs, ctx: &mut TickCtx) {
        if *state == 0 {
            for video in [A, HELD] {
                ctx.video(VideoCmd::Play {
                    video,
                    looping: true,
                });
            }
        } else if *state == 1 {
            ctx.video(VideoCmd::Pause { video: HELD });
        }
        *state += 1;
    }

    fn videos() -> &'static VideoSet {
        &SET
    }

    fn hash(state: &u32, h: &mut StateHasher) {
        h.write_u32(*state);
    }

    fn draw(_: &u32, _: &mut DrawList) {}

    fn view(_: &u32) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::from_int(60),
        }
    }
}

struct Run {
    session: Session<Shell<Clips>>,
    director: VideoDirector,
}

impl Run {
    fn step(&mut self, pressed: u16, down: i8) -> Vec<String> {
        let mut inputs = Inputs::default();
        inputs.players[0].buttons = pressed;
        inputs.players[0].axis[1] = down;
        self.session.step(&inputs);
        let tick = self.session.tick_index();
        self.director
            .after_tick(self.session.events(), tick)
            .captions
    }

    fn phase(&self) -> ShellPhase {
        self.session.state().phase()
    }
}

#[test]
fn shell_menus_hide_video_captions_but_keep_sound_captions() {
    let mut run = Run {
        session: Session::new(0, 7, 1).unwrap(),
        director: VideoDirector::new(&SET, 60),
    };
    let mut captions = audio::captions::Captions::default();
    captions.push_line("footsteps".into(), None);
    let mut lines = |run: &mut Run, pressed, down| {
        let video = run.step(pressed, down);
        if let Some(target) = runtime::captions::video_target::<Shell<Clips>>(
            Some(&mut captions),
            run.session.state(),
        ) {
            target.set_video(&video);
        }
        runtime::captions::audio_lines::<Shell<Clips>>(&captions, run.session.state())
    };

    run.step(buttons::START, 0);
    run.step(0, 0);
    assert_eq!(lines(&mut run, 0, 0), ["footsteps", "loop", "held"]);

    assert_eq!(lines(&mut run, buttons::START, 0), ["footsteps"]);
    assert_eq!(run.phase(), ShellPhase::Paused);
    run.step(0, -1);
    assert_eq!(lines(&mut run, buttons::START, 0), ["footsteps"]);
    assert_eq!(run.phase(), ShellPhase::Settings);

    assert_eq!(lines(&mut run, buttons::BACK, 0), ["footsteps"]);
    assert_eq!(run.phase(), ShellPhase::Paused);
    run.step(0, 0);
    assert_eq!(
        lines(&mut run, buttons::BACK, 0),
        ["footsteps", "loop", "held"]
    );
    assert_eq!(run.phase(), ShellPhase::Playing);
}

#[test]
fn a_full_video_caption_block_does_not_hide_menu_sound_captions() {
    let mut run = Run {
        session: Session::new(0, 7, 1).unwrap(),
        director: VideoDirector::new(&SET, 60),
    };
    run.step(buttons::START, 0);
    run.step(0, 0);
    run.step(buttons::BACK, 0);
    assert_eq!(run.phase(), ShellPhase::Paused);

    let mut captions = audio::captions::Captions::default();
    let video = ["first".into(), "second".into(), "third".into()];
    captions.set_video(&video);
    if let Some(target) =
        runtime::captions::video_target::<Shell<Clips>>(Some(&mut captions), run.session.state())
    {
        target.set_video(&video);
    }
    captions.push_line("menu sound".into(), None);

    assert_eq!(
        runtime::captions::audio_lines::<Shell<Clips>>(&captions, run.session.state()),
        ["menu sound"]
    );
}
