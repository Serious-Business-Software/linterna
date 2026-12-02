//! Loading a game config with `--set` overrides and advancing a session, without the `linterna` tool.

use runtime::config::{Common, load_config, session_at};

const PONG: &str = include_str!("../../pong/pong.json");

#[test]
fn a_pong_bot_match_hashes_as_the_desktop_tool_does() {
    let common = Common {
        sets: vec!["/p1=\"bot\"".into(), "/p2=\"bot\"".into()],
        ..Common::default()
    };
    let session = session_at::<pong::Pong>(PONG, &common, 3600).unwrap();
    assert_eq!(session.hash().to_hex(), "125a5681757a3348");
}

#[test]
fn a_set_of_the_wrong_type_names_its_pointer() {
    let common = Common {
        sets: vec!["/p2=5".into()],
        ..Common::default()
    };
    let e = load_config::<pong::Pong>(PONG, &common).unwrap_err();
    assert!(format!("{e:#}").contains("/p2"), "{e:#}");
}

#[test]
fn the_default_is_seed_one_with_no_file_or_sets() {
    let c = Common::default();
    assert_eq!(
        (c.seed, c.config.is_none(), c.sets.is_empty()),
        (1, true, true)
    );
}
