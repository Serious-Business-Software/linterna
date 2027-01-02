use fixed::{Fx, WorldPos};
use game::replay::{GameDivergence, GameReplay, verify, verify_detailed, verify_detailed_in};
use game::session::{Session, SessionError};
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View};
use serde_json::json;

struct Counter;

impl Game for Counter {
    type Config = u32;
    type State = u32;
    const NAME: &'static str = "counter";
    const TICK_RATE: u32 = 60;

    fn init(config: &u32, _: u32) -> Result<u32, ConfigError> {
        Ok(*config)
    }

    fn tick(state: &mut u32, _: &Inputs, ctx: &mut TickCtx) {
        *state += 1;
        ctx.emit("private", 7, 42);
        ctx.emit("second", 8, 43);
    }

    fn hash(state: &u32, h: &mut StateHasher) {
        h.write_u32(*state);
    }

    fn draw(_: &u32, _: &mut DrawList) {}

    fn view(_: &u32) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(9),
        }
    }
}

fn recording() -> GameReplay {
    let mut session = Session::<Counter>::new(0, 1, 60).unwrap();
    session.step(&Inputs::default());
    session.step(&Inputs::default());
    session.record()
}

#[test]
fn first_difference_is_portable() {
    let mut r = recording();
    assert_eq!(verify_detailed::<Counter>(&r).unwrap(), None);
    let actual = r.hashes[1].clone();
    r.hashes[1] = r.hashes[0].clone();
    r.events[1].clear();
    let detail = verify_detailed::<Counter>(&r).unwrap().unwrap();
    assert_eq!(
        serde_json::to_value(detail).unwrap(),
        json!({"what":"hash","tick":1,"expected":r.hashes[0],"actual":actual})
    );
    assert_eq!(
        verify::<Counter>(&r).unwrap(),
        Some(GameDivergence {
            tick: 1,
            what: "hash"
        })
    );
    r.events[0][1].value += 1;
    let earlier = verify_detailed_in::<Counter>(&r, &Default::default())
        .unwrap()
        .unwrap();
    assert_eq!(
        serde_json::to_value(earlier).unwrap(),
        json!({"what":"events","tick":0,"index":1})
    );
    assert_eq!(
        verify::<Counter>(&r).unwrap(),
        Some(GameDivergence {
            tick: 0,
            what: "events"
        })
    );
}

#[test]
fn unequal_event_lengths_and_invalid_recordings_are_distinct() {
    for index in [1, 2] {
        let mut r = recording();
        if index == 1 {
            r.events[0].pop();
        } else {
            let extra = r.events[0][0].clone();
            r.events[0].push(extra);
        }
        let detail = verify_detailed::<Counter>(&r).unwrap().unwrap();
        assert_eq!(
            serde_json::to_value(detail).unwrap(),
            json!({"what":"events","tick":0,"index":index})
        );
    }
    let mut invalid = recording();
    invalid.events.pop();
    assert!(matches!(
        verify_detailed::<Counter>(&invalid),
        Err(SessionError::Parse(_))
    ));
}
