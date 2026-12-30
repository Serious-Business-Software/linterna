//! The eel sample: it finds its food, its body changes while it digests, and it can be seen to.

#![cfg(feature = "d3")]

use linterna::d3::Shapes3d;
use linterna::prelude::*;
use linterna::screenshot::Screenshots;
use samples::eel::{BONES, DIGEST, Eel, EelState, LARGEST, body};

fn after(ticks: u32) -> Session<Eel> {
    let mut session = Session::<Eel>::new((), 1, 60).unwrap();
    for _ in 0..ticks {
        session.step(&Inputs::default());
    }
    session
}

fn drawn(state: &EelState) -> (RiggedMesh3d, Pose3d, Vec<linterna::fixed::Affine3>) {
    let mut list = DrawList3d::new();
    Eel::draw_3d(state, &mut list);
    let eel = list.items().iter().find_map(|(_, _, item)| match item {
        DrawItem3d::RiggedMesh {
            mesh,
            pose,
            skin_pose,
            ..
        } => Some((mesh.clone(), *pose, list.skin_slice(*skin_pose).to_vec())),
        _ => None,
    });
    eel.expect("an eel")
}

#[test]
fn it_finds_its_food_and_grows() {
    let mut session = after(0);
    let (mut bodies, mut most) = (0, 0);
    let mut last = drawn(session.state()).0;
    for _ in 0..60 * 60 {
        let head = session.state().head;
        session.step(&Inputs::default());
        let state = session.state();
        assert!(state.head.sub_sat(head).length() < Fx::ratio(1, 20));
        assert!(state.meals.iter().all(|ticks| *ticks < DIGEST));
        most = most.max(state.meals.len());
        let mesh = body(state.size, &state.meals);
        bodies += u32::from(mesh != last);
        last = mesh;
    }
    let state = session.state();
    assert!(state.size > 8 && most > 0, "{} {most}", state.size);
    // A new body at each tick in which it digests, and no other.
    assert!(bodies > DIGEST * state.size / 2, "{bodies}");
    assert_eq!(last.joints().len(), usize::from(BONES));
    assert_eq!(body(LARGEST, &[]), body(LARGEST + 5, &[]));
}

#[test]
fn it_swims_on_through_a_change_of_body() {
    let mut state = after(200).state().clone();
    let (thin, _, before) = drawn(&state);
    (state.size, state.meals) = (LARGEST, vec![40, 90]);
    let (thick, pose, after) = drawn(&state);
    assert_eq!(before, after, "the bones do not know of the body");
    assert_ne!(thin, thick);
    let half = |mesh: &RiggedMesh3d| {
        let (_, half) = mesh
            .box_at(&after, pose.pos, pose.rot, Vec3Fx::ONE)
            .unwrap();
        half.y
    };
    assert!(half(&thick) > half(&thin));
}

#[test]
fn an_eel_and_what_it_ate_can_be_seen() {
    if linterna::shapes_3d_here() == Shapes3d::Missing {
        return; // built without 3D
    }
    let mut shots = Screenshots::new().unwrap();
    let mut picture = |ticks| shots.image(&after(ticks), [480, 300]).unwrap();
    let (first, later, again) = (picture(30), picture(1500), picture(30));
    assert_eq!(first.pixels, again.pixels);
    // Teal, or the yellow of the stripes that a larger one has.
    let eel = |image: &render::readback::RgbaImage| {
        let on_it = |p: &&[u8]| p[2] > p[0].saturating_add(30) || p[0] > p[2].saturating_add(110);
        image.pixels.chunks_exact(4).filter(on_it).count()
    };
    let (thin, thick) = (eel(&first), eel(&later));
    assert!(thin > 1000 && thick > thin, "{thin} {thick}");
}
