//! Buttons, crank and clock, before there is a game: what one tick is told, and how many ticks a refresh runs.

use game::crank::Crank;
use game::{Inputs, buttons};
use handheld::pace::Pace;
use handheld::pad::Pad;
use handheld::{Buttons, CrankReading, RowSpans, keys};

fn at(angle: u32) -> Option<CrankReading> {
    Some(CrankReading {
        angle,
        docked: false,
    })
}

fn docked(angle: u32) -> Option<CrankReading> {
    let docked = true;
    Some(CrankReading { angle, docked })
}

fn held(held: u8) -> Buttons {
    Buttons { held, pressed: 0 }
}

fn turned(inputs: Inputs) -> (u16, i16, bool) {
    let Crank {
        angle,
        change,
        docked,
    } = inputs.crank.unwrap();
    (angle, change, docked)
}

#[test]
fn every_button_reaches_the_game() {
    let mut pad = Pad::default();
    let mut tell = |keys| {
        pad.read(held(keys), None);
        let inputs = pad.take();
        assert_eq!(inputs.crank, None);
        (inputs.players[0].axis, inputs.players[0].buttons)
    };
    assert_eq!(tell(0), ([0, 0], 0));
    assert_eq!(tell(keys::LEFT), ([-1, 0], 0));
    assert_eq!(tell(keys::RIGHT | keys::UP), ([1, 1], 0));
    assert_eq!(tell(keys::DOWN), ([0, -1], 0));
    assert_eq!(
        tell(keys::LEFT | keys::RIGHT | keys::UP | keys::DOWN),
        ([0, 0], 0)
    );
    assert_eq!(tell(keys::A), ([0, 0], buttons::ACTION));
    assert_eq!(tell(keys::B), ([0, 0], buttons::SECONDARY));
    assert_eq!(tell(keys::MENU), ([0, 0], buttons::START));
}

#[test]
fn a_short_press_is_told_to_exactly_one_tick() {
    let mut pad = Pad::default();
    let pressed = Buttons {
        held: 0,
        pressed: keys::A,
    };
    pad.read(pressed, None);
    pad.read(held(0), None);
    assert_eq!(pad.take().players[0].buttons, buttons::ACTION);
    assert_eq!(pad.take(), Inputs::default());
    pad.read(held(keys::A | keys::B), None);
    assert_eq!(pad.take(), pad.take(), "what is held stays held");
    pad.let_go();
    assert_eq!(pad.take(), Inputs::default());
}

#[test]
fn the_crank_goes_the_shorter_way_round() {
    let mut pad = Pad::default();
    let mut turn = |reading| {
        pad.read(Buttons::default(), reading);
        turned(pad.take())
    };
    assert_eq!(
        turn(at(35_000)),
        (35_000, 0, false),
        "the first only says where it is"
    );
    assert_eq!(turn(at(1_000)), (1_000, 2_000, false));
    assert_eq!(turn(at(34_000)), (34_000, -3_000, false));
    assert_eq!(turn(at(34_000 + 17_999)), (15_999, 17_999, false));
    assert_eq!(turn(at(15_999 + 18_001)), (34_000, -17_999, false));
    assert_eq!(turn(docked(5)), (34_000, 0, true), "the angle stays");
    assert_eq!(turn(docked(900)), (34_000, 0, true));
    assert_eq!(
        turn(at(12_000)),
        (12_000, 0, false),
        "taken out, it turned nowhere"
    );
    assert_eq!(turn(at(12_500)), (12_500, 500, false));
}

#[test]
fn turns_between_ticks_add_up_and_are_told_once() {
    let mut pad = Pad::default();
    for angle in [0, 15_000, 30_000, 45_000, 60_000] {
        pad.read(Buttons::default(), at(angle));
    }
    // A tick can be told less than one turn; what is over comes with the next.
    assert_eq!(turned(pad.take()), (24_000, 32_767, false));
    assert_eq!(
        turned(pad.take()),
        (24_000, 60_000u16.wrapping_sub(32_767) as i16, false)
    );
    assert_eq!(turned(pad.take()), (24_000, 0, false));
    pad.read(Buttons::default(), at(25_000));
    pad.let_go();
    pad.read(Buttons::default(), at(29_000));
    assert_eq!(turned(pad.take()), (29_000, 0, false));
}

#[test]
fn a_game_runs_only_at_rates_a_display_can_follow() {
    let refresh = |rate| Pace::new(rate).map(|pace| pace.refresh_rate());
    for rate in [100, 50, 25, 10, 5, 2, 1] {
        assert_eq!(refresh(rate), Some(50), "{rate}");
    }
    for rate in [60, 30, 15, 6, 3] {
        assert_eq!(refresh(rate), Some(30), "{rate}");
    }
    for rate in [0, 20, 40, 75, 120, 200, u32::MAX] {
        assert_eq!(refresh(rate), None, "{rate}");
    }
}

/// The ticks of each refresh over `refreshes`, `every` microseconds apart with a jitter of up to `wobble` each way.
fn run(rate: u32, refreshes: u64, every: u64, wobble: u64) -> Vec<u32> {
    let mut pace = Pace::new(rate).unwrap();
    let start = 77_000_000;
    let times = (0..refreshes).map(|i| start + i * every + (i * 7919) % (2 * wobble + 1));
    times.map(|now| pace.ticks(now)).collect()
}

#[test]
fn a_jittering_clock_neither_skips_nor_doubles() {
    assert!(run(50, 5_000, 20_000, 1_200).iter().all(|n| *n == 1));
    assert!(run(100, 5_000, 20_000, 500).iter().skip(1).all(|n| *n == 2));
    assert!(run(30, 5_000, 33_333, 2_000).iter().all(|n| *n == 1));
    let slow = run(10, 5_000, 20_000, 1_200);
    let gaps: Vec<_> = (0..5_000).filter(|i| slow[*i] > 0).collect();
    assert!(gaps.windows(2).all(|pair| pair[1] - pair[0] == 5));
}

#[test]
fn an_hour_has_exactly_its_ticks() {
    // A display a little too fast, a 60th of a second game on it, and a clock in odd steps.
    for (rate, every) in [(50, 19_980), (60, 33_333), (15, 33_100), (50, 23_456)] {
        let refreshes = 3_600_000_000 / every;
        let ticks: u32 = run(rate, refreshes, every, 0).iter().sum();
        let want = (refreshes - 1) * every * u64::from(rate) / 1_000_000 + 1;
        assert!(u64::from(ticks).abs_diff(want) <= 1, "{ticks} of {want}");
    }
}

#[test]
fn a_long_pause_is_dropped() {
    let mut pace = Pace::new(50).unwrap();
    assert_eq!(
        [pace.ticks(0), pace.ticks(0), pace.ticks(20_000)],
        [1, 0, 1]
    );
    assert_eq!(pace.ticks(5_020_000), 3, "its share and two");
    assert_eq!(pace.ticks(5_040_000), 1);
    pace.drop_until(9_000_000);
    assert_eq!([pace.ticks(9_000_100), pace.ticks(9_020_000)], [0, 1]);
    pace.skip();
    assert_eq!(
        [pace.ticks(u64::MAX), pace.ticks(0)],
        [1, 0],
        "a clock that goes back is no time"
    );
    let mut double = Pace::new(100).unwrap();
    assert_eq!([double.ticks(0), double.ticks(u64::MAX)], [1, 4]);
}

#[test]
fn changed_rows_are_runs() {
    let runs = |rows: &str| {
        let changed: Vec<bool> = rows.chars().map(|c| c == '#').collect();
        RowSpans::new(&changed).collect::<Vec<_>>()
    };
    assert_eq!(runs("..##.#..###"), [2..4, 5..6, 8..11]);
    assert_eq!(runs("###.#"), [0..3, 4..5]);
    assert!(runs("...").is_empty() && runs("").is_empty());
}
