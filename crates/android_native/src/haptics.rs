//! Phone haptics for game rumble when no connected gamepad handles it, forwarded to `MainActivity.vibrate`.

use jni::objects::JValue;
use jni::{jni_sig, jni_str};

/// Triggers a one-shot vibration on the device at `strength_percent` (1..=100) for `duration_ms`.
pub fn vibrate(strength_percent: u8, duration_ms: u16) {
    if strength_percent == 0 || duration_ms == 0 {
        return;
    }
    let amplitude =
        ((u32::from(strength_percent.min(100)) * 255).div_ceil(100)).clamp(1, 255) as i32;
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
