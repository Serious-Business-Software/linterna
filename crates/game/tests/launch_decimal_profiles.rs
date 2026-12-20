//! Decimal numbers in a profile (E4 review fix): a launched session starts from exactly the context its replay
//! reads back, so verifying the replay never diverges on a number JSON does not round-trip exactly.

use game::launch::{Capabilities, LaunchContext};
use game::replay::{load_game_replay, verify};
use game::session::Session;
use game::{ConfigError, DrawList, Fx, Game, Inputs, StateHasher, TickCtx, View, WorldPos};
use serde_json::json;

/// Hashes the bits of every number in its profile, so any difference shows.
struct Floats;

impl Game for Floats {
    type Config = u32;
    type State = Vec<u64>;
    const NAME: &'static str = "floats";
    const TICK_RATE: u32 = 60;
    const LAUNCH_CONTEXT: bool = true;

    fn init(config: &u32, seed: u32) -> Result<Vec<u64>, ConfigError> {
        Floats::init_launched(config, seed, &LaunchContext::default())
    }

    fn init_launched(_: &u32, _: u32, l: &LaunchContext) -> Result<Vec<u64>, ConfigError> {
        let numbers = l
            .profile
            .as_ref()
            .and_then(|p| p.as_array().cloned())
            .unwrap_or_default();
        Ok(numbers
            .iter()
            .filter_map(|n| n.as_f64())
            .map(f64::to_bits)
            .collect())
    }

    fn tick(_: &mut Vec<u64>, _: &Inputs, _: &mut TickCtx) {}

    fn hash(state: &Vec<u64>, h: &mut StateHasher) {
        for bits in state {
            h.write_u32(*bits as u32);
            h.write_u32((*bits >> 32) as u32);
        }
    }

    fn draw(_: &Vec<u64>, _: &mut DrawList) {}

    fn view(_: &Vec<u64>) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::ONE,
        }
    }
}

/// Numbers spread over every exponent and mantissa pattern, from a fixed generator.
fn awkward_numbers() -> Vec<f64> {
    let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut out = vec![
        0.1 + 0.2,
        1.0 / 3.0,
        2.2250738585072014e-308,
        4.9e-324,
        1.7976931348623157e308,
    ];
    while out.len() < 4000 {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        let n = f64::from_bits(x);
        if n.is_finite() {
            out.push(n);
        }
    }
    out
}

#[test]
fn a_replay_of_a_session_with_decimal_numbers_verifies() {
    let context = LaunchContext {
        date: None,
        capabilities: Capabilities::none(),
        entry: 0,
        profile: Some(json!(awkward_numbers())),
        saves: Vec::new(),
    };
    let mut session = Session::<Floats>::launched(0, 1, context, 60).unwrap();
    session.step(&Inputs::default());
    let text = serde_json::to_string(&session.record()).unwrap();
    let replay = load_game_replay(&text).unwrap();
    assert_eq!(
        replay.launch.as_ref(),
        session.launch(),
        "the live context is what the replay reads"
    );
    assert!(
        verify::<Floats>(&replay).unwrap().is_none(),
        "the replay diverged"
    );
    let again = Session::<Floats>::from_replay(&replay, 60).unwrap();
    assert_eq!(
        again.state(),
        Session::<Floats>::from_replay(&replay, 60).unwrap().state()
    );
    assert_eq!(
        again.hash(),
        Session::<Floats>::launched(0, 1, replay.launch.clone().unwrap(), 60)
            .unwrap()
            .hash()
    );
}
