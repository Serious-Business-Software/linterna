//! Heat and battery saver through `PowerManager`.

use jni::objects::JValue;
use jni::{Env, jni_sig, jni_str};

/// The API level that added `getCurrentThermalStatus`.
const THERMAL_API: i32 = 29;

/// `PowerManager.getCurrentThermalStatus()` (0, none, before Android 10) and `isPowerSaveMode()`.
pub fn read() -> Option<(i32, bool)> {
    crate::app::with_activity(|env, activity| {
        let name = env.new_string("power")?;
        let manager = env
            .call_method(
                activity,
                jni_str!("getSystemService"),
                jni_sig!("(Ljava/lang/String;)Ljava/lang/Object;"),
                &[JValue::Object(&name)],
            )?
            .l()?;
        let saving = env
            .call_method(&manager, jni_str!("isPowerSaveMode"), jni_sig!("()Z"), &[])?
            .z()?;
        let thermal = match api_level(env)? >= THERMAL_API {
            true => env
                .call_method(
                    &manager,
                    jni_str!("getCurrentThermalStatus"),
                    jni_sig!("()I"),
                    &[],
                )?
                .i()?,
            false => 0,
        };
        Ok((thermal, saving))
    })
}

fn api_level(env: &mut Env<'_>) -> Result<i32, jni::errors::Error> {
    env.get_static_field(
        jni_str!("android/os/Build$VERSION"),
        jni_str!("SDK_INT"),
        jni_sig!("I"),
    )?
    .i()
}
