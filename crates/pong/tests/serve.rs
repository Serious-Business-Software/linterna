use game::{Game, Inputs, TickCtx};
use pong::{Phase, Pong, PongConfig};

fn fresh(extra: serde_json::Value) -> pong::PongState {
    let cfg: PongConfig = serde_json::from_value(extra).unwrap();
    Pong::init(&cfg, 1).unwrap()
}

#[test]
fn the_ball_serves_toward_the_chosen_side_within_30_degrees_after_the_delay() {
    for toward in [-1, 1] {
        let mut s = fresh(serde_json::json!({"serve_delay_ticks": 5}));
        s.serve_toward = toward;
        for t in 0..4 {
            assert!(matches!(s.phase, Phase::Serving { .. }), "tick {t}");
            Pong::tick(&mut s, &Inputs::default(), &mut TickCtx::new(1, t));
        }
        assert!(matches!(s.phase, Phase::Serving { ticks_left: 1 }));
        Pong::tick(&mut s, &Inputs::default(), &mut TickCtx::new(1, 4));
        assert_eq!(s.phase, Phase::Playing);
        assert_eq!(s.dir[0].signum(), toward);
        assert!(s.dir[1].abs() * 100 <= s.dir[0].abs() * 58, "{:?}", s.dir);
    }
}
