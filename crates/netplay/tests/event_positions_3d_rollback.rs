use fixed::{Fx, WorldPos3};
use game::session::Session;
use game::{ConfigError, Game, Inputs, StateHasher, TickCtx};
use netplay::start::{DEFAULT_CHECKSUM_EVERY, PROTOCOL_VERSION};
use netplay::{
    Fingerprint, InputScript, MatchStart, PeerId, Roster, SlotInput, Timeline, merge, sync_test,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct TwoPlayer3dState {
    pos: [[i32; 3]; 2],
}

struct Step3dGame;

impl Game for Step3dGame {
    const NAME: &'static str = "step_3d_rollback_test";
    const TICK_RATE: u32 = 60;
    const NETPLAY: game::Netplay = game::Netplay::players(2, 2);
    type Config = ();
    type State = TwoPlayer3dState;

    fn init(_: &(), _: u32) -> Result<Self::State, ConfigError> {
        Ok(TwoPlayer3dState::default())
    }

    fn tick(state: &mut Self::State, inputs: &Inputs, ctx: &mut TickCtx) {
        for slot in 0..2 {
            let dx = i32::from(inputs.players[slot].axis[0]);
            let dz = i32::from(inputs.players[slot].axis[1]);
            if dx != 0 || dz != 0 {
                state.pos[slot][0] += dx;
                state.pos[slot][2] += dz;
                let world = WorldPos3::from_units(
                    Fx::from_int(state.pos[slot][0]),
                    Fx::from_int(slot as i32 + 1),
                    Fx::from_int(state.pos[slot][2]),
                );
                ctx.emit_at_3d("step", slot as u32, 0, world);
            }
        }
    }

    fn hash(state: &Self::State, h: &mut StateHasher) {
        for p in state.pos {
            for c in p {
                h.write_i32(c);
            }
        }
    }
}

#[test]
fn event_positions_3d_survive_a_rollback() {
    let host = PeerId(1);
    let roster = Roster::start(host, &[(host, 2)]).unwrap();
    let start = MatchStart {
        match_id: 0,
        game: Step3dGame::NAME.to_string(),
        config: serde_json::Value::Null,
        seed: 11,
        launch: None,
        roster,
        input_delay: 0,
        prediction: 10,
        checksum_every: DEFAULT_CHECKSUM_EVERY,
        fingerprint: Fingerprint::default(),
        protocol: PROTOCOL_VERSION,
    };
    let mut tl = Timeline::<Step3dGame>::new(&start, 0).unwrap();
    let mut plain = Session::<Step3dGame>::new((), 11, u32::MAX).unwrap();

    let p0 = SlotInput {
        player: game::PlayerInput {
            axis: [1, 0],
            ..Default::default()
        },
        ..Default::default()
    };
    let p1_late = SlotInput {
        player: game::PlayerInput {
            axis: [0, -1],
            ..Default::default()
        },
        ..Default::default()
    };

    for tick in 0..8u32 {
        tl.add_input(0, tick, p0).unwrap();
        tl.advance_to(tick + 1, &mut |_| Vec::new());
    }
    for tick in 0..8u32 {
        let s1 = if tick == 0 {
            SlotInput::default()
        } else {
            p1_late
        };
        tl.add_input(1, tick, s1).unwrap();
    }
    tl.advance_to(8, &mut |_| Vec::new());
    assert!(
        tl.stats().rollbacks > 0,
        "expected a rollback on late remote input"
    );

    let confirmed = tl.take_confirmed_events();
    assert_eq!(confirmed.len(), 8);
    for (tick, ev_at) in confirmed.iter().enumerate() {
        let s1 = if tick == 0 {
            SlotInput::default()
        } else {
            p1_late
        };
        let (merged, _) = merge(
            &[p0, s1, SlotInput::default(), SlotInput::default()],
            0b0011,
        );
        plain.step(&merged);
        assert_eq!(ev_at.events, plain.events());
        assert_eq!(ev_at.positions_3d, *plain.event_positions_3d());
    }

    let tl_replay = tl.record().unwrap();
    let plain_replay = plain.record();
    assert_eq!(
        tl_replay.event_positions_3d,
        plain_replay.event_positions_3d
    );
    assert!(!tl_replay.event_positions_3d.is_empty());

    let script = InputScript::new(42);
    assert_eq!(
        sync_test::<Step3dGame>(serde_json::Value::Null, 11, 16, 4, &script),
        Ok(())
    );
}
