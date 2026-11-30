//! Review Focus 1, harder: moving paddles, bots, shots at the paddle ends and corners, and both sides.

use fixed::{Aabb, Fx, Vec2Fx, circle_vs_aabb};
use game::{Game, Inputs, TickCtx};
use pong::{Phase, Pong, PongConfig, PongState};
use proptest::prelude::*;
use proptest::test_runner::{Config, TestRunner};
use std::cell::Cell;

const ONE: i32 = 65536;

#[derive(Clone, Debug)]
struct Case {
    right: bool,
    bx: i32,
    by: i32,
    py: i32,
    dx: i32,
    dy: i32,
    speed: i32,
    bots: bool,
    axes: Vec<[i8; 2]>,
}

fn case() -> impl Strategy<Value = Case> {
    (
        any::<bool>(),
        (9 * ONE)..=(15 * ONE + 3 * ONE / 5),
        -(2 * ONE + ONE / 20)..=(2 * ONE + ONE / 20),
        -(6 * ONE)..=(6 * ONE),
        -(ONE / 4)..=ONE,
        -ONE..=ONE,
        (12 * ONE)..=(30 * ONE),
        any::<bool>(),
        prop::collection::vec(prop::array::uniform2(-1i8..=1), 40),
    )
        .prop_map(|(right, bx, by, py, dx, dy, speed, bots, axes)| Case {
            right,
            bx,
            by,
            py,
            dx,
            dy,
            speed,
            bots,
            axes,
        })
}

fn inside(ball: [i32; 2], paddle_x: i32, paddle_y: i32) -> bool {
    (ball[0] - paddle_x).abs() < ONE / 4 && (ball[1] - paddle_y).abs() < 3 * ONE / 2
}

/// How far the ball circle sits inside a paddle, in raw units (0 when clear).
fn overlap(ball: [i32; 2], paddle_x: i32, paddle_y: i32) -> i32 {
    let paddle = Aabb::from_center(
        Vec2Fx::new(Fx(paddle_x), Fx(paddle_y)),
        Vec2Fx::new(Fx(ONE / 4), Fx(3 * ONE / 2)),
    );
    circle_vs_aabb(Vec2Fx::new(Fx(ball[0]), Fx(ball[1])), Fx(19661), &paddle)
        .map_or(0, |c| c.depth.0)
}

/// Runs one case and says whether the ball touched a paddle.
fn run(c: &Case) -> Result<bool, TestCaseError> {
    let sign = if c.right { 1 } else { -1 };
    let cfg: PongConfig = serde_json::from_value(if c.bots {
        serde_json::json!({"p1": "bot", "p2": "bot", "ball_speed_max": "30"})
    } else {
        serde_json::json!({"p1": "human", "p2": "human", "ball_speed_max": "30"})
    })
    .unwrap();
    let mut s: PongState = Pong::init(&cfg, 1).unwrap();
    let side = usize::from(c.right);
    s.paddle_y = [c.py, c.py];
    s.speed = c.speed;
    s.phase = Phase::Playing;
    s.ball = [sign * c.bx, c.py + c.by];
    let d = Vec2Fx::new(Fx(sign * c.dx), Fx(c.dy)).normalize_or_zero();
    s.dir = [d.x.0, d.y.0];
    // The centre must start outside both paddle boxes.
    prop_assume!(
        !inside(s.ball, 15 * ONE, s.paddle_y[1]) && !inside(s.ball, -15 * ONE, s.paddle_y[0])
    );
    let in_front = sign * s.ball[0] < 15 * ONE;
    let mut touched = false;
    for (t, axis) in c.axes.iter().enumerate() {
        let before = s.ball;
        let mut inputs = Inputs::default();
        inputs.players[0].axis = *axis;
        inputs.players[1].axis = *axis;
        let mut ctx = TickCtx::new(1, t as u32);
        Pong::tick(&mut s, &inputs, &mut ctx);
        touched |= ctx.events().iter().any(|e| e.kind == "paddle_hit");
        if s.phase != Phase::Playing {
            break;
        }
        prop_assert!(
            !inside(s.ball, 15 * ONE, s.paddle_y[1]),
            "inside the right paddle at tick {t}: {:?}",
            s.ball
        );
        prop_assert!(
            !inside(s.ball, -15 * ONE, s.paddle_y[0]),
            "inside the left paddle at tick {t}: {:?}",
            s.ball
        );
        // Pushed out along the normal, so at most rounding is left (a few raw units).
        for (x, y) in [(15 * ONE, s.paddle_y[1]), (-15 * ONE, s.paddle_y[0])] {
            prop_assert!(
                overlap(s.ball, x, y) <= 8,
                "ball overlaps a paddle at tick {t}: {:?}",
                s.ball
            );
        }
        // Crossing the paddle's centre line from the front is only allowed above or below the paddle.
        let crossed = in_front && sign * before[0] <= 15 * ONE && sign * s.ball[0] > 15 * ONE;
        if crossed {
            prop_assert!(
                (s.ball[1] - s.paddle_y[side]).abs() > 3 * ONE / 2,
                "passed through at tick {t}: {:?} paddle {}",
                s.ball,
                s.paddle_y[side]
            );
        }
    }
    Ok(touched)
}

#[test]
fn edge_shots_with_moving_paddles_never_enter_or_tunnel_and_often_make_contact() {
    let touched = Cell::new(0u32);
    let total = Cell::new(0u32);
    let mut runner = TestRunner::new(Config {
        cases: 1024,
        failure_persistence: None,
        ..Config::default()
    });
    runner
        .run(&case(), |c| {
            let hit = run(&c)?;
            total.set(total.get() + 1);
            touched.set(touched.get() + u32::from(hit));
            Ok(())
        })
        .unwrap();
    // The test is only meaningful if many cases reach a paddle.
    assert!(
        touched.get() * 100 >= total.get() * 30,
        "{} of {} cases touched a paddle",
        touched.get(),
        total.get()
    );
}
