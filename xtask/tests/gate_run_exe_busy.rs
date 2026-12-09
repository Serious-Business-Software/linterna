//! The answer-key override runs each test executable through the busy-retry spawn, so a fake test binary that is
//! still held open by a writer starts once it is closed instead of reporting no exit code (F-176). On Linux this
//! made `gate_override_backstops` fail now and then.

use std::os::unix::fs::PermissionsExt;
use std::time::Duration;
use xtask::gate::checks::tests::{Exe, run_exe};

#[test]
fn a_test_binary_held_open_for_writing_runs_once_it_is_closed() {
    let dir = std::env::temp_dir().join(format!("linterna-run-exe-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("fake");
    let mut file = std::fs::File::create(&path).unwrap();
    std::io::Write::write_all(&mut file, b"#!/bin/sh\necho \"args: $*\"\nexit 5\n").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    let held = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        drop(file);
    });
    let exe = Exe {
        name: "fake".into(),
        path,
        dir: dir.clone(),
    };
    let (code, out) = run_exe(&exe, &["--list"]);
    held.join().unwrap();
    assert_eq!(code, Some(5), "{out}");
    assert!(out.contains("args: --list"), "{out}");
    std::fs::remove_dir_all(&dir).unwrap();
}
