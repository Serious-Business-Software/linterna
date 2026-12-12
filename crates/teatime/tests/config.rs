//! Teatime's config: `teatime.json` is the default, and settings that would break the scene are refused.

use linterna::prelude::*;
use teatime::{Teatime, TeatimeConfig};

#[test]
fn the_shipped_config_is_the_default() {
    let text = include_str!("../teatime.json");
    let config: TeatimeConfig = serde_json::from_str(text).unwrap();
    assert_eq!(config, TeatimeConfig::default());
    assert_eq!(config.chars_per_second, 30);
    assert_eq!(config.walk_speed, Fx::ONE);
    assert_eq!(config.transition_half, 24);
    assert_eq!(<Teatime as Game>::NAME, "teatime");
}

#[test]
fn a_still_or_runaway_walk_is_refused() {
    for raw in [0, -65536, 16 * 65536] {
        let config = TeatimeConfig {
            walk_speed: Fx(raw),
            ..TeatimeConfig::default()
        };
        let err = Teatime::init(&config, 1).expect_err("refused");
        assert!(format!("{err:?}").contains("walk_speed"), "{err:?}");
    }
}

#[test]
fn instant_lines_and_one_tick_transitions_are_allowed() {
    let config = TeatimeConfig {
        chars_per_second: 0,
        transition_half: 0,
        ..TeatimeConfig::default()
    };
    let state = Teatime::init(&config, 1).unwrap();
    let first = teatime::script::LINES[usize::from(state.talk[0])].text;
    assert!(
        state.writer.done(first, 60),
        "0 characters a second shows a line at once"
    );
    let config = TeatimeConfig {
        transition_half: 601,
        ..TeatimeConfig::default()
    };
    assert!(
        Teatime::init(&config, 1).is_err(),
        "a transition over 10 seconds is refused"
    );
}
