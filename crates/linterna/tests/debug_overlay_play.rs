//! A game gets the debug overlay for free: `linterna::play` starts it hidden with F3 on, `debug_overlay(true)`
//! starts it shown, and a game that sets `Game::DEBUG_OVERLAY_KEY` to false keeps F3 for itself.

use linterna::prelude::*;
use linterna::runtime::input::{DeviceEvent, KeyCode};
use linterna::runtime::overlay::DebugOverlay;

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

/// Uses F3 itself, so turns the overlay's key off.
struct OwnsF3;

impl Game for OwnsF3 {
    type Config = u32;
    type State = u32;
    const NAME: &'static str = "owns-f3";
    const TICK_RATE: u32 = 60;
    const DEBUG_OVERLAY_KEY: bool = false;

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

const F3: DeviceEvent = DeviceEvent::Key(KeyCode::F3, true);

#[test]
fn by_default_the_overlay_starts_hidden_with_f3_on() {
    const { assert!(Still::DEBUG_OVERLAY_KEY) };
    let mut overlay = linterna::play::<Still>(0).overlay();
    assert_eq!(overlay, DebugOverlay::new(false, true));
    assert!(overlay.takes(&F3));
    assert!(overlay.is_shown());
}

#[test]
fn the_builder_starts_it_shown() {
    let overlay = linterna::play::<Still>(0).debug_overlay(true).overlay();
    assert!(overlay.is_shown());
    assert!(overlay.key_enabled());
    let off_again = linterna::play::<Still>(0)
        .debug_overlay(true)
        .debug_overlay(false)
        .overlay();
    assert!(!off_again.is_shown());
}

#[test]
fn a_game_can_turn_the_key_off() {
    let mut overlay = linterna::play::<OwnsF3>(0).overlay();
    assert!(!overlay.key_enabled());
    assert!(!overlay.takes(&F3), "F3 goes to the game");
    assert!(!overlay.is_shown());
    let shown = linterna::play::<OwnsF3>(0).debug_overlay(true).overlay();
    assert!(shown.is_shown(), "it can still start shown, with no key");
    assert_eq!(
        DebugOverlay::for_game::<OwnsF3>(true),
        DebugOverlay::new(true, false)
    );
    assert_eq!(
        DebugOverlay::for_game::<Still>(false),
        DebugOverlay::new(false, true)
    );
}
