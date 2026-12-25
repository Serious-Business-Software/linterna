//! Phone haptics when no connected gamepad handles them, forwarded to `MainActivity`: `vibrate` for a game's rumble and
//! `haptic` for a named tap.

use jni::objects::JValue;
use jni::{jni_sig, jni_str};

/// Triggers a one-shot vibration on the device at `strength_percent` (1..=100) for `duration_ms`.
pub fn vibrate(strength_percent: u8, duration_ms: u16) {
    if strength_percent == 0 || duration_ms == 0 {
        return;
    }
    let amplitude = amplitude(strength_percent);
    let duration = i32::from(duration_ms);
    let _ = crate::app::with_activity(|env, activity| {
        env.call_method(
            activity,
            jni_str!("vibrate"),
            jni_sig!("(II)V"),
            &[JValue::Int(amplitude), JValue::Int(duration)],
        )?;
        Ok(())
    });
}

/// Plays the predefined `effect` (a constant of `VibrationEffect`), or vibrates at `strength_percent` for `duration_ms`
/// on a phone that has none, and in a project generated before the activity had `haptic`.
pub fn tap(effect: i32, strength_percent: u8, duration_ms: u16) {
    let played = crate::app::with_activity(|env, activity| {
        env.call_method(
            activity,
            jni_str!("haptic"),
            jni_sig!("(III)V"),
            &[
                JValue::Int(effect),
                JValue::Int(amplitude(strength_percent)),
                JValue::Int(i32::from(duration_ms)),
            ],
        )?;
        Ok(())
    });
    if played.is_none() {
        vibrate(strength_percent, duration_ms);
    }
}

/// Android's 1 to 255 for a percentage.
fn amplitude(strength_percent: u8) -> i32 {
    ((u32::from(strength_percent.min(100)) * 255).div_ceil(100)).clamp(1, 255) as i32
}
