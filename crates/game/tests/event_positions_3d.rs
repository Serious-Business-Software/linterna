use fixed::{Fx, WorldPos3};
use game::replay::load_game_replay;
use game::repro::BugBundle;
use game::session::Session;
use game::{ConfigError, Game, Inputs, Shell, StateHasher, TickCtx, buttons};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct SoundState {
    emitted: u32,
}

struct ThreeDSoundGame;

impl Game for ThreeDSoundGame {
    const NAME: &'static str = "three_d_sound_test";
    const TICK_RATE: u32 = 60;
    type Config = ();
    type State = SoundState;

    fn init(_: &(), _: u32) -> Result<Self::State, ConfigError> {
        Ok(SoundState::default())
    }

    fn tick(state: &mut Self::State, inputs: &Inputs, ctx: &mut TickCtx) {
        if inputs.players[0].buttons != 0 {
            let pos = WorldPos3::from_units(Fx::from_int(4), Fx::from_int(2), Fx::from_int(-9));
            ctx.emit_at_3d("boom", 1, 0, pos);
            state.emitted += 1;
        }
    }

    fn hash(state: &Self::State, h: &mut StateHasher) {
        h.write_u32(state.emitted);
    }
}

struct OuterGame;

impl Game for OuterGame {
    const NAME: &'static str = "outer_sound_wrapper";
    const TICK_RATE: u32 = 60;
    type Config = ();
    type State = <Shell<ThreeDSoundGame> as Game>::State;

    fn init(_: &(), seed: u32) -> Result<Self::State, ConfigError> {
        Shell::<ThreeDSoundGame>::init(&(), seed)
    }

    fn tick(state: &mut Self::State, inputs: &Inputs, ctx: &mut TickCtx) {
        ctx.emit("outer", 0, 0);
        Shell::<ThreeDSoundGame>::tick(state, inputs, ctx);
    }

    fn hash(state: &Self::State, h: &mut StateHasher) {
        Shell::<ThreeDSoundGame>::hash(state, h);
    }
}

#[test]
fn event_positions_3d_rebases_and_truncates() {
    let mut session = Session::<OuterGame>::new((), 7, 1).unwrap();
    let enter_play = Inputs {
        players: [
            game::PlayerInput {
                buttons: buttons::START,
                ..Default::default()
            },
            Default::default(),
            Default::default(),
            Default::default(),
        ],
        ..Default::default()
    };
    let fire = Inputs {
        players: [
            game::PlayerInput {
                buttons: 1,
                ..Default::default()
            },
            Default::default(),
            Default::default(),
            Default::default(),
        ],
        ..Default::default()
    };
    session.step(&enter_play);
    assert!(session.event_positions_3d().is_empty());

    session.step(&fire);
    let expected_pos = WorldPos3::from_units(Fx::from_int(4), Fx::from_int(2), Fx::from_int(-9));
    assert_eq!(session.events()[0].kind, "outer");
    assert_eq!(session.events()[1].kind, "boom");
    assert_eq!(
        session.event_positions_3d().get(&1).map(|p| p.0),
        Some(expected_pos)
    );

    session.step(&fire);
    assert_eq!(
        session.event_positions_3d().get(&1).map(|p| p.0),
        Some(expected_pos)
    );

    let empty_sess = Session::<ThreeDSoundGame>::new((), 7, 1).unwrap();
    let empty_json = serde_json::to_string(&empty_sess.record()).unwrap();
    assert!(!empty_json.contains("event_positions_3d"));

    let replay = session.record();
    let json = serde_json::to_string(&replay).unwrap();
    assert!(json.contains("event_positions_3d"));
    let parsed = load_game_replay(&json).unwrap();
    assert_eq!(parsed, replay);

    session.seek(2).unwrap();
    let bundle = BugBundle::of(&session, None).unwrap();
    assert_eq!(
        bundle
            .replay
            .event_positions_3d
            .keys()
            .copied()
            .collect::<Vec<_>>(),
        vec![1]
    );
    assert_eq!(
        bundle.replay.event_positions_3d,
        BTreeMap::from([(1, replay.event_positions_3d[&1].clone())])
    );
}
