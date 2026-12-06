use fixed::{Fx, Vec2Fx, circle_vs_aabb};
use game::{Game, Inputs, PlayerInput, TickCtx, buttons};
use pong::{Phase, Pong, PongConfig, PongState};
use proptest::prelude::*;

const ONE: i32 = 65536;

fn config(extra: serde_json::Value) -> PongConfig {
    // Both paddles human, so the bot never moves them.
    let mut base = serde_json::json!({"p1": "human", "p2": "human"});
    for (k, v) in extra.as_object().unwrap() {
        base[k] = v.clone();
    }
    serde_json::from_value(base).unwrap()
}

fn fresh(extra: serde_json::Value) -> PongState {
    Pong::init(&config(extra), 1).unwrap()
}

fn unit(x: i32, y: i32) -> [i32; 2] {
    let v = Vec2Fx::new(Fx(x), Fx(y)).normalize_or_zero();
    [v.x.0, v.y.0]
}

fn tick(s: &mut PongState, inputs: &Inputs, t: u32) -> Vec<&'static str> {
    let mut ctx = TickCtx::new(1, t);
    Pong::tick(s, inputs, &mut ctx);
    ctx.events().iter().map(|e| e.kind).collect()
}

fn playing(s: &mut PongState, ball: [i32; 2], dir: [i32; 2]) {
    s.phase = Phase::Playing;
    s.ball = ball;
    s.dir = dir;
}

#[test]
fn the_ball_bounces_off_the_top_wall() {
    let mut s = fresh(serde_json::json!({}));
    playing(&mut s, [0, 8 * ONE + 6 * ONE / 10], unit(0, ONE));
    tick(&mut s, &Inputs::default(), 0);
    assert!(s.dir[1] < 0, "vertical velocity {:?}", s.dir);
    assert!(s.ball[1] < 9 * ONE);
}

fn run_until_hit(s: &mut PongState) -> bool {
    for t in 0..60 {
        if tick(s, &Inputs::default(), t).contains(&"paddle_hit") {
            return true;
        }
    }
    false
}

#[test]
fn a_centre_hit_leaves_flat_and_an_end_hit_leaves_steep() {
    // The left paddle is at x = -15, centred at y = 0.
    let mut s = fresh(serde_json::json!({}));
    playing(&mut s, [-10 * ONE, 0], unit(-ONE, 0));
    assert!(run_until_hit(&mut s));
    assert!(s.dir[0] > 0 && s.dir[1].abs() <= 2, "{:?}", s.dir);

    let mut s = fresh(serde_json::json!({}));
    playing(&mut s, [-10 * ONE, ONE + 7 * ONE / 10], unit(-ONE, 0));
    assert!(run_until_hit(&mut s));
    // At least 57 degrees from the horizontal: tan(57) is about 1.54.
    assert!(
        s.dir[0] > 0 && s.dir[1] * 100 > s.dir[0] * 154,
        "{:?}",
        s.dir
    );
    assert!(
        s.dir[1] * 100 < s.dir[0] * 175,
        "no more than 60 degrees: {:?}",
        s.dir
    );
}

#[test]
fn a_paddle_hit_raises_the_speed_up_to_the_maximum() {
    let mut s = fresh(
        serde_json::json!({"ball_speed": "10", "ball_speed_step": "3", "ball_speed_max": "12"}),
    );
    playing(&mut s, [-10 * ONE, 0], unit(-ONE, 0));
    s.speed = 10 * ONE;
    assert!(run_until_hit(&mut s));
    assert_eq!(s.speed, 12 * ONE);
}

#[test]
fn a_goal_scores_for_the_other_side_and_serves_after_the_delay() {
    let mut s = fresh(serde_json::json!({"serve_delay_ticks": 5}));
    // Past the left paddle: the right player scores, and the ball serves toward the left.
    playing(&mut s, [-16 * ONE - ONE / 10, 6 * ONE], unit(-ONE, 0));
    let events = tick(&mut s, &Inputs::default(), 0);
    assert_eq!(events, ["score"]);
    assert_eq!(s.scores, [0, 1]);
    assert_eq!(s.ball, [0, 0]);
    assert!(matches!(s.phase, Phase::Serving { ticks_left: 5 }));
    for t in 1..=5 {
        assert!(matches!(s.phase, Phase::Serving { .. }), "tick {t}");
        tick(&mut s, &Inputs::default(), t);
    }
    assert_eq!(s.phase, Phase::Playing);
    assert!(
        s.dir[0] < 0,
        "serves toward the conceding player: {:?}",
        s.dir
    );
    assert!(
        s.dir[1].abs() * 100 <= s.dir[0].abs() * 58,
        "within 30 degrees"
    );
}

#[test]
fn the_winning_score_ends_the_game_and_start_restarts_it() {
    let mut s = fresh(serde_json::json!({"win_score": 2}));
    s.scores = [1, 0];
    playing(&mut s, [15 * ONE + ONE, 0], unit(ONE, 0));
    let events = tick(&mut s, &Inputs::default(), 0);
    assert_eq!(events, ["score", "win"]);
    assert_eq!(s.phase, Phase::Won { winner: 0 });
    tick(&mut s, &Inputs::default(), 1);
    assert_eq!(s.phase, Phase::Won { winner: 0 });
    let mut start = Inputs::default();
    start.players[1] = PlayerInput {
        axis: [0, 0],
        buttons: buttons::START,
    };
    tick(&mut s, &start, 2);
    assert_eq!(s.scores, [0, 0]);
    assert!(matches!(s.phase, Phase::Serving { .. }));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// Review Focus 1: a fast ball never ends a tick inside a paddle, and never crosses its centre line through it.
    #[test]
    fn the_ball_never_tunnels_or_sticks(
        dx in 8192i32..=ONE,
        dy in -ONE..=ONE,
        speed in (12 * ONE)..=(30 * ONE),
        by in -(3 * ONE / 2)..=(3 * ONE / 2),
        py in -(6 * ONE)..=(6 * ONE),
        bx in (9 * ONE)..=(14 * ONE),
    ) {
        let mut s = fresh(serde_json::json!({"ball_speed_max": "30"}));
        s.paddle_y = [0, py];
        s.speed = speed;
        playing(&mut s, [bx, py + by], unit(dx, dy));
        let paddle = fixed::Aabb::from_center(
            Vec2Fx::new(Fx(15 * ONE), Fx(py)),
            Vec2Fx::new(Fx(ONE / 4), Fx(3 * ONE / 2)),
        );
        for t in 0..40 {
            let before = s.ball;
            tick(&mut s, &Inputs::default(), t);
            if s.phase != Phase::Playing { break; }
            let ball = Vec2Fx::new(Fx(s.ball[0]), Fx(s.ball[1]));
            if let Some(c) = circle_vs_aabb(ball, Fx(19661), &paddle) {
                prop_assert!(c.depth.0 <= 8, "inside the paddle by {} at tick {t}", c.depth.0);
            }
            // Crossing the paddle's centre line is only allowed above or below the paddle (a ball that goes
            // around it, off a wall, may legitimately end up behind it later).
            if before[0] <= 15 * ONE && s.ball[0] > 15 * ONE {
                prop_assert!((s.ball[1] - py).abs() > 3 * ONE / 2, "passed through at tick {t}: {:?}", s.ball);
            }
        }
    }
}
