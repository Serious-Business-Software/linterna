//! The phone's motion sensors through Core Motion's `CMMotionManager`, polled once a frame, which is what Apple
//! advises for games. The framework is loaded when a game first asks, so no app links to it and one that never asks
//! never loads it.

use objc2::encode::{Encode, Encoding};
use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2_foundation::NSString;
use std::cell::RefCell;
use std::ffi::{c_char, c_int, c_void};

/// The time between samples asked for, in seconds; Apple says phones usually manage at least 100 a second.
const INTERVAL: f64 = 0.01;
const RTLD_LAZY: c_int = 1;

unsafe extern "C" {
    fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
}

/// `CMAcceleration`, in g.
#[repr(C)]
#[derive(Clone, Copy)]
struct CmAcceleration([f64; 3]);
// SAFETY: matches Core Motion's `struct { double x, y, z; }`, an unnamed struct in a typedef.
unsafe impl Encode for CmAcceleration {
    const ENCODING: Encoding = Encoding::Struct("?", &[f64::ENCODING; 3]);
}

/// `CMQuaternion`.
#[repr(C)]
#[derive(Clone, Copy)]
struct CmQuaternion([f64; 4]);
// SAFETY: matches Core Motion's `struct { double x, y, z, w; }`, an unnamed struct in a typedef.
unsafe impl Encode for CmQuaternion {
    const ENCODING: Encoding = Encoding::Struct("?", &[f64::ENCODING; 4]);
}

/// The latest `CMDeviceMotion`, in the phone's own axes.
#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub gravity: [f64; 3],
    pub user_acceleration: [f64; 3],
    /// `attitude.quaternion`: x, y, z, w.
    pub attitude: [f64; 4],
    /// Seconds since the phone started.
    pub timestamp: f64,
}

enum Sensor {
    Untried,
    Missing,
    /// The app's one manager, and whether it is running.
    Ready(Retained<AnyObject>, bool),
}

thread_local! {
    static SENSOR: RefCell<Sensor> = const { RefCell::new(Sensor::Untried) };
}

/// The latest sample, starting the sensor if it is not running. `None` until the first sample, when the player has
/// refused, and on a device with no sensor.
pub fn read() -> Option<Sample> {
    SENSOR.with_borrow_mut(|sensor| {
        if matches!(sensor, Sensor::Untried) {
            *sensor = manager().map_or(Sensor::Missing, |m| Sensor::Ready(m, false));
        }
        let Sensor::Ready(manager, running) = sensor else {
            return None;
        };
        // SAFETY: `manager` is a live `CMMotionManager` used on the main thread. The setter takes a double, start
        // takes nothing, and `deviceMotion` and `attitude` are getters whose objects are retained here. The struct
        // getters return the types above by value.
        unsafe {
            if !*running {
                let _: () = msg_send![&**manager, setDeviceMotionUpdateInterval: INTERVAL];
                let _: () = msg_send![&**manager, startDeviceMotionUpdates];
                *running = true;
            }
            let motion: Option<Retained<AnyObject>> = msg_send![&**manager, deviceMotion];
            let motion = motion?;
            let attitude: Option<Retained<AnyObject>> = msg_send![&*motion, attitude];
            let gravity: CmAcceleration = msg_send![&*motion, gravity];
            let push: CmAcceleration = msg_send![&*motion, userAcceleration];
            let quaternion: CmQuaternion = msg_send![&*attitude?, quaternion];
            Some(Sample {
                gravity: gravity.0,
                user_acceleration: push.0,
                attitude: quaternion.0,
                timestamp: msg_send![&*motion, timestamp],
            })
        }
    })
}

/// Stops the sensor, for the background. The next [`read`] starts it again.
pub fn stop() {
    SENSOR.with_borrow_mut(|sensor| {
        if let Sensor::Ready(manager, running @ true) = sensor {
            // SAFETY: `manager` is a live `CMMotionManager` used on the main thread; the method takes nothing.
            let _: () = unsafe { msg_send![&**manager, stopDeviceMotionUpdates] };
            *running = false;
        }
    });
}

/// The motion manager, or `None` with a line in the log when the app cannot use one.
fn manager() -> Option<Retained<AnyObject>> {
    if !has_usage_text() {
        // Apple ends an app that reads motion data without this text.
        eprintln!(
            "no motion: the app has no NSMotionUsageDescription; set `motion` under [package.metadata.linterna]"
        );
        return None;
    }
    let path = c"/System/Library/Frameworks/CoreMotion.framework/CoreMotion";
    // SAFETY: `path` is a NUL-terminated string naming a system framework, which stays loaded for the process.
    unsafe { dlopen(path.as_ptr(), RTLD_LAZY) };
    let class = AnyClass::get(c"CMMotionManager")?;
    // SAFETY: `new` returns a retained `CMMotionManager`, and `isDeviceMotionAvailable` is a getter for a `BOOL`.
    let (manager, available): (Retained<AnyObject>, bool) = unsafe {
        let manager: Retained<AnyObject> = msg_send![class, new];
        let available = msg_send![&*manager, isDeviceMotionAvailable];
        (manager, available)
    };
    if !available {
        eprintln!("no motion: this device has no motion sensor");
    }
    available.then_some(manager)
}

fn has_usage_text() -> bool {
    let Some(class) = AnyClass::get(c"NSBundle") else {
        return false;
    };
    let key = NSString::from_str("NSMotionUsageDescription");
    // SAFETY: `mainBundle` always returns the app's bundle, and `objectForInfoDictionaryKey:` takes a string and
    // returns the value or nil.
    let text: Option<Retained<AnyObject>> = unsafe {
        let bundle: Retained<AnyObject> = msg_send![class, mainBundle];
        msg_send![&*bundle, objectForInfoDictionaryKey: &*key]
    };
    text.is_some()
}
