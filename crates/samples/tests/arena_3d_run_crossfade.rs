#![cfg(feature = "d3")]

use linterna::game::{Inputs, session::Session};
use linterna::skel3d::AnimState3d;
use samples::arena_3d::{Arena3d, Config};

#[test]
fn arena_3d_moving_p2_completes_run_crossfade() {
    let mut session = Session::<Arena3d>::new(Config::default(), 7, 60).unwrap();
    let mut move_in = Inputs::default();
    move_in.players[1].axis = [0, 127];
    for _ in 0..20 {
        session.step(&move_in);
    }
    let state = session.state();
    assert!(state.actor_running);
    let mut expected = AnimState3d::new();
    let run_id = state.actor_rig.clip_id("run").expect("run clip");
    expected.play(0, run_id, true);
    let mut evs = Vec::new();
    for _ in 0..20 {
        expected.step(&state.actor_rig, 60, &mut evs);
    }
    assert_eq!(
        state.actor.anim.evaluate(&state.actor_rig),
        expected.evaluate(&state.actor_rig),
        "actor.anim should finish crossfading to the run clip within 20 ticks"
    );
}
