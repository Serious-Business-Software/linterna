//! Heat and Low Power Mode through Foundation's `NSProcessInfo`.

use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool};

fn process_info() -> Option<Retained<AnyObject>> {
    let class = AnyClass::get(c"NSProcessInfo")?;
    // SAFETY: `+[NSProcessInfo processInfo]` takes nothing and returns the shared, non-null object.
    unsafe { msg_send![class, processInfo] }
}

/// `NSProcessInfoThermalState`: 0 nominal, 1 fair, 2 serious, 3 critical.
pub fn thermal_state() -> isize {
    // SAFETY: `thermalState` is a getter for an `NSInteger` enum, on iOS 11 and later.
    process_info().map_or(0, |info| unsafe { msg_send![&*info, thermalState] })
}

/// Whether the player has turned on Low Power Mode.
pub fn low_power_mode() -> bool {
    process_info().is_some_and(|info| {
        // SAFETY: `isLowPowerModeEnabled` is a getter for a `BOOL`, on iOS 9 and later.
        let on: Bool = unsafe { msg_send![&*info, isLowPowerModeEnabled] };
        on.as_bool()
    })
}
