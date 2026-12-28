//! DG-2b: the skill layer's accuracy stage and the presets (contract rules 6 and 7, test 5's accuracy cases).

use fixed::Rng;
use game::PlayerInput;
use goals::accuracy::{error_angle, turn_aim, turn_axis};
use goals::{Hands, Intent, PRESETS, SkillProfile, Skilled};

fn aiming(error: u32) -> SkillProfile {
    SkillProfile {
        name: "aim".into(),
        reaction_ms: [0, 0],
        hesitation_ms: 0,
        min_hold_ms: 0,
        aim_error_deg: error,
        press_miss_per_mille: 0,
        hands: Hands::Both,
    }
}

fn intent(axis: [i8; 2], buttons: u16, aim: Option<[i16; 2]>) -> Intent {
    Intent {
        player: PlayerInput { axis, buttons },
        aim,
        ..Intent::default()
    }
}

#[test]
fn error_angles_are_triangular_within_the_bound() {
    let mut rng = Rng::with_stream(8, 4);
    assert_eq!(error_angle(0, &mut rng), 0);
    assert_eq!(rng.draws(), 0);
    let (mut sum, mut zeros) = (0i64, 0);
    for _ in 0..10_000 {
        let a = error_angle(10, &mut rng);
        assert!((-10..=10).contains(&a));
        sum += i64::from(a);
        zeros += u32::from(a == 0);
    }
    assert_eq!(rng.draws(), 20_000);
    assert!(sum.abs() < 2000, "{sum}");
    // The triangular peak: 0 has probability 11/121, about 909 in 10,000.
    assert!((800..=1020).contains(&zeros), "{zeros}");
}

#[test]
fn turned_aims_stay_within_the_bound_and_average_near_zero() {
    let mut skilled = Skilled::new(&aiming(10), 60, Rng::with_stream(2, 4));
    let mut sum = 0i64;
    for t in 0..10_000u32 {
        let x = 10_000 + (t % 2) as i16;
        let out = skilled.play(t, intent([0, 0], 0, Some([x, 0])));
        let [ox, oy] = out.aim.unwrap();
        // sin(10 degrees) * 10001 is about 1737.
        assert!(oy.abs() <= 1737, "{oy}");
        assert!(ox >= 9848, "{ox}");
        sum += i64::from(oy);
    }
    assert!((sum / 10_000).abs() < 40, "{sum}");
}

#[test]
fn the_axis_quantization_table_matches() {
    let table = include_str!("data/axis_turns.csv");
    let mut rows = 0;
    for line in table.lines().skip(1) {
        let v: Vec<i32> = line.split(',').map(|c| c.parse().unwrap()).collect();
        let axis = [v[0] as i8, v[1] as i8];
        assert_eq!(turn_axis(axis, v[2]), [v[3] as i8, v[4] as i8], "{line}");
        rows += 1;
    }
    assert_eq!(rows, 88);
    assert_eq!(turn_axis([1, 0], -45), [1, -1]);
}

#[test]
fn a_full_diagonal_aim_saturates_without_wrapping() {
    let [x, y] = turn_aim([32767, 32767], 45).unwrap();
    assert!(x.abs() <= 1, "{x}");
    assert_eq!(y, 32767);
    let [x, y] = turn_aim([-32767, -32767], 45).unwrap();
    assert!(x.abs() <= 1, "{x}");
    assert_eq!(y, -32767);
    assert_eq!(turn_aim([300, -400], 0), Some([300, -400]));
    assert_eq!(turn_aim([0, 1000], 90), Some([-1000, 0]));
}

#[test]
fn an_unchanged_axis_keeps_its_turn() {
    let mut profile = aiming(45);
    profile.hands = Hands::One {
        buttons: 1,
        axis: true,
        one_at_a_time: true,
    };
    let seed = (0..)
        .find(|&s| {
            let mut r = Rng::with_stream(s, 4);
            turn_axis([1, 0], error_angle(45, &mut r)) != [1, 0]
        })
        .unwrap();
    let mut skilled = Skilled::new(&profile, 60, Rng::with_stream(seed, 4));
    let right = intent([1, 0], 0, None);
    let first = skilled.play(0, right);
    assert_ne!(first.player.axis, [1, 0]);
    assert_eq!(skilled.rng().draws(), 2);
    let tap = skilled.play(1, intent([1, 0], 1, None));
    assert_eq!(tap, intent([0, 0], 1, None));
    let after = skilled.play(2, right);
    assert_eq!(after, first);
    assert_eq!(skilled.rng().draws(), 2);
}

#[test]
fn a_held_intent_is_accepted_once_despite_aim_error() {
    let mut skilled = Skilled::new(&aiming(90), 60, Rng::with_stream(6, 4));
    let held = intent([1, 1], 1, Some([500, 200]));
    let played: Vec<Intent> = (0..600).map(|t| skilled.play(t, held)).collect();
    assert_eq!(skilled.acceptances(), 1);
    assert!(played.windows(2).all(|w| w[0] == w[1]));
}

#[test]
fn presets_resolve_by_name() {
    for name in PRESETS {
        let p = SkillProfile::preset(name).unwrap();
        assert_eq!(p.name, name);
        assert!(p.reaction_ms[0] <= p.reaction_ms[1]);
        assert!(p.reaction_ms[1] <= 2000 && p.aim_error_deg <= 90);
    }
    assert_eq!(
        SkillProfile::preset("perfect"),
        Some(SkillProfile::perfect())
    );
    assert_eq!(SkillProfile::preset("novice-2"), None);
    assert_eq!(SkillProfile::preset("Novice"), None);
    let novice = SkillProfile::preset("novice").unwrap();
    let expert = SkillProfile::preset("expert").unwrap();
    assert!(novice.reaction_ms[0] > expert.reaction_ms[0]);
    assert!(novice.press_miss_per_mille > expert.press_miss_per_mille);
    assert!(matches!(
        SkillProfile::preset("one_handed").unwrap().hands,
        Hands::One { .. }
    ));
}
