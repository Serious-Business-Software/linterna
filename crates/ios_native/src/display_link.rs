//! A `CADisplayLink`: it asks the screen for a frame rate, and pulses when a frame is due. A pulse also wakes winit's
//! event loop, which runs on the same run loop.

use objc2::encode::{Encode, Encoding};
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool, NSObject};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_foundation::NSString;
use std::cell::{Cell, RefCell};

/// `CAFrameRateRange`: the least, the most and the preferred frames a second.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct RateRange {
    least: f32,
    most: f32,
    preferred: f32,
}

// SAFETY: matches Apple's `CAFrameRateRange`, three `float`s in this order.
unsafe impl Encode for RateRange {
    const ENCODING: Encoding = Encoding::Struct(
        "CAFrameRateRange",
        &[f32::ENCODING, f32::ENCODING, f32::ENCODING],
    );
}

thread_local! {
    static LINK: RefCell<Option<Retained<AnyObject>>> = const { RefCell::new(None) };
    static PULSED: Cell<bool> = const { Cell::new(false) };
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and this class has no instance variables and no `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "LinternaPulse"]
    struct Pulse;

    impl Pulse {
        // SAFETY: a display link calls its selector with itself as the only argument and takes no return value.
        #[unsafe(method(pulse:))]
        fn pulse(&self, _link: &AnyObject) {
            PULSED.set(true);
        }
    }
);

/// Pulses at a rate in `[least, most, preferred]` from now on. False when the link cannot be made.
pub fn run([least, most, preferred]: [f32; 3]) -> bool {
    LINK.with_borrow_mut(|link| {
        if link.is_none() {
            *link = make();
        }
        let Some(link) = link.as_ref() else {
            return false;
        };
        let range = RateRange {
            least,
            most,
            preferred,
        };
        // SAFETY: `link` is a live display link on the main thread, and both are its setters (iOS 15 and later; the
        // engine needs 16).
        unsafe {
            let _: () = msg_send![&**link, setPreferredFrameRateRange: range];
            let _: () = msg_send![&**link, setPaused: Bool::NO];
        }
        true
    })
}

fn make() -> Option<Retained<AnyObject>> {
    let mtm = MainThreadMarker::new()?;
    let (links, loops) = (
        AnyClass::get(c"CADisplayLink")?,
        AnyClass::get(c"NSRunLoop")?,
    );
    let common = NSString::from_str("kCFRunLoopCommonModes");
    // SAFETY: `init` of an `NSObject` subclass without instance variables. The link keeps its target alive, and the
    // selector is the method above. `mainRunLoop` returns the shared run loop, and the mode is the value of
    // `NSRunLoopCommonModes`.
    unsafe {
        let target: Retained<Pulse> = msg_send![Pulse::alloc(mtm), init];
        let link: Option<Retained<AnyObject>> =
            msg_send![links, displayLinkWithTarget: &*target, selector: sel!(pulse:)];
        let link = link?;
        let main: Retained<AnyObject> = msg_send![loops, mainRunLoop];
        let _: () = msg_send![&*link, addToRunLoop: &*main, forMode: &*common];
        Some(link)
    }
}

/// Stops the pulses and gives up the rate.
pub fn pause() {
    LINK.with_borrow(|link| {
        if let Some(link) = link {
            // SAFETY: a setter of a live display link, on the main thread.
            let _: () = unsafe { msg_send![&**link, setPaused: Bool::YES] };
        }
    });
    PULSED.set(false);
}

/// Whether the link pulsed since the last call.
pub fn take_pulse() -> bool {
    PULSED.replace(false)
}

/// The most frames a second the screen can show.
pub fn fastest_rate() -> u32 {
    let Some(screens) = AnyClass::get(c"UIScreen") else {
        return 60;
    };
    // SAFETY: `mainScreen` returns the shared screen and `maximumFramesPerSecond` is its `NSInteger` getter.
    let hz: isize = unsafe {
        let screen: Retained<AnyObject> = msg_send![screens, mainScreen];
        msg_send![&*screen, maximumFramesPerSecond]
    };
    u32::try_from(hz).unwrap_or(60)
}

/// Whether iOS lets this app draw more than 60 frames a second: always on an iPad, and on an iPhone when the
/// Info.plist says `CADisableMinimumFrameDurationOnPhone`.
pub fn may_pass_60() -> bool {
    let (Some(devices), Some(bundles)) = (AnyClass::get(c"UIDevice"), AnyClass::get(c"NSBundle"))
    else {
        return false;
    };
    let key = NSString::from_str("CADisableMinimumFrameDurationOnPhone");
    // SAFETY: `currentDevice` and `mainBundle` return shared objects, `userInterfaceIdiom` is an `NSInteger` enum in
    // which 1 is the iPad, and an Info.plist boolean is an `NSNumber`, asked for `boolValue` only if it has one.
    unsafe {
        let device: Retained<AnyObject> = msg_send![devices, currentDevice];
        let idiom: isize = msg_send![&*device, userInterfaceIdiom];
        let bundle: Retained<AnyObject> = msg_send![bundles, mainBundle];
        let value: Option<Retained<AnyObject>> =
            msg_send![&*bundle, objectForInfoDictionaryKey: &*key];
        let asked = value.is_some_and(|value| {
            let has: Bool = msg_send![&*value, respondsToSelector: sel!(boolValue)];
            has.as_bool() && {
                let on: Bool = msg_send![&*value, boolValue];
                on.as_bool()
            }
        });
        idiom == 1 || asked
    }
}
