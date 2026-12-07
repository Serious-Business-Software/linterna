//! A game sets its own default bindings through `linterna::play`: a whole map, or extra sources on top of the
//! engine's defaults, and a source that does not parse is an error rather than a silent default.

use linterna::bindings::{Action, ActionMap, InputSource};
use linterna::prelude::*;

struct Still;

impl Game for Still {
    type Config = u32;
    type State = u32;
    const NAME: &'static str = "still";
    const TICK_RATE: u32 = 60;

    fn init(config: &u32, _seed: u32) -> Result<u32, ConfigError> {
        Ok(*config)
    }

    fn tick(_: &mut u32, _: &Inputs, _: &mut TickCtx) {}

    fn hash(state: &u32, h: &mut StateHasher) {
        h.write_u32(*state);
    }

    fn draw(_: &u32, _: &mut DrawList) {}

    fn view(_: &u32) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(10),
        }
    }
}

fn key(name: &str) -> InputSource {
    InputSource::parse(&format!("key:{name}")).unwrap()
}

#[test]
fn without_bindings_the_engine_defaults_apply() {
    let map = linterna::play::<Still>(0).action_map().unwrap();
    assert_eq!(map, ActionMap::default());
}

#[test]
fn bind_adds_sources_to_the_defaults() {
    let map = linterna::play::<Still>(0)
        .bind(0, Action::MoveLeft, "key:ArrowLeft")
        .bind(0, Action::Action, "key:ArrowUp")
        .bind(0, Action::MoveLeft, "key:ArrowLeft")
        .action_map()
        .unwrap();
    let left = map.sources(0, Action::MoveLeft);
    assert_eq!(left[0], key("KeyA"));
    assert_eq!(left.iter().filter(|s| **s == key("ArrowLeft")).count(), 1);
    assert!(map.sources(0, Action::Action).contains(&key("ArrowUp")));
    assert!(map.sources(0, Action::Action).contains(&key("KeyJ")));
    assert_eq!(
        map.sources(1, Action::MoveLeft),
        ActionMap::default().sources(1, Action::MoveLeft)
    );
}

#[test]
fn a_whole_map_replaces_the_defaults() {
    let mut mine = ActionMap::default();
    mine.rebind(0, Action::Start, vec![key("KeyP")]).unwrap();
    let map = linterna::play::<Still>(0)
        .bindings(mine.clone())
        .bind(0, Action::Start, "key:Enter")
        .action_map()
        .unwrap();
    assert_eq!(map.sources(0, Action::Start), [key("KeyP"), key("Enter")]);
    mine.bind(0, Action::Start, key("Enter")).unwrap();
    assert_eq!(map, mine);
}

#[test]
fn a_bad_source_is_an_error() {
    let play = linterna::play::<Still>(0).bind(0, Action::Start, "key:NoSuchKey");
    assert!(play.action_map().is_err());
    let play = linterna::play::<Still>(0).bind(7, Action::Start, "key:Enter");
    assert!(play.action_map().is_err());
}
