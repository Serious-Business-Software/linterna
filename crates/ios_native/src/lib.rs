//! The iOS runner's calls into Apple frameworks: game controllers and hardware keyboards (GameController), the
//! audio session (AVAudioSession), the motion sensors (Core Motion), the face camera (ARKit), the window scene and haptics (UIKit), the screen's frame rate (Core Animation), and the time zone, heat and Low Power Mode (Foundation). This is the
//! only crate in the workspace that allows `unsafe` code, because every Objective-C message sent through the `objc2`
//! framework crates is an `unsafe fn`. Each `unsafe` block says why its call is sound in a `SAFETY` comment, and the
//! crate is empty on every target but iOS.
//!
//! Everything here runs on the main thread, where winit runs the event loop and these frameworks expect to be used.

#![cfg(target_os = "ios")]
#![deny(unsafe_op_in_unsafe_fn)]

pub mod audio_session;
pub mod clock;
pub mod display_link;
pub mod face;
pub mod haptics;
pub mod keyboard;
pub mod motion;
pub mod pads;
pub mod power;
pub mod scene;

/// Whether the app's Info.plist says why it wants what `key` is for. Apple ends an app that asks without saying.
fn has_usage_text(key: &str) -> bool {
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject};
    let Some(class) = AnyClass::get(c"NSBundle") else {
        return false;
    };
    let key = objc2_foundation::NSString::from_str(key);
    // SAFETY: `mainBundle` always returns the app's bundle, and `objectForInfoDictionaryKey:` takes a string and
    // returns the value or nil.
    let text: Option<Retained<AnyObject>> = unsafe {
        let bundle: Retained<AnyObject> = objc2::msg_send![class, mainBundle];
        objc2::msg_send![&*bundle, objectForInfoDictionaryKey: &*key]
    };
    text.is_some()
}
