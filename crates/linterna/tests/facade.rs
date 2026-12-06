//! A whole game written against `linterna::prelude` alone replays the same way every time.

use linterna::prelude::*;

#[derive(serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
struct DotConfig {
    speed: i32,
}

#[derive(Clone, serde::Serialize)]
struct Dot {
    #[serde(with = "linterna::game::serde_pos")]
    pos: WorldPos,
    speed: i32,
    jitter: u32,
}

struct DotGame;

impl Game for DotGame {
    type Config = DotConfig;
    type State = Dot;
    const NAME: &'static str = "dot";
    const TICK_RATE: u32 = 60;

    fn init(config: &DotConfig, _seed: u32) -> Result<Dot, ConfigError> {
        if config.speed <= 0 {
            return Err(ConfigError::Invalid {
                field: "speed".into(),
                problem: "must be positive".into(),
            });
        }
        Ok(Dot {
            pos: WorldPos::from_units(Fx::from_int(0), Fx::from_int(0)),
            speed: config.speed,
            jitter: 0,
        })
    }

    fn tick(state: &mut Dot, inputs: &Inputs, ctx: &mut TickCtx) {
        let axis = inputs.players[0].axis;
        let step = Vec2Fx::new(
            Fx::from_int(state.speed).mul(Fx::from_int(i32::from(axis[0]))),
            Fx::from_int(state.speed).mul(Fx::from_int(i32::from(axis[1]))),
        );
        state.pos = state.pos.offset(step);
        state.jitter = state.jitter.wrapping_add(ctx.rand(0, 0) % 7);
    }

    fn hash(state: &Dot, h: &mut StateHasher) {
        h.write_pos(state.pos);
        h.write_u32(state.jitter);
    }

    fn draw(state: &Dot, out: &mut DrawList) {
        out.push(
            1,
            false,
            DrawItem::Circle {
                center: state.pos,
                radius: Fx::from_int(1),
                color: Color::White,
            },
        );
    }

    fn view(state: &Dot) -> View {
        View {
            center: state.pos,
            half_height: Fx::from_int(10),
        }
    }
}

fn right() -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0] = PlayerInput {
        axis: [1, 0],
        buttons: 0,
    };
    inputs
}

fn play(seed: u32, ticks: u32) -> Session<DotGame> {
    let mut session = Session::<DotGame>::new(DotConfig { speed: 2 }, seed, 60).unwrap();
    for _ in 0..ticks {
        session.step(&right());
    }
    session
}

#[test]
fn a_prelude_only_game_moves_and_replays_identically() {
    let a = play(5, 30);
    let b = play(5, 30);
    assert_eq!(a.hash(), b.hash());
    assert_eq!(a.tick_index(), 30);
    let origin = WorldPos::from_units(Fx::from_int(0), Fx::from_int(0));
    let x = origin.delta_to(a.state().pos).x;
    assert_eq!(x, Fx::from_int(60));
}

#[test]
fn a_bad_config_is_refused_by_name() {
    let error = Session::<DotGame>::new(DotConfig { speed: 0 }, 1, 60)
        .err()
        .unwrap();
    assert!(error.to_string().contains("speed"));
}

#[test]
fn the_engine_crates_are_reachable_through_the_facade() {
    let tag: linterna::locale::Locale = "pt-BR".parse().unwrap();
    assert_eq!(tag.region(), Some("BR"));
    assert_eq!(linterna::fixed::Fx::ONE, Fx::from_int(1));
}
