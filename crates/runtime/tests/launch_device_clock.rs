//! The device clock (E4): the local date follows the device's time zone, seeds differ from draw to draw, and the
//! wall clock is the system's. The time zone is set with `TZ` in a child run of this same test, because changing
//! the environment of a running test is not allowed.

use game::launch::LocalDate;
use runtime::launch::{DeviceClock, HostClock};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

const CHILD: &str = "LINTERNA_CLOCK_CHILD";

fn wall() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}

/// In a child run, prints the wall clock and today's date as `secs yyyymmdd` and returns true.
fn child() -> bool {
    if std::env::var_os(CHILD).is_none() {
        return false;
    }
    let mut clock = DeviceClock::new();
    let date = clock.today().map_or(0, LocalDate::yyyymmdd);
    println!("clock: {} {date}", clock.wall_secs());
    true
}

/// Runs this test again under `TZ=zone` and returns the wall clock and date it saw.
fn date_in(zone: &str) -> (i64, u32) {
    let out = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "dates_follow_the_device_time_zone",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(CHILD, "1")
        .env("TZ", zone)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text
        .lines()
        .find_map(|l| l.split_once("clock: ").map(|(_, rest)| rest))
        .unwrap_or_else(|| panic!("{text}"));
    let (secs, date) = line.split_once(' ').unwrap();
    (secs.parse().unwrap(), date.parse().unwrap())
}

#[test]
fn dates_follow_the_device_time_zone() {
    if child() {
        return;
    }
    for (zone, offset) in [
        ("UTC0", 0),
        ("<+14>-14", 14 * 3600),
        ("<-12>12", -12 * 3600),
        ("<+0530>-5:30", 19_800),
    ] {
        let (secs, date) = date_in(zone);
        let expected = LocalDate::from_unix(secs, offset).unwrap().yyyymmdd();
        assert_eq!(date, expected, "TZ={zone} at {secs}");
    }
    let (_, east) = date_in("<+14>-14");
    let (_, west) = date_in("<-12>12");
    assert_ne!(east, west, "26 hours apart is always two dates");
}

#[test]
fn seeds_differ_and_the_wall_clock_is_the_systems() {
    let mut clock = DeviceClock::new();
    let seeds: Vec<u32> = (0..64).map(|_| clock.entropy()).collect();
    let mut unique = seeds.clone();
    unique.sort_unstable();
    unique.dedup();
    assert!(unique.len() >= 63, "{} distinct seeds of 64", unique.len());
    assert_ne!(DeviceClock::new().entropy(), DeviceClock::new().entropy());
    let (before, now, after) = (wall(), clock.wall_secs(), wall());
    assert!(before <= now && now <= after);
    assert!(clock.today().is_some(), "this machine has a time zone");
}
