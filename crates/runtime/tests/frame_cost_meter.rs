//! What a runner measures of its frames, smooths and lends to the drawing functions.

use game::one_bit::OneBit;
use game::{ConfigError, DrawList, FrameCost, Game, Inputs, StateHasher, TickCtx};
use runtime::frame_cost::{CostMeter, lent};
use runtime::launch::{LiveSession, MemoryProfile, ScriptedClock};
use runtime::overlay::{OverlayMeter, TIMES_DRAW_ID, draw_gpu_time};
use runtime::rewind::Rewind;

/// A game that asks, one that does not, and one that asks but is drawn in black and white.
struct Asks<const ASKS: bool, const BLACK_AND_WHITE: bool>;

impl<const ASKS: bool, const BLACK_AND_WHITE: bool> Game for Asks<ASKS, BLACK_AND_WHITE> {
    type Config = ();
    type State = ();
    const NAME: &'static str = "asks";
    const TICK_RATE: u32 = 60;
    const FRAME_COST: bool = ASKS;
    const ONE_BIT: Option<OneBit> = if BLACK_AND_WHITE {
        Some(OneBit::PATTERN)
    } else {
        None
    };

    fn init(_: &(), _: u32) -> Result<(), ConfigError> {
        Ok(())
    }

    fn tick(_: &mut (), _: &Inputs, _: &mut TickCtx) {}

    fn hash(_: &(), _: &mut StateHasher) {}

    fn draw(_: &(), _: &mut DrawList) {}
}

type Asking = Asks<true, false>;

const MS: u64 = 1_000_000;

fn meter() -> CostMeter {
    CostMeter::for_game::<Asking>(false, false).unwrap()
}

/// Shows `count` frames that take `ms`, of which the graphics card works for `gpu`.
fn run(meter: &mut CostMeter, count: u32, ms: u64, gpu: Option<u64>) {
    for _ in 0..count {
        meter.frame(ms * MS, true, |times| times.extend(gpu.map(|g| g * MS)));
    }
}

fn frame_ms(meter: &CostMeter) -> f32 {
    meter.cost().unwrap().frame_ms()
}

fn gpu_ms(meter: &CostMeter) -> Option<f32> {
    meter.cost().and_then(FrameCost::gpu_ms)
}

#[test]
fn only_a_game_that_asks_is_measured_and_only_while_it_is_played() {
    assert!(CostMeter::for_game::<Asking>(false, false).is_some());
    assert!(CostMeter::for_game::<Asks<false, false>>(false, false).is_none());
    assert!(CostMeter::for_game::<Asks<true, true>>(false, false).is_none());
    assert!(CostMeter::for_game::<Asking>(true, false).is_none());
    assert!(CostMeter::for_game::<Asking>(false, true).is_none());
}

#[test]
fn nothing_is_lent_while_a_developer_looks_at_past_ticks() {
    let mut live = LiveSession::<Asking, MemoryProfile, ScriptedClock>::live(
        serde_json::json!(null),
        1,
        None,
        60,
    )
    .unwrap();
    for _ in 0..30 {
        live.step(&Inputs::default());
    }
    let mut meter = meter();
    run(&mut meter, 20, 10, None);
    let meter = Some(meter);
    let mut rewind = Some(Rewind::<Asking>::new());
    assert!(lent(&meter, &rewind).is_some());
    rewind.as_mut().unwrap().open(&live);
    assert!(lent(&meter, &rewind).is_none());
    rewind.as_mut().unwrap().resume();
    assert!(lent(&meter, &rewind).is_some());
    assert!(lent::<Asking>(&meter, &None).is_some());
    assert!(lent::<Asking>(&None, &None).is_none());
}

#[test]
fn it_starts_from_the_middle_of_the_first_frames() {
    let mut meter = meter();
    // Loading makes the first frames of a game long.
    run(&mut meter, 5, 900, Some(80));
    run(&mut meter, 9, 16, Some(4));
    assert!(meter.cost().is_none() && meter.gpu_ns().is_none());
    run(&mut meter, 1, 16, Some(4));
    assert_eq!((frame_ms(&meter), gpu_ms(&meter)), (16.0, Some(4.0)));
    assert_eq!(meter.gpu_ns(), Some(4 * MS));
}

#[test]
fn one_long_frame_changes_little_and_many_change_all() {
    let mut meter = meter();
    run(&mut meter, 100, 16, Some(4));
    run(&mut meter, 1, 5000, Some(3000));
    assert!(frame_ms(&meter) < 19.1, "{}", frame_ms(&meter));
    assert!(gpu_ms(&meter).unwrap() < 4.8, "{:?}", gpu_ms(&meter));
    run(&mut meter, 60, 16, Some(4));
    assert!(frame_ms(&meter) < 16.1, "{}", frame_ms(&meter));
    run(&mut meter, 100, 33, Some(20));
    assert!(frame_ms(&meter) > 32.9, "{}", frame_ms(&meter));
    assert!(gpu_ms(&meter).unwrap() > 19.9, "{:?}", gpu_ms(&meter));
}

/// Some drivers answer 0 for a frame with nothing in it.
#[test]
fn it_can_rise_from_nothing() {
    let mut meter = meter();
    run(&mut meter, 100, 16, Some(0));
    assert_eq!(gpu_ms(&meter), Some(0.0));
    run(&mut meter, 200, 16, Some(12));
    assert!(gpu_ms(&meter).unwrap() > 11.9, "{:?}", gpu_ms(&meter));
}

#[test]
fn a_frame_that_was_not_shown_makes_the_next_one_longer() {
    let mut meter = meter();
    for i in 0..60 {
        meter.frame(8 * MS, i % 2 == 1, |_| {});
    }
    assert_eq!(frame_ms(&meter), 16.0);
}

#[test]
fn old_times_of_the_graphics_card_are_forgotten() {
    let mut meter = meter();
    run(&mut meter, 40, 16, Some(9));
    run(&mut meter, 29, 16, None);
    assert_eq!(gpu_ms(&meter), Some(9.0));
    run(&mut meter, 1, 16, None);
    assert_eq!((gpu_ms(&meter), meter.gpu_ns()), (None, None));
    assert_eq!(frame_ms(&meter), 16.0);
    run(&mut meter, 14, 16, Some(2));
    assert_eq!(gpu_ms(&meter), None);
    run(&mut meter, 1, 16, Some(2));
    assert_eq!(gpu_ms(&meter), Some(2.0));
}

/// A game without any memory in its drawing: full detail up to 8 ms of the graphics card, and less and less above.
#[test]
fn a_game_that_draws_less_as_the_time_rises_settles() {
    for full in [6.0f32, 12.0, 20.0, 40.0] {
        let mut meter = meter();
        let mut under_way = std::collections::VecDeque::from([full; 3]);
        let mut details = Vec::new();
        for _ in 0..600 {
            let detail = gpu_ms(&meter).map_or(1.0, |ms| (1.0 - (ms - 8.0) / 8.0).clamp(0.1, 1.0));
            details.push(detail);
            // The card's answer comes some frames later.
            under_way.push_back(full * detail);
            let done = under_way.pop_front().unwrap();
            meter.frame(16 * MS, true, |times| times.push((done * 1e6) as u64));
        }
        let last = &details[500..];
        let least = last.iter().copied().fold(f32::MAX, f32::min);
        let most = last.iter().copied().fold(0.0, f32::max);
        assert!(most - least < 0.01, "{full} ms: from {least} to {most}");
        let expected = if full <= 8.0 {
            1.0
        } else {
            2.0 / (1.0 + full / 8.0)
        };
        assert!((most - expected).abs() < 0.02, "{full} ms: {most}");
    }
}

#[test]
fn the_overlay_has_a_line_for_it_below_the_others() {
    let mut out = DrawList::default();
    draw_gpu_time(None, &mut out);
    assert!(out.items().is_empty());
    OverlayMeter::default().times().draw(&mut out);
    let before = out.items().len();
    draw_gpu_time(Some(4_204_000), &mut out);
    let added: Vec<_> = out.items()[before..].iter().collect();
    assert_eq!(added.len(), 2);
    let text = format!("{added:?}");
    assert!(text.contains("gpu 4.20 ms a frame"), "{text}");
    let ids: Vec<u32> = out.items().iter().map(|item| item.0).collect();
    assert!(ids.iter().skip(before).all(|id| *id >= TIMES_DRAW_ID + 16));
}
