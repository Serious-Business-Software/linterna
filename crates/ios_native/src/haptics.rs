//! The phone's own haptics when no pad takes them, through UIKit's feedback generators. A game's rumble (F-160) is one
//! tap of the asked-for strength, because a phone has no long rumble; a named haptic is the matching UIKit feedback.
//! An iPad, or a phone with system haptics turned off, plays nothing.

use std::cell::RefCell;
use std::ffi::CStr;

use objc2::msg_send;
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject};

/// The feedback UIKit has a generator for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feedback {
    Selection,
    Light,
    Medium,
    Heavy,
    Soft,
    Rigid,
    Success,
    Warning,
    Error,
}

const IMPACT: &CStr = c"UIImpactFeedbackGenerator";
const SELECTION: &CStr = c"UISelectionFeedbackGenerator";
const NOTIFICATION: &CStr = c"UINotificationFeedbackGenerator";

/// `UIImpactFeedbackStyleMedium`.
const MEDIUM: usize = 1;
const SELECTION_SLOT: usize = 5;

thread_local! {
    /// The generators made so far: one for each `UIImpactFeedbackStyle`, then the selection and notification ones.
    static GENERATORS: RefCell<[Option<Retained<AnyObject>>; 7]> = const { RefCell::new([const { None }; 7]) };
}

/// Runs `play` with the generator in `slot`, which is made from `class` the first time, then has it prepare for the
/// next. The slot of an impact generator is its `UIImpactFeedbackStyle`. Does nothing where UIKit has no such generator.
fn with_generator(class: &CStr, slot: usize, play: impl FnOnce(&AnyObject)) {
    GENERATORS.with(|cell| {
        let mut cell = cell.borrow_mut();
        if cell[slot].is_none() {
            let Some(class) = AnyClass::get(class) else {
                return;
            };
            // SAFETY: `alloc` then `initWithStyle:` with a valid `UIImpactFeedbackStyle` on an impact generator, or
            // `init` on the other two, returns a retained generator; the class was found above. Runs on the main
            // thread, as UIKit requires.
            cell[slot] = unsafe {
                let alloc: Allocated<AnyObject> = msg_send![class, alloc];
                match slot {
                    0..SELECTION_SLOT => msg_send![alloc, initWithStyle: slot as isize],
                    _ => msg_send![alloc, init],
                }
            };
        }
        if let Some(generator) = cell[slot].as_ref() {
            play(generator);
            // SAFETY: `prepare` is on every `UIFeedbackGenerator`, takes nothing and returns nothing. The generator is
            // live and used on the main thread.
            let _: () = unsafe { msg_send![&**generator, prepare] };
        }
    });
}

/// One haptic tap at `intensity` (0 to 1). Does nothing at zero or where UIKit has no feedback generator.
pub fn impact(intensity: f64) {
    if intensity.is_nan() || intensity <= 0.0 {
        return;
    }
    with_generator(IMPACT, MEDIUM, |generator| {
        // SAFETY: `impactOccurredWithIntensity:` takes a `CGFloat` (an `f64` on 64-bit iOS) and returns nothing. The
        // generator is a live `UIImpactFeedbackGenerator`, used on the main thread.
        unsafe { msg_send![generator, impactOccurredWithIntensity: intensity.min(1.0)] }
    });
}

/// Plays one feedback.
pub fn play(feedback: Feedback) {
    // SAFETY, for each call below: the generator is a live object of the class that has the method, used on the main
    // thread. `impactOccurred` and `selectionChanged` take nothing, `notificationOccurred:` takes a valid
    // `UINotificationFeedbackType` (an `NSInteger`), and all three return nothing.
    let impact = |style| with_generator(IMPACT, style, |g| unsafe { msg_send![g, impactOccurred] });
    let notify = |kind: isize| {
        with_generator(NOTIFICATION, 6, |g| unsafe {
            msg_send![g, notificationOccurred: kind]
        })
    };
    // The numbers are UIKit's own, from its headers.
    match feedback {
        Feedback::Selection => with_generator(SELECTION, SELECTION_SLOT, |g| unsafe {
            msg_send![g, selectionChanged]
        }),
        Feedback::Light => impact(0),
        Feedback::Medium => impact(MEDIUM),
        Feedback::Heavy => impact(2),
        Feedback::Soft => impact(3),
        Feedback::Rigid => impact(4),
        Feedback::Success => notify(0),
        Feedback::Warning => notify(1),
        Feedback::Error => notify(2),
    }
}
