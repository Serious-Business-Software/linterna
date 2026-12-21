//! `cargo xtask release` offers the engine's own platform builders, each under the name it is chosen by.

use xtask::platform_builders;

#[test]
fn the_release_command_builds_for_the_web() {
    let all = platform_builders();
    let web = all.choose(&["web".to_string()]).unwrap();
    assert_eq!(web.len(), 1);
    assert_eq!(web[0].platform(), "web");
}

#[test]
fn a_platform_without_a_builder_is_refused() {
    assert!(platform_builders().choose(&["abacus".into()]).is_err());
}
