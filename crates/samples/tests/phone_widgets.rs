//! The phone sample's buttons and scores keep clear of the camera strip of a closed iPhone Duo on its side.

use linterna::prelude::*;
use linterna::screenshot::Screenshots;
use samples::phone::{Phone, PhoneConfig};

#[test]
fn the_buttons_keep_clear_of_a_closed_phones_camera() {
    let s = Session::<Phone>::new(PhoneConfig::default(), 1, 1).unwrap();
    let mut shots = Screenshots::new().unwrap();
    shots.set_device([0, 0, 252, 102], true);
    let closed = shots.image(&s, [2034, 1398]).unwrap();
    // The background just inside the strip, at every height the buttons have.
    let corner = closed.pixel(1900, 1200);
    for y in (920..1240).step_by(20) {
        assert_eq!(closed.pixel(1900, y), corner, "a button at {y}");
    }
}
