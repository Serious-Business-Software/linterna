//! What is a little way in the ground is lifted out of it, and not shot.

mod on_ground;

use fixed::{Fx, QuatFx};
use on_ground::*;

#[test]
fn a_crate_that_stands_in_the_ground_comes_out_slowly() {
    for shape in [cube(500), ball(500), capsule()] {
        let mut w = world();
        w.add_field(flat(), mm(600)).unwrap();
        let low = if shape == capsule() { 900 } else { 500 };
        let id = drop(&mut w, shape, at(40, low - 300, 70), QuatFx::IDENTITY);
        let mut fastest = Fx::ZERO;
        for _ in 0..90 {
            w.step_world();
            fastest = fastest.max(w.body_state(id).unwrap().velocity.linear.length());
        }
        assert!(fastest < mm(1800), "{fastest:?}");
        near(place(&w, id), at(40, low, 70), 20);
    }
}
