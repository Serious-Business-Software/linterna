//! The device's clock for live play (E4 rules 12 and 13): the local date, session seeds and wall-clock seconds.

use super::HostClock;
use game::launch::LocalDate;
use std::hash::{BuildHasher, Hasher};
use std::time::{SystemTime, UNIX_EPOCH};

/// The real device: the local date in the device's own time zone (the system zone on desktop, Settings' zone on
/// iOS), seeds from the operating system's hashing keys mixed with the time, and the wall clock.
#[derive(Debug, Default)]
pub struct DeviceClock {
    draws: u64,
}

impl DeviceClock {
    pub fn new() -> DeviceClock {
        DeviceClock::default()
    }
}

/// Seconds since 1970 UTC and the nanoseconds within the second (negative seconds before 1970).
fn now() -> (i64, u32) {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(since) => (
            i64::try_from(since.as_secs()).unwrap_or(i64::MAX),
            since.subsec_nanos(),
        ),
        Err(before) => {
            let before = before.duration();
            (-i64::try_from(before.as_secs()).unwrap_or(i64::MAX), 0)
        }
    }
}

/// The device's offset from UTC at `secs`, in seconds east.
#[cfg(not(any(target_os = "ios", target_os = "android", target_arch = "wasm32")))]
fn offset_at(secs: i64) -> Option<i64> {
    static WARNED: std::sync::Once = std::sync::Once::new();
    let at = jiff::Timestamp::from_second(secs).ok()?;
    let zone = jiff::tz::TimeZone::try_system().unwrap_or_else(|e| {
        WARNED.call_once(|| {
            eprintln!("profile: the system time zone is unknown ({e}); dates are in UTC")
        });
        jiff::tz::TimeZone::UTC
    });
    Some(i64::from(zone.to_offset(at).seconds()))
}

#[cfg(target_os = "ios")]
fn offset_at(_: i64) -> Option<i64> {
    ios_native::clock::utc_offset_secs()
}

#[cfg(target_os = "android")]
fn offset_at(_: i64) -> Option<i64> {
    android_native::clock::utc_offset_secs()
}

#[cfg(target_arch = "wasm32")]
fn offset_at(_: i64) -> Option<i64> {
    None
}

impl HostClock for DeviceClock {
    fn today(&mut self) -> Option<LocalDate> {
        let (secs, _) = now();
        LocalDate::from_unix(secs, i32::try_from(offset_at(secs)?).ok()?)
    }

    fn entropy(&mut self) -> u32 {
        let (secs, nanos) = now();
        self.draws = self.draws.wrapping_add(1);
        let mut hasher = std::hash::RandomState::new().build_hasher();
        hasher.write_i64(secs);
        hasher.write_u32(nanos);
        hasher.write_u64(self.draws);
        let hash = hasher.finish();
        (hash ^ (hash >> 32)) as u32
    }

    fn wall_secs(&mut self) -> i64 {
        now().0
    }
}

/// The driver a desktop or iOS window gives a game with `Game::LAUNCH_CONTEXT`: its profile in the slot
/// `profile_slot(G::NAME)` of `slots` (none with `None`), the device clock, `capabilities` and `seeds`. `None` for
/// any other game, which then plays exactly as before. The load warning, if any, is printed.
pub fn window_driver<G: game::Game>(
    slots: Option<crate::saves::SaveSlots>,
    capabilities: game::launch::Capabilities,
    seeds: super::SeedPolicy,
) -> Option<super::LaunchDriver<super::SlotProfile, DeviceClock>> {
    if !G::LAUNCH_CONTEXT {
        return None;
    }
    let store = slots.map(|slots| super::SlotProfile::new(slots, G::NAME));
    let (driver, warning) =
        super::LaunchDriver::live::<G>(store, DeviceClock::new(), capabilities, seeds);
    if let Some(warning) = warning {
        eprintln!("profile: {warning}");
    }
    Some(driver)
}
