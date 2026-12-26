//! `cargo xtask release` registers the Linux and Windows desktop builders alongside the original four.

use xtask::platform_builders;

#[test]
fn the_release_command_offers_linux_and_windows_builders() {
    let all = platform_builders();
    let chosen = all
        .choose(&["linux".to_string(), "windows".to_string()])
        .unwrap();
    let names: Vec<&str> = chosen.iter().map(|b| b.platform()).collect();
    assert_eq!(names, ["linux", "windows"]);
}
