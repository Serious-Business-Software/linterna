//! The screen's refresh rate: what it is, how fast it can be, and asking for another.

use jni::objects::{JObject, JObjectArray};
use jni::{Env, jni_sig, jni_str};
use std::ffi::{CStr, c_char, c_void};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::Window;

/// The display's rate now and the fastest among its modes, in hertz.
pub fn refresh() -> Option<(u32, u32)> {
    let (now, fastest) = crate::app::with_activity(|env, activity| {
        let windows = env
            .call_method(
                activity,
                jni_str!("getWindowManager"),
                jni_sig!("()Landroid/view/WindowManager;"),
                &[],
            )?
            .l()?;
        let display = env
            .call_method(
                &windows,
                jni_str!("getDefaultDisplay"),
                jni_sig!("()Landroid/view/Display;"),
                &[],
            )?
            .l()?;
        Ok((rate(env, &display)?, fastest_mode(env, &display)?))
    })?;
    let [now, fastest] = [now, fastest].map(|hz| hz.round() as u32);
    (now > 0).then_some((now, fastest.max(now)))
}

/// `getRefreshRate()` of a `Display` or a `Display.Mode`.
fn rate(env: &mut Env<'_>, of: &JObject<'_>) -> Result<f32, jni::errors::Error> {
    env.call_method(of, jni_str!("getRefreshRate"), jni_sig!("()F"), &[])?
        .f()
}

fn fastest_mode(env: &mut Env<'_>, display: &JObject<'_>) -> Result<f32, jni::errors::Error> {
    let modes = env
        .call_method(
            display,
            jni_str!("getSupportedModes"),
            jni_sig!("()[Landroid/view/Display$Mode;"),
            &[],
        )?
        .l()?;
    let modes = env.cast_local::<JObjectArray>(modes)?;
    let mut fastest = 0.0f32;
    for i in 0..modes.len(env)? {
        let mode = modes.get_element(env, i)?;
        fastest = fastest.max(rate(env, &mode)?);
    }
    Ok(fastest)
}

// `dlsym` is in Android's libc, which every app links.
unsafe extern "C" {
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}

/// `ANativeWindow_setFrameRate(window, frameRate, compatibility)`, in `libandroid.so` from Android 11.
type SetFrameRate = unsafe extern "C" fn(*mut c_void, f32, i8) -> i32;
const SET_FRAME_RATE: &CStr = c"ANativeWindow_setFrameRate";
/// `RTLD_DEFAULT`: every library the app has loaded. It is not null on 32-bit Android.
#[cfg(target_pointer_width = "64")]
const LOADED: *mut c_void = std::ptr::null_mut();
#[cfg(target_pointer_width = "32")]
const LOADED: *mut c_void = usize::MAX as *mut c_void;
/// `ANATIVEWINDOW_FRAME_RATE_COMPATIBILITY_DEFAULT`, the one Android says games should use.
const DEFAULT: i8 = 0;

/// Tells Android that `window` is drawn at `hz`, so that it can slow the screen down or speed it up. It may not
/// follow. False before Android 11, or when it refuses.
pub fn ask_rate(window: &Window, hz: u32) -> bool {
    let Ok(RawWindowHandle::AndroidNdk(handle)) = window.window_handle().map(|h| h.as_raw()) else {
        return false;
    };
    // SAFETY: the name is a C string and the handle is one `dlsym` defines.
    let found = unsafe { dlsym(LOADED, SET_FRAME_RATE.as_ptr()) };
    if found.is_null() {
        return false;
    }
    // SAFETY: a symbol of this name has this signature on every Android version that has it.
    let set = unsafe { std::mem::transmute::<*mut c_void, SetFrameRate>(found) };
    // SAFETY: winit's handle is a live `ANativeWindow` while `window` is borrowed.
    let status = unsafe { set(handle.a_native_window.as_ptr(), hz as f32, DEFAULT) };
    status == 0
}
