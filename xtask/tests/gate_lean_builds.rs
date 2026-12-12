use std::ffi::OsStr;
use std::process::Command;
use xtask::gate::env::scrub;

fn env_of<'a>(cmd: &'a Command, name: &str) -> Option<&'a OsStr> {
    cmd.get_envs()
        .find(|(k, _)| *k == OsStr::new(name))
        .and_then(|(_, v)| v)
}

/// Gate builds are one-shot, so they skip incremental state and keep only line tables as debug info: each gate
/// writes a fraction of the bytes, and panics still name the file and line.
#[test]
fn every_gate_child_builds_without_incremental_state_or_full_debug_info() {
    let mut cmd = Command::new("true");
    scrub(&mut cmd);
    assert_eq!(env_of(&cmd, "CARGO_INCREMENTAL"), Some(OsStr::new("0")));
    assert_eq!(
        env_of(&cmd, "CARGO_PROFILE_DEV_DEBUG"),
        Some(OsStr::new("line-tables-only"))
    );
}
