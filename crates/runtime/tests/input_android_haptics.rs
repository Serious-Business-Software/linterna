//! Which of Android's predefined effects each haptic is (PH-11).

use game::haptics::Haptic;
use runtime::input::android_effect;

#[test]
fn each_haptic_is_a_predefined_effect() {
    // `VibrationEffect`'s constants, from its reference page.
    let [click, double_click, tick, heavy_click] = [0, 1, 2, 5];
    for (haptic, effect) in [
        (Haptic::Select, tick),
        (Haptic::Light, tick),
        (Haptic::Medium, click),
        (Haptic::Heavy, heavy_click),
        (Haptic::Soft, tick),
        (Haptic::Rigid, click),
        (Haptic::Success, double_click),
        (Haptic::Warning, double_click),
        (Haptic::Failure, heavy_click),
    ] {
        assert_eq!(android_effect(haptic), effect, "{haptic:?}");
    }
}
