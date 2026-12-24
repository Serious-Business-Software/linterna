#![cfg(feature = "d3")]

use linterna::d3::{Camera3d, DrawItem3d, DrawList3d, Pose3d, Projection3d};
use linterna::fixed::{Affine3, Angle, Fx, Vec3Fx, WorldPos3};
use linterna::game::{Game, Inputs, session::Session};
use netplay::{InputScript, sync_test};
use render::capture::Capturer;
use samples::arena_3d::{ACTOR_ID, Arena3d, Config, HELD_ITEM_ID};

fn drawn(session: &Session<Arena3d>) -> (Vec<Affine3>, Pose3d) {
    let mut list = DrawList3d::new();
    Arena3d::draw_3d(session.state(), &mut list);
    let (mut bones, mut held) = (Vec::new(), None);
    for (id, _, item) in list.items() {
        match item {
            DrawItem3d::SkinnedMesh { skin_pose, .. } if *id == ACTOR_ID => {
                bones = list.skin_pose(*skin_pose).to_vec()
            }
            DrawItem3d::Mesh { pose, .. } if *id == HELD_ITEM_ID => held = Some(*pose),
            _ => {}
        }
    }
    (bones, held.expect("the held item is drawn"))
}

#[test]
fn arena_3d_skinned_actor_animates_holds_its_item_and_replays() {
    let mut session = Session::<Arena3d>::new(Config::default(), 7, 60).unwrap();
    let (start, _) = drawn(&session);
    for _ in 0..30 {
        session.step(&Inputs::default());
    }
    let (later, held) = drawn(&session);
    assert!(start.len() > 1 && start.len() == later.len());
    assert_ne!(start, later, "the idle clip moves the bones");
    assert_eq!(
        held,
        session.state().held_item_pose(),
        "the item follows its socket"
    );

    let cfg = serde_json::to_value(Config::default()).unwrap();
    sync_test::<Arena3d>(cfg, 7, 180, 4, &InputScript::new(77))
        .expect("skinned character netplay parity");
}

fn render_view_silhouette(
    cap: &mut Capturer,
    src: &DrawList3d,
    eye_off: [Fx; 3],
    target: WorldPos3,
    up: Vec3Fx,
) -> Vec<bool> {
    let mut list = DrawList3d::new();
    list.set_camera(Camera3d::look_at(
        target.offset(Vec3Fx::new(eye_off[0], eye_off[1], eye_off[2])),
        target,
        up,
        Projection3d::Perspective {
            fov_y: Angle::from_degrees(60),
            near: Fx::ratio(1, 5),
            far: Fx::from_int(30),
        },
    ));
    list.set_environment(src.environment());
    for &(id, snap, ref item) in src.items() {
        let copy = match *item {
            DrawItem3d::SkinnedMesh {
                pose,
                scale,
                mesh,
                group_mask,
                skin_pose,
                morph_weights,
                material_override,
                cast_shadows,
            } => DrawItem3d::SkinnedMesh {
                pose,
                scale,
                mesh,
                group_mask,
                skin_pose: list.push_skin_pose(src.skin_pose(skin_pose)),
                morph_weights: list.push_morph_weights(src.morph_slice(morph_weights)),
                material_override,
                cast_shadows,
            },
            ref other => other.clone(),
        };
        if snap {
            list.push_snapped(id, copy);
        } else {
            list.push(id, copy);
        }
    }
    let rb = cap.capture_ids_3d(&list, [64, 64]).expect("capture ids");
    rb.ids.into_iter().map(|id| id == Some(ACTOR_ID)).collect()
}

#[test]
fn arena_3d_skinned_actor_is_visible_from_four_sides() {
    let Ok(mut cap) = Capturer::new() else {
        return;
    };
    let mut session = Session::<Arena3d>::new(Config::default(), 7, 60).unwrap();
    let mut l0 = DrawList3d::new();
    Arena3d::draw_3d(session.state(), &mut l0);
    let actor_pos0 = WorldPos3::from_units(
        Fx(session.state().p2_pos_q16[0]),
        Fx(session.state().p2_pos_q16[1]),
        Fx(session.state().p2_pos_q16[2]),
    );
    let views = [
        ([Fx::ZERO, Fx::ratio(1, 2), Fx::from_int(-3)], Vec3Fx::Y),
        ([Fx::from_int(3), Fx::ratio(1, 2), Fx::ZERO], Vec3Fx::Y),
        ([Fx::ZERO, Fx::from_int(4), Fx::ratio(1, 10)], Vec3Fx::NEG_Z),
        (
            [Fx::from_int(2), Fx::from_int(1), Fx::from_int(-2)],
            Vec3Fx::Y,
        ),
    ];
    let sil0_front = render_view_silhouette(&mut cap, &l0, views[0].0, actor_pos0, views[0].1);

    for _ in 0..30 {
        session.step(&Inputs::default());
    }
    let mut l30 = DrawList3d::new();
    Arena3d::draw_3d(session.state(), &mut l30);
    let actor_pos30 = WorldPos3::from_units(
        Fx(session.state().p2_pos_q16[0]),
        Fx(session.state().p2_pos_q16[1]),
        Fx(session.state().p2_pos_q16[2]),
    );
    for (idx, (off, up)) in views.into_iter().enumerate() {
        let sil = render_view_silhouette(&mut cap, &l30, off, actor_pos30, up);
        assert!(
            sil.iter().any(|&hit| hit),
            "view {idx} did not see ACTOR_ID pixels"
        );
        if idx == 0 {
            assert_ne!(
                sil0_front, sil,
                "silhouette changed between tick 0 and tick 30"
            );
        }
    }
}
