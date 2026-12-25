//! What a phone's browser vibrates for a rumble or a haptic (PH-11): times in milliseconds, on and off in turn, because
//! a page cannot say how hard.

use game::haptics::{Haptic, Rumble};
use runtime::input::PhoneHaptic;
use web::haptics::pattern;

const ALL: [Haptic; 9] = [
    Haptic::Select,
    Haptic::Light,
    Haptic::Medium,
    Haptic::Heavy,
    Haptic::Soft,
    Haptic::Rigid,
    Haptic::Success,
    Haptic::Warning,
    Haptic::Failure,
];

#[test]
fn a_rumble_vibrates_for_as_long() {
    let rumble = |strength, ms| pattern(PhoneHaptic::Rumble(Rumble::new(strength, ms)));
    assert_eq!(rumble(40, 120), [120]);
    assert!(rumble(0, 120).is_empty(), "no strength is no vibration");
    assert!(rumble(40, 0).is_empty());
}

#[test]
fn a_tap_is_one_short_vibration_and_a_result_is_several() {
    for haptic in ALL {
        let pattern = pattern(PhoneHaptic::Haptic(haptic));
        let result = matches!(haptic, Haptic::Success | Haptic::Warning | Haptic::Failure);
        assert_eq!(pattern.len() > 1, result, "{haptic:?}");
        assert_eq!(pattern.len() % 2, 1, "{haptic:?} ends vibrating");
        assert!(pattern.iter().all(|&ms| ms > 0), "{haptic:?}");
        assert!(pattern.iter().sum::<u32>() <= 300, "{haptic:?}");
    }
}

#[test]
fn the_results_differ() {
    let of = |haptic| pattern(PhoneHaptic::Haptic(haptic));
    assert_ne!(of(Haptic::Success), of(Haptic::Warning));
    assert_ne!(of(Haptic::Warning), of(Haptic::Failure));
    assert_ne!(of(Haptic::Success), of(Haptic::Failure));
}
