//! The runtime's own reading of `LINTERNA_NO_DEVICES`, so gamepads do not need the audio crate.

use runtime::devices::disabled_value;

#[test]
fn empty_and_zero_leave_devices_enabled() {
    assert!(!disabled_value(""));
    assert!(!disabled_value("0"));
}

#[test]
fn any_other_value_disables_devices() {
    assert!(disabled_value("1"));
    assert!(disabled_value("yes"));
}
