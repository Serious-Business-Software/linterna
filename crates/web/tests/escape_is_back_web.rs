//! The browser player gives Escape to a game that owns it (HG-3): `Game::ESCAPE` set to `EscapeKey::Back` makes it
//! player one's Back, as in the desktop window, also with the game's or the page's own bindings.

use game::{ConfigError, EscapeKey, Game, Inputs, Space, StateHasher, TickCtx, WorldPos, buttons};
use render::present::Camera;
use runtime::bindings::ActionMap;
use runtime::input::{DefaultResolver, DeviceEvent, HostEvent, KeyCode, LiveInput};

/// Owns Escape when `BACK` is set.
struct Toy<const BACK: bool>;

impl<const BACK: bool> Game for Toy<BACK> {
    type Config = ();
    type State = ();
    const NAME: &'static str = "Toy";
    const TICK_RATE: u32 = 60;
    const ESCAPE: EscapeKey = match BACK {
        true => EscapeKey::Back,
        false => EscapeKey::Quits,
    };
    fn init(_: &(), _: u32) -> Result<(), ConfigError> {
        Ok(())
    }
    fn tick(_: &mut (), _: &Inputs, _: &mut TickCtx) {}
    fn hash(_: &(), _: &mut StateHasher) {}
}

/// Player one's buttons with `key` held.
fn held<G: Game>(map: &ActionMap, shell: bool, key: KeyCode) -> u16 {
    let map = web::game_live_bindings::<G>(map, shell).unwrap();
    let mut live = LiveInput::new(map, [1280, 720]);
    live.ingest(&[HostEvent::Device(DeviceEvent::Key(key, true))]);
    let camera = Camera::follow(WorldPos::default(), 10., 16. / 9.);
    let inputs = live.sample(&DefaultResolver, &camera, Space::World);
    inputs.players[0].buttons
}

#[test]
fn escape_is_back_only_where_the_game_owns_it() {
    let map = ActionMap::default();
    assert_eq!(
        held::<Toy<true>>(&map, false, KeyCode::Escape),
        buttons::BACK
    );
    assert_eq!(held::<Toy<false>>(&map, false, KeyCode::Escape), 0);
    assert_eq!(
        held::<Toy<false>>(&map, true, KeyCode::Escape),
        buttons::BACK
    );
}

#[test]
fn a_games_own_back_keys_stay() {
    let own = r#"{"players": [{"back": ["key:KeyQ"]}]}"#;
    let map = web::parse_bindings_json(own).unwrap();
    for key in [KeyCode::KeyQ, KeyCode::Escape] {
        assert_eq!(
            held::<Toy<true>>(&map, false, key),
            buttons::BACK,
            "{key:?}"
        );
    }
}
