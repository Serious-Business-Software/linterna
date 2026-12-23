use linterna::game::{MouseInput, replay};
use linterna::prelude::*;
use samples::arena_3d::{Arena3d, Arena3dConfig};
use samples::tactics_25d::{Tactics25d, Tactics25dConfig};

#[test]
fn arena_3d_wasd_moves_in_world_space() {
    let mut session = Session::<Arena3d>::new(Arena3dConfig::default(), 1, 10).expect("session");
    let start = session.state().pos_q16;

    let mut fwd = Inputs::default();
    fwd.players[0].axis = [0, 1];
    for _ in 0..30 {
        session.step(&fwd);
    }
    let mid = session.state().pos_q16;
    assert!(
        start[2] - mid[2] >= Fx::from_int(3).raw(),
        "holding W/forward should move player in -Z: start={:?}, mid={:?}",
        start,
        mid
    );

    let mut right = Inputs::default();
    right.players[0].axis = [1, 0];
    for _ in 0..30 {
        session.step(&right);
    }
    let end = session.state().pos_q16;
    assert!(
        end[0] - mid[0] >= Fx::from_int(3).raw(),
        "holding D/right should move player in +X: mid={:?}, end={:?}",
        mid,
        end
    );
}

#[test]
fn tactics_25d_stationary_mouse_preserves_wasd_cursor_and_pill_fits() {
    let mut session =
        Session::<Tactics25d>::new(Tactics25dConfig::default(), 7, 5).expect("session");
    let hover_center = MouseInput {
        pos: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        buttons: 0,
        wheel: 0,
    };
    session.step(&Inputs {
        mouse: Some(hover_center),
        ..Inputs::default()
    });
    let cursor_after_hover = session.state().cursor;

    let mut wasd_with_still_mouse = Inputs {
        mouse: Some(hover_center),
        ..Inputs::default()
    };
    wasd_with_still_mouse.players[0].axis = [1, 0];
    for _ in 0..14 {
        session.step(&wasd_with_still_mouse);
    }
    let cursor_after_wasd = session.state().cursor;
    assert!(
        cursor_after_wasd[0] > cursor_after_hover[0],
        "stationary mouse must not overwrite WASD cursor movement: hover={:?}, after_wasd={:?}",
        cursor_after_hover,
        cursor_after_wasd
    );

    let move_mouse_input = Inputs {
        mouse: Some(MouseInput {
            pos: WorldPos::from_units(Fx::ratio(-1, 2), Fx::ratio(1, 2)),
            buttons: 0,
            wheel: 0,
        }),
        ..Inputs::default()
    };
    let h16 = session.step(&move_mouse_input);
    assert_ne!(
        session.state().cursor,
        cursor_after_wasd,
        "moving the mouse to another tile must update the cursor"
    );

    let rep = session.record();
    assert_eq!(replay::verify::<Tactics25d>(&rep).expect("verify"), None);
    session.seek(15).expect("seek 15");
    assert_eq!(session.step(&move_mouse_input), h16);

    let mut hud_state = session.state().clone();
    hud_state.turn = 12;
    hud_state.score = 120;
    let mut dl = DrawList::default();
    Tactics25d::draw(&hud_state, &mut dl);
    let pill_half_w = dl
        .items()
        .iter()
        .find_map(|(_, _, item)| match item {
            DrawItem::Rect { half, .. } => Some(half.x),
            _ => None,
        })
        .expect("HUD pill rect");
    assert!(
        pill_half_w >= Fx::from_int(240),
        "HUD pill half-width {:?} too narrow for turn/score label",
        pill_half_w
    );
}
