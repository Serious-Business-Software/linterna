//! The haptics Android has effects for (phone input contract).

use game::haptics::Haptic;

/// The predefined effect for a haptic: a constant of Android's `VibrationEffect`.
pub fn android_effect(haptic: Haptic) -> i32 {
    const CLICK: i32 = 0;
    const DOUBLE_CLICK: i32 = 1;
    const TICK: i32 = 2;
    const HEAVY_CLICK: i32 = 5;
    match haptic {
        Haptic::Select | Haptic::Light | Haptic::Soft => TICK,
        Haptic::Medium | Haptic::Rigid => CLICK,
        Haptic::Heavy | Haptic::Failure => HEAVY_CLICK,
        Haptic::Success | Haptic::Warning => DOUBLE_CLICK,
    }
}
