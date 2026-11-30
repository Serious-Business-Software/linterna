use app::gfx::LostStreak;
use app::keys::Keys;
use winit::keyboard::KeyCode;

#[test]
fn nothing_held_leaves_the_script_in_charge() {
    assert_eq!(Keys::default().override_input(), None);
}

#[test]
fn wasd_and_arrows_both_move() {
    let mut k = Keys::default();
    assert!(k.press(KeyCode::KeyD, true));
    assert_eq!(k.override_input(), Some([1, 0]));
    assert!(k.press(KeyCode::ArrowUp, true));
    assert_eq!(k.override_input(), Some([1, 1]));
    k.press(KeyCode::KeyD, false);
    k.press(KeyCode::ArrowUp, false);
    assert_eq!(k.override_input(), None);
}

#[test]
fn other_keys_are_not_movement_keys() {
    assert!(!Keys::default().press(KeyCode::KeyQ, true));
}

#[test]
fn opposite_keys_mean_standing_still_not_the_script() {
    let mut k = Keys::default();
    k.press(KeyCode::KeyW, true);
    k.press(KeyCode::KeyS, true);
    assert_eq!(k.override_input(), Some([0, 0]));
}

#[test]
fn losing_focus_releases_every_key() {
    let mut k = Keys::default();
    k.press(KeyCode::KeyA, true);
    k.press(KeyCode::KeyW, true);
    k.clear();
    assert_eq!(k.override_input(), None);
}

#[test]
fn a_lost_surface_is_fatal_on_the_fourth_hit_in_a_row() {
    let mut s = LostStreak::default();
    assert!(!s.hit() && !s.hit() && !s.hit());
    assert!(s.hit());
    s.reset();
    assert!(!s.hit());
}
