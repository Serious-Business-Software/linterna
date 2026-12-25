//! The prelude brings what a phone game reads: motion, fingers and the helpers that make sense of them.

use linterna::prelude::*;

#[test]
fn a_game_reads_tilt_shake_and_touches_with_the_prelude_alone() {
    let motion = Motion {
        down: [0, -45, -45],
        push: 40,
        ..Motion::default()
    };
    let mut inputs = Inputs {
        motion: Some(motion),
        ..Inputs::default()
    };
    inputs.fingers[1] = Some(Finger { pos: [900, 300] });
    let mut tilt = Tilt::default();
    assert_eq!(tilt.stick(inputs.motion), [Fx::ZERO; 2]);
    let mut shake = Shake::new(24, 2, 30);
    assert!(!shake.step(inputs.motion));
    assert!(shake.step(inputs.motion));
    let mut touches = Touches::default();
    touches.tick(&inputs.fingers);
    let landed: Vec<Touch> = touches.landed().collect();
    assert_eq!(landed[0].place, 1);
}
