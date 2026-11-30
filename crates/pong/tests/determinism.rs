use game::replay::verify;
use game::session::Session;
use game::{DrawItem, DrawList, Game, Inputs};
use pong::{Pong, PongConfig};

fn bots() -> PongConfig {
    serde_json::from_value(serde_json::json!({"p1": "bot", "p2": "bot"})).unwrap()
}

fn run(ticks: u32, every: u32) -> (Session<Pong>, Vec<fixed::StateHash>) {
    let mut s = Session::<Pong>::new(bots(), 7, every).unwrap();
    let mut counts = [0u32; 2];
    let hashes = (0..ticks).map(|_| s.step(&Inputs::default())).collect();
    for e in s.record().events.iter().flatten() {
        match e.kind.as_str() {
            "paddle_hit" => counts[0] += 1,
            "score" => counts[1] += 1,
            _ => {}
        }
    }
    assert!(counts[0] > 0, "no paddle hit in {ticks} ticks");
    assert!(counts[1] > 0, "no goal in {ticks} ticks");
    (s, hashes)
}

#[test]
fn bot_versus_bot_is_reproducible_and_has_hits_and_goals() {
    let (_, a) = run(10_000, 500);
    let (_, b) = run(10_000, 500);
    assert_eq!(a, b);
}

#[test]
fn seek_reproduces_recorded_hashes_and_replays_verify() {
    let (mut s, hashes) = run(10_000, 500);
    assert_eq!(s.seek(1234).unwrap(), hashes[1233]);
    assert_eq!(s.seek(9999).unwrap(), hashes[9998]);
    assert_eq!(s.seek(10_000).unwrap(), hashes[9999]);
    let r = s.record();
    assert_eq!(verify::<Pong>(&r).unwrap(), None);
}

#[test]
fn the_ball_is_marked_to_snap_right_after_a_reset_and_not_while_playing() {
    let mut s = Session::<Pong>::new(bots(), 7, 100).unwrap();
    let mut seen_snap_after_goal = false;
    let mut previous_scores = [0, 0];
    for _ in 0..4000 {
        s.step(&Inputs::default());
        let scores = s.state().scores;
        let mut list = DrawList::default();
        Pong::draw(s.state(), &mut list);
        let ball: Vec<_> = list
            .items()
            .iter()
            .filter(|(_, _, i)| matches!(i, DrawItem::Circle { .. }))
            .collect();
        assert_eq!(ball.len(), 1);
        if scores != previous_scores {
            assert!(ball[0].1, "the tick after a goal must snap the ball");
            seen_snap_after_goal = true;
        } else if s.state().phase == pong::Phase::Playing {
            assert!(!ball[0].1, "no snap while the ball is in play");
        }
        previous_scores = scores;
    }
    assert!(seen_snap_after_goal);
}

#[test]
fn the_draw_list_has_paddles_ball_dashes_and_both_scores() {
    let s = Pong::init(&bots(), 1).unwrap();
    let mut list = DrawList::default();
    Pong::draw(&s, &mut list);
    let rects = list
        .items()
        .iter()
        .filter(|(_, _, i)| matches!(i, DrawItem::Rect { .. }))
        .count();
    let numbers = list
        .items()
        .iter()
        .filter(|(_, _, i)| matches!(i, DrawItem::Number { .. }))
        .count();
    assert!(rects >= 3 + 5, "{rects}");
    assert_eq!(numbers, 2);
    let mut ids: Vec<u32> = list.items().iter().map(|(id, _, _)| *id).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), list.items().len(), "ids must be unique");
}

#[test]
fn a_bot_follows_the_ball_at_its_capped_speed() {
    let mut s = Pong::init(&bots(), 1).unwrap();
    s.phase = pong::Phase::Playing;
    s.ball = [0, 6 << 16];
    let mut ctx = game::TickCtx::new(1, 0);
    let mut last = 0;
    for _ in 0..60 {
        Pong::tick(&mut s, &Inputs::default(), &mut ctx);
        let moved = (s.paddle_y[0] - last).abs();
        assert!(moved <= s.params.bot_step);
        last = s.paddle_y[0];
    }
    assert_eq!(s.paddle_y, [6 << 16, 6 << 16]);
}
