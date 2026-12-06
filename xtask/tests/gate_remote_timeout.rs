use std::time::Duration;
use xtask::gate::remote::TIMEOUT;

/// A step-tier gate is about 15 minutes of checks plus container start and dependency builds, and several gates
/// share Modal at once, so both the local wait and the Modal function limit allow an hour; the local wait is longer,
/// so Modal reports its own timeout instead of the client being cut off.
#[test]
fn the_remote_gate_allows_an_hour() {
    assert_eq!(TIMEOUT, Duration::from_secs(65 * 60));
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("modal/gate.py");
    let gate_py = std::fs::read_to_string(&path).expect("xtask/modal/gate.py is readable");
    assert!(
        gate_py.contains("timeout=3600,"),
        "the Modal function timeout is not 3600 s"
    );
}
