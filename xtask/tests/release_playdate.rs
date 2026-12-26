//! `cargo xtask release` registers the Playdate builder alongside the desktop, mobile and web builders.

use xtask::platform_builders;

#[test]
fn the_release_command_offers_the_playdate_builder() {
    let all = platform_builders();
    let chosen = all.choose(&["playdate".to_string()]).unwrap();
    let names: Vec<&str> = chosen.iter().map(|b| b.platform()).collect();
    assert_eq!(names, ["playdate"]);
}
