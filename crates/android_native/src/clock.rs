//! Device time zone offset from UTC via `java.util.TimeZone.getDefault().getOffset(now)`, so `LaunchContext`
//! gets accurate local dates on Android without `/usr/share/zoneinfo`.

use jni::objects::JValue;
use jni::{jni_sig, jni_str};

/// Returns the local time zone's current offset from UTC in seconds east of Greenwich.
pub fn utc_offset_secs() -> Option<i64> {
    crate::app::with_env(|env| {
        let now_ms = env
            .call_static_method(
                jni_str!("java/lang/System"),
                jni_str!("currentTimeMillis"),
                jni_sig!("()J"),
                &[],
            )?
            .j()?;
        let tz = env
            .call_static_method(
                jni_str!("java/util/TimeZone"),
                jni_str!("getDefault"),
                jni_sig!("()Ljava/util/TimeZone;"),
                &[],
            )?
            .l()?;
        let offset_ms = env
            .call_method(
                &tz,
                jni_str!("getOffset"),
                jni_sig!("(J)I"),
                &[JValue::Long(now_ms)],
            )?
            .i()?;
        Ok(i64::from(offset_ms) / 1000)
    })
}
