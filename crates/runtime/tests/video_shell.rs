//! VP-42: a game in a `Shell` keeps its videos; they freeze under the pause menu and stop with the run.

use fixed::{Fx, WorldPos};
use game::session::Session;
use game::video::{ClipMeta, VideoBus, VideoCmd, VideoId, VideoSet};
use game::{
    ConfigError, DrawList, Game, Inputs, Shell, ShellPhase, StateHasher, TickCtx, View, buttons,
};
use runtime::video::VideoDirector;

const fn clip(id: u16, name: &'static str) -> ClipMeta {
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
        captions: &[],
        license: "CC0-1.0",
        attribution: "x",
        sha256: "",
        bytes: 1,
    }
}

static CLIPS: [ClipMeta; 2] = [clip(0, "loop"), clip(1, "held")];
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
    fn step(&mut self, pressed: u16, down: i8) {
        let mut inputs = Inputs::default();
        inputs.players[0].buttons = pressed;
        inputs.players[0].axis[1] = down;
        self.session.step(&inputs);
        let tick = self.session.tick_index();
        self.director.after_tick(self.session.events(), tick);
    }

    fn frames(&self, after: u32) -> [Option<u32>; 2] {
        let tick = self.session.tick_index() + after;
        [A, HELD].map(|v| self.director.playhead(v, tick).map(|p| p.frame))
    }

    fn phase(&self) -> ShellPhase {
        self.session.state().phase()
    }
}

#[test]
fn clips_pause_with_the_menu_and_stop_on_quitting() {
    assert_eq!(
        Shell::<Clips>::videos().get(A).map(|c| c.name),
        Some("loop")
    );
    let mut run = Run {
        session: Session::new(0, 7, 1).unwrap(),
        director: VideoDirector::new(&SET, 60),
    };
    run.step(buttons::START, 0);
    for _ in 0..10 {
        run.step(0, 0);
    }
    run.step(buttons::START, 0);
    assert_eq!(run.phase(), ShellPhase::Paused);
    let paused = run.frames(0);
    assert_eq!(run.frames(100), paused, "frozen under the menu");
    for _ in 0..5 {
        run.step(0, 0);
    }
    assert_eq!(run.frames(0), paused);
    run.step(buttons::BACK, 0);
    assert_eq!(run.phase(), ShellPhase::Playing);
    let resumed = run.frames(10);
    assert_eq!(resumed[0], paused[0].map(|f| f + 10));
    assert_eq!(resumed[1], paused[1], "the game's own pause is kept");
    run.step(0, 0);
    run.step(buttons::BACK, 0);
    for down in [-1, 0, -1, 0] {
        run.step(0, down);
    }
    run.step(buttons::START, 0);
    assert_eq!(run.phase(), ShellPhase::Title);
    assert_eq!(run.frames(0), [None, None]);
}
