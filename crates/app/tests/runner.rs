use app::runner::held_input;

#[test]
fn wasd_and_arrows_map_to_the_move_vector() {
    // Order: up, down, left, right.
    assert_eq!(held_input([false; 4]), [0, 0]);
    assert_eq!(held_input([true, false, false, false]), [0, 1]);
    assert_eq!(held_input([false, true, false, true]), [1, -1]);
    assert_eq!(held_input([false, false, true, false]), [-1, 0]);
}

#[test]
fn opposite_keys_cancel() {
    assert_eq!(held_input([true, true, true, true]), [0, 0]);
}
