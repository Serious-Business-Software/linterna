//! Resize and fold contract: when an iPad is asked not to turn its screen under a game that is played by tilting.

use game::platform::Orientation::{Landscape, Portrait};
use runtime::input::ScreenTurn;
use runtime::window::holds_turn;

#[test]
fn a_tilt_game_holds_the_screen_once_it_is_the_right_way_up() {
    let sideways = [ScreenTurn::Left, ScreenTurn::Right];
    let upright = [ScreenTurn::None, ScreenTurn::Half];
    for (played, right, wrong) in [
        (Landscape, sideways, upright),
        (Portrait, upright, sideways),
    ] {
        for turn in right {
            assert!(holds_turn(true, played, Some(turn)));
            assert!(!holds_turn(false, played, Some(turn)), "no tilting");
        }
        for turn in wrong {
            assert!(!holds_turn(true, played, Some(turn)), "it may still turn");
        }
        assert!(!holds_turn(true, played, None), "before there is a scene");
    }
}
