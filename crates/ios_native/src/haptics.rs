//! The phone's own haptics for a game's rumble when no pad takes it (F-160), through UIKit's
//! `UIImpactFeedbackGenerator`. A phone has no long rumble, so each rumble is one tap of the asked-for strength.

use std::cell::RefCell;

use objc2::msg_send;
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject};

/// `UIImpactFeedbackStyleMedium`.
const MEDIUM: isize = 1;

thread_local! {
    static GENERATOR: RefCell<Option<Retained<AnyObject>>> = const { RefCell::new(None) };
}

/// One haptic tap at `intensity` (0 to 1). Does nothing at zero or where UIKit has no feedback generator.
pub fn impact(intensity: f64) {
    if intensity.is_nan() || intensity <= 0.0 {
        return;
    }
    GENERATOR.with(|cell| {
        let mut cell = cell.borrow_mut();
        if cell.is_none() {
            let Some(class) = AnyClass::get(c"UIImpactFeedbackGenerator") else {
                return;
            };
            // SAFETY: `alloc` then `initWithStyle:` with a valid `UIImpactFeedbackStyle` returns a retained
            // generator; the class was found above. Runs on the main thread, as UIKit requires.
            let made: Option<Retained<AnyObject>> = unsafe {
                let alloc: Allocated<AnyObject> = msg_send![class, alloc];
                msg_send![alloc, initWithStyle: MEDIUM]
            };
            *cell = made;
        }
        if let Some(generator) = cell.as_ref() {
            // SAFETY: `impactOccurredWithIntensity:` takes a `CGFloat` (an `f64` on 64-bit iOS) and returns nothing;
            // `prepare` takes nothing. The generator is a live `UIImpactFeedbackGenerator`, used on the main thread.
            unsafe {
                let _: () =
                    msg_send![&**generator, impactOccurredWithIntensity: intensity.min(1.0)];
                let _: () = msg_send![&**generator, prepare];
            }
        }
    });
}
