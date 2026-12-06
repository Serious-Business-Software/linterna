use std::ffi::OsStr;
use std::process::Command;
use xtask::gate::env::scrub;

/// Every child the gate starts goes through `scrub`, so its tests never open real audio or gamepad devices: the
/// result must not depend on which devices the machine running the gate happens to have.
#[test]
fn every_gate_child_runs_with_devices_disabled() {
    let mut cmd = Command::new("true");
    scrub(&mut cmd);
    let value = cmd
        .get_envs()
        .find(|(k, _)| *k == OsStr::new("LINTERNA_NO_DEVICES"))
        .and_then(|(_, v)| v);
    assert_eq!(value, Some(OsStr::new("1")));
}
