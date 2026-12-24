use fixed::Fx;
use physics3d::{FixedPhysics3d, conformance};

#[test]
fn three_box_stack_rests_stably_on_floor_without_drifting() {
    let top_y = conformance::run_three_box_stack_ticks::<FixedPhysics3d>(180);
    assert!(
        (top_y - Fx::ratio(5, 2)).abs() <= Fx::ratio(1, 10),
        "top_y={top_y:?}"
    );
}
