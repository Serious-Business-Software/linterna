//! A tick's rumbles and haptics on a phone, through its browser's `navigator.vibrate`. Only Chrome and its relatives on
//! Android vibrate, once the player has touched the page, and not in another site's frame.

use game::haptics::Haptic;
use runtime::input::PhoneHaptic;

/// How long to vibrate, in milliseconds, then to wait, and so on: a page cannot say how hard. Empty for nothing.
pub fn pattern(haptic: PhoneHaptic) -> Vec<u32> {
    match haptic {
        PhoneHaptic::Rumble(r) if r.strength() == 0 || r.duration_ms() == 0 => vec![],
        PhoneHaptic::Rumble(r) => vec![r.duration_ms().into()],
        PhoneHaptic::Haptic(Haptic::Success) => vec![25, 60, 35],
        PhoneHaptic::Haptic(Haptic::Warning) => vec![50, 80, 50],
        PhoneHaptic::Haptic(Haptic::Failure) => vec![50, 50, 50, 50, 70],
        PhoneHaptic::Haptic(tap) => vec![tap.rumble().duration_ms().into()],
    }
}

/// Vibrates the phone, where the browser can.
#[cfg(target_arch = "wasm32")]
pub(crate) fn play(haptic: PhoneHaptic) {
    use wasm_bindgen::{JsCast, JsValue};
    let times: js_sys::Array = pattern(haptic).into_iter().map(JsValue::from).collect();
    let Some(navigator) = web_sys::window().map(|window| window.navigator()) else {
        return;
    };
    // Safari has no `vibrate`. An empty list would stop what is playing.
    let vibrate = js_sys::Reflect::get(&navigator, &"vibrate".into());
    if times.length() > 0
        && let Some(vibrate) = vibrate
            .ok()
            .and_then(|f| f.dyn_into::<js_sys::Function>().ok())
    {
        let _ = vibrate.call1(&navigator, &times);
    }
}
