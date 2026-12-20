//! The recorded video commands: the six reserved events round trip, bad values are refused, they record and
//! replay, and `DrawCtx.tick` is the state tick.

use std::sync::atomic::{AtomicU32, Ordering};

use game::progress::DrawCtx;
use game::replay;
use game::session::Session;
use game::video::{MAX_VIDEO_FRAMES, VIDEO_EVENT_KINDS, VideoCmd, VideoId};
use game::{ConfigError, DrawList, Event, Game, Inputs, StateHasher, TickCtx, View, buttons};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

static DRAWN_TICK: AtomicU32 = AtomicU32::new(u32::MAX);

#[derive(Serialize, Deserialize, JsonSchema)]
struct ScriptConfig {
    /// Carried in the replay only; the state does not hold it, so the hash is the same with and without the
    /// pressed button that makes the game emit its video commands.
    labelled: bool,
}

#[derive(Clone, Serialize)]
struct ScriptState {
    ticks: u32,
}

struct Script;

impl Game for Script {
    type Config = ScriptConfig;
    type State = ScriptState;
    const NAME: &'static str = "video_commands_test";
    const TICK_RATE: u32 = 60;

    fn init(_config: &ScriptConfig, _seed: u32) -> Result<ScriptState, ConfigError> {
        Ok(ScriptState { ticks: 0 })
    }

    fn tick(state: &mut ScriptState, inputs: &Inputs, ctx: &mut TickCtx) {
        state.ticks += 1;
        if inputs.players[0].buttons & buttons::ACTION == 0 {
            return;
        }
        let command = match state.ticks {
            1 => VideoCmd::Play {
                video: VideoId(0),
                looping: true,
            },
            2 => VideoCmd::Pause { video: VideoId(0) },
            3 => VideoCmd::Resume { video: VideoId(0) },
            4 => VideoCmd::Seek {
                video: VideoId(1),
                frame: 1_234,
            },
            5 => VideoCmd::Volume {
                video: VideoId(2),
                volume: 200,
            },
            6 => VideoCmd::Stop { video: VideoId(3) },
            _ => return,
        };
        ctx.video(command);
    }

    fn hash(state: &ScriptState, h: &mut StateHasher) {
        h.write_u32(state.ticks);
    }

    fn draw(_state: &ScriptState, _out: &mut DrawList) {}

    fn draw_with(state: &ScriptState, ctx: &DrawCtx, out: &mut DrawList) {
        DRAWN_TICK.store(ctx.tick, Ordering::SeqCst);
        Self::draw(state, out);
    }

    fn view(_state: &ScriptState) -> View {
        View {
            center: fixed::WorldPos::from_units(fixed::Fx::ZERO, fixed::Fx::ZERO),
            half_height: fixed::Fx::from_int(9),
        }
    }
}

const ALL: [VideoCmd; 6] = [
    VideoCmd::Play {
        video: VideoId(0),
        looping: true,
    },
    VideoCmd::Pause { video: VideoId(0) },
    VideoCmd::Resume { video: VideoId(0) },
    VideoCmd::Seek {
        video: VideoId(1),
        frame: 1_234,
    },
    VideoCmd::Volume {
        video: VideoId(2),
        volume: 200,
    },
    VideoCmd::Stop { video: VideoId(3) },
];

#[test]
fn all_six_commands_round_trip_through_their_events() {
    assert_eq!(
        VIDEO_EVENT_KINDS,
        [
            "video.play",
            "video.pause",
            "video.resume",
            "video.stop",
            "video.seek",
            "video.volume"
        ]
    );
    let expected_kinds = [
        "video.play",
        "video.pause",
        "video.resume",
        "video.seek",
        "video.volume",
        "video.stop",
    ];
    for (i, cmd) in ALL.into_iter().enumerate() {
        assert_eq!(cmd.kind(), expected_kinds[i], "command {i}");
        let event = cmd.event();
        assert_eq!(event.kind, cmd.kind());
        assert_eq!(event.id, cmd.id());
        assert_eq!(event.value, cmd.value());
        assert_eq!(VideoCmd::from_event(event), Some(cmd), "command {i}");
    }
    for looping in [false, true] {
        let cmd = VideoCmd::Play {
            video: VideoId(65_535),
            looping,
        };
        assert_eq!(cmd.id(), 65_535);
        assert_eq!(cmd.value(), i32::from(looping));
        assert_eq!(VideoCmd::from_event(cmd.event()), Some(cmd));
    }
    for frame in [0u32, 1, 47, MAX_VIDEO_FRAMES - 1] {
        let cmd = VideoCmd::Seek {
            video: VideoId(7),
            frame,
        };
        assert_eq!(cmd.value(), frame as i32);
        assert_eq!(VideoCmd::from_event(cmd.event()), Some(cmd));
    }
    for volume in [0u8, 1, 128, 255] {
        let cmd = VideoCmd::Volume {
            video: VideoId(9),
            volume,
        };
        assert_eq!(cmd.value(), i32::from(volume));
        assert_eq!(VideoCmd::from_event(cmd.event()), Some(cmd));
    }
    for cmd in [
        VideoCmd::Pause { video: VideoId(1) },
        VideoCmd::Resume { video: VideoId(1) },
        VideoCmd::Stop { video: VideoId(1) },
    ] {
        assert_eq!(cmd.value(), 0);
        assert_eq!(VideoCmd::from_event(cmd.event()), Some(cmd));
    }
}

fn refused(kind: &'static str, id: u32, value: i32) -> bool {
    VideoCmd::from_event(Event { kind, id, value }).is_none()
}

#[test]
fn bad_values_are_refused() {
    assert!(refused("video.play", 0, 2));
    assert!(refused("video.play", 0, -1));
    assert!(refused("video.play", 0, 255));
    assert!(refused("video.play", 65_536, 0));
    assert!(refused("video.seek", 0, MAX_VIDEO_FRAMES as i32));
    assert!(refused("video.seek", 0, MAX_VIDEO_FRAMES as i32 + 1));
    assert!(refused("video.seek", 0, -1));
    assert!(refused("video.seek", 65_536, 0));
    assert!(refused("video.volume", 0, 256));
    assert!(refused("video.volume", 0, -1));
    assert!(refused("video.volume", 65_536, 0));
    for kind in ["video.pause", "video.resume", "video.stop"] {
        assert!(refused(kind, 0, 1), "{kind} with a value");
        assert!(refused(kind, 0, -1), "{kind} with a negative value");
        assert!(refused(kind, 65_536, 0), "{kind} with a bad id");
        assert!(!refused(kind, 0, 0));
    }
    for kind in ["hit", "video.foo", "video.", "", "play"] {
        assert!(refused(kind, 0, 0), "{kind}");
    }
    assert_eq!(
        VideoCmd::from_event(Event {
            kind: "video.play",
            id: 65_535,
            value: 1
        }),
        Some(VideoCmd::Play {
            video: VideoId(65_535),
            looping: true
        })
    );
}

#[test]
fn the_default_game_has_no_videos() {
    assert!(Script::videos().is_empty());
    assert_eq!(Script::videos().len(), 0);
    assert!(Script::videos().iter().next().is_none());
}

fn pressed() -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0].buttons = buttons::ACTION;
    inputs
}

fn run(emitting: bool, ticks: u32) -> Session<Script> {
    let mut session = Session::<Script>::new(ScriptConfig { labelled: true }, 5, 60).unwrap();
    for _ in 0..ticks {
        session.step(&if emitting {
            pressed()
        } else {
            Inputs::default()
        });
    }
    session
}

#[test]
fn commands_are_recorded_as_events_and_the_replay_verifies() {
    let mut session = Session::<Script>::new(ScriptConfig { labelled: true }, 5, 60).unwrap();
    let mut seen = Vec::new();
    for _ in 0..8 {
        session.step(&pressed());
        for event in session.events() {
            seen.push((session.tick_index(), event.kind, event.id, event.value));
        }
    }
    assert_eq!(
        seen,
        [
            (1, "video.play", 0, 1),
            (2, "video.pause", 0, 0),
            (3, "video.resume", 0, 0),
            (4, "video.seek", 1, 1_234),
            (5, "video.volume", 2, 200),
            (6, "video.stop", 3, 0),
        ]
    );
    let replay = session.record();
    assert_eq!(replay.events.len(), 8, "one entry per tick");
    assert_eq!(replay.events[0][0].kind, "video.play");
    assert_eq!(replay.events[0][0].id, 0);
    assert_eq!(replay.events[0][0].value, 1);
    assert_eq!(replay.events[3][0].kind, "video.seek");
    assert_eq!(replay.events[3][0].value, 1_234);
    assert!(replay.events[6].is_empty());
    let divergence = replay::verify::<Script>(&replay).unwrap();
    assert!(divergence.is_none(), "the replay verifies: {divergence:?}");
    let mut replayed = Session::<Script>::from_replay(&replay, 60).unwrap();
    for inputs in &replay.inputs {
        replayed.step(inputs);
    }
    assert_eq!(replayed.hash(), session.hash());
    assert_eq!(replayed.tick_index(), session.tick_index());
}

#[test]
fn video_events_leave_the_state_hash_unchanged() {
    let with = run(true, 12);
    let without = run(false, 12);
    assert_eq!(
        with.hash(),
        without.hash(),
        "video events are presentation only"
    );
    let replay_with = with.record();
    let replay_without = without.record();
    assert_eq!(
        replay_with.events.iter().map(Vec::len).sum::<usize>(),
        6,
        "the emitting run recorded six video events"
    );
    assert_eq!(replay_without.events.iter().map(Vec::len).sum::<usize>(), 0);
    assert!(replay::verify::<Script>(&replay_with).unwrap().is_none());
    assert!(replay::verify::<Script>(&replay_without).unwrap().is_none());
}

#[test]
fn the_draw_context_tick_is_the_state_tick() {
    assert_eq!(DrawCtx::plain().tick, 0);
    DRAWN_TICK.store(u32::MAX, Ordering::SeqCst);
    let session = run(false, 3);
    assert_eq!(session.tick_index(), 3);
    let ctx = DrawCtx {
        tick: session.tick_index(),
        ..DrawCtx::plain()
    };
    let mut list = DrawList::default();
    Script::draw_with(session.state(), &ctx, &mut list);
    assert_eq!(
        DRAWN_TICK.load(Ordering::SeqCst),
        3,
        "draw saw the session tick"
    );
    let empty = run(false, 0);
    let ctx = DrawCtx {
        tick: empty.tick_index(),
        ..DrawCtx::plain()
    };
    Script::draw_with(empty.state(), &ctx, &mut list);
    assert_eq!(
        DRAWN_TICK.load(Ordering::SeqCst),
        0,
        "before any step the tick is 0"
    );
}
