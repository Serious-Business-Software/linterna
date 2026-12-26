//! A crate that plays games builds with any mix of features (HG-7): `PlayOptions` has fields only some features add, and
//! another crate in the same build may turn one of them on, so there are defaults for the rest.

use runtime::game_runner::PlayOptions;

#[test]
fn the_defaults_play_a_game_without_extras() {
    let options = PlayOptions {
        exit_after_frames: Some(1),
        ..PlayOptions::default()
    };
    assert_eq!(options.exit_after_frames, Some(1));
    assert!(options.replay.is_none() && options.progress.is_none() && options.launch.is_none());
    assert!(options.screen_reader && !options.captions && !options.debug_overlay);
    assert_eq!(
        options.bug_reports.as_deref(),
        Some(runtime::bug_report::DEFAULT_DIR.as_ref())
    );
}

#[test]
fn linterna_takes_the_defaults_for_fields_it_does_not_know() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../linterna/src/lib.rs");
    let source = std::fs::read_to_string(path).unwrap();
    let (_, options) = source.split_once("game_runner::PlayOptions {").unwrap();
    let (fields, _) = options.split_once("\n        };").unwrap();
    assert!(fields.trim_end().ends_with("..Default::default()"));
}
