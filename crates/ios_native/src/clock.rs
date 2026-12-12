//! The device's offset from UTC, for the local date a launch context carries (E4), through Foundation's
//! `NSTimeZone`, which follows the time zone set in Settings.

use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};

/// The local time zone's offset from UTC now, in seconds east of Greenwich, or `None` where Foundation has none.
pub fn utc_offset_secs() -> Option<i64> {
    let class = AnyClass::get(c"NSTimeZone")?;
    // SAFETY: `+[NSTimeZone resetSystemTimeZone]` takes nothing and returns nothing; it drops Foundation's cached
    // zone so a change in Settings since the last read is seen. The class was found above.
    let _: () = unsafe { msg_send![class, resetSystemTimeZone] };
    // SAFETY: `+[NSTimeZone localTimeZone]` takes nothing and returns a retained, non-null time zone object; the
    // class was found above. Foundation's time zone calls are safe on any thread.
    let zone: Option<Retained<AnyObject>> = unsafe { msg_send![class, localTimeZone] };
    let zone = zone?;
    // SAFETY: `-[NSTimeZone secondsFromGMT]` takes nothing and returns an `NSInteger` (an `isize` on 64-bit iOS);
    // `zone` is a live `NSTimeZone`.
    let secs: isize = unsafe { msg_send![&*zone, secondsFromGMT] };
    i64::try_from(secs).ok()
}
