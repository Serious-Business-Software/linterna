//! Starting the modal CLI retries while the program file is busy (`ETXTBSY`), which Linux reports for a script that
//! was just written while another thread's fork still holds it open (F-175).

use std::os::unix::fs::PermissionsExt;
use std::process::Command;
use std::time::Duration;
use xtask::gate::remote::spawn_retrying_busy;

#[test]
fn a_program_held_open_for_writing_starts_once_it_is_closed() {
    let dir = std::env::temp_dir().join(format!("linterna-busy-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("fake");
    let mut file = std::fs::File::create(&path).unwrap();
    std::io::Write::write_all(&mut file, b"#!/bin/sh\nexit 7\n").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    let held = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        drop(file);
    });
    let mut cmd = Command::new(&path);
    let status = spawn_retrying_busy(&mut cmd, 40, Duration::from_millis(25))
        .expect("starts once the writer closes it")
        .wait()
        .unwrap();
    held.join().unwrap();
    assert_eq!(status.code(), Some(7));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_missing_program_fails_at_once() {
    let mut cmd = Command::new("/nonexistent/linterna-no-such-program");
    let started = std::time::Instant::now();
    let err = spawn_retrying_busy(&mut cmd, 40, Duration::from_millis(100)).unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::NotFound);
    assert!(started.elapsed() < Duration::from_millis(100));
}
