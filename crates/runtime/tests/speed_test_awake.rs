//! A phone's screen is kept on from the first section of a speed test until the end of the last.

use game::Event;
use game::speed_test::{DONE, SECTION};
use runtime::speed_test::{SpeedLog, SpeedTest};

#[test]
fn a_phone_stays_awake_until_the_last_section_ends() {
    let event = |kind, id| Event { kind, id, value: 0 };
    let mut log = SpeedLog::new(SpeedTest {
        sections: &["plain", "lights"],
        file: None,
    });
    assert!(!log.measuring());
    log.events(&[event(SECTION, 0)]);
    assert!(log.measuring());
    log.events(&[]);
    assert!(log.measuring(), "a tick without news");
    log.events(&[event(SECTION, 1)]);
    assert!(log.measuring(), "from one section to the next");
    log.events(&[event(DONE, 0)]);
    assert!(!log.measuring());
}
