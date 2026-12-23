use fixed::{Angle, Fx, Vec3Fx, WorldPos3};
use game::d3::{ColliderRole3d, DrawItem3d, DrawList3d, SpatialShape3d, SpatialWorld3d};
use scene3d::Scene3d;
use scene3d::blockout::BlockoutBuilder;
use scene3d::format::ColliderKindDoc;

#[test]
fn blockout_emits_deterministic_draw_ids_colliders_and_landmarks() {
    let mut scene = Scene3d::new(WorldPos3::ORIGIN);
    {
        let mut b = BlockoutBuilder::new(&mut scene, "hall");
        b.room_shell(
            Vec3Fx::new(Fx::from_int(0), Fx::from_int(0), Fx::from_int(0)),
            Vec3Fx::new(Fx::from_int(12), Fx::from_int(4), Fx::from_int(10)),
            Fx::ratio(1, 2),
        )
        .expect("room_shell");
        b.doorway_wall(
            Vec3Fx::new(Fx::from_int(0), Fx::from_int(2), Fx::from_int(5)),
            Fx::from_int(12),
            Fx::from_int(4),
            Fx::ratio(1, 2),
            Fx::from_int(2),
            Fx::from_int(3),
            true,
        )
        .expect("doorway_wall");
        b.stair_run(
            Vec3Fx::new(Fx::from_int(2), Fx::ZERO, Fx::ZERO),
            Vec3Fx::Z,
            4,
            Fx::from_int(2),
            Fx::ratio(1, 4),
            Fx::ratio(1, 2),
        )
        .expect("stair_run");
        b.ramp(
            Vec3Fx::new(Fx::from_int(-3), Fx::ratio(1, 2), Fx::ZERO),
            Vec3Fx::new(Fx::from_int(2), Fx::ONE, Fx::from_int(4)),
            Angle::ZERO,
        )
        .expect("ramp");
        b.pillar_row(
            Vec3Fx::new(Fx::from_int(-4), Fx::from_int(2), Fx::from_int(-3)),
            Vec3Fx::new(Fx::from_int(4), Fx::ZERO, Fx::ZERO),
            3,
            Vec3Fx::new(Fx::ratio(1, 2), Fx::from_int(4), Fx::ratio(1, 2)),
        )
        .expect("pillar_row");
        b.corridor(
            Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(8)),
            Fx::from_int(6),
            Fx::from_int(3),
            Fx::from_int(3),
            Fx::ratio(1, 2),
            true,
        )
        .expect("corridor");
    }
    let dyn_crate = scene
        .spawn("dyn_crate", scene3d::Transform3d::IDENTITY)
        .expect("spawn crate");
    scene
        .set_meta(
            dyn_crate,
            scene3d::NodeMeta {
                payload: Some(scene3d::NodePayload::Primitive {
                    shape: scene3d::PrimitiveKind::Box,
                    size: None,
                }),
                material: None,
                collider: Some(ColliderKindDoc::Dynamic),
            },
        )
        .expect("set crate meta");
    let spawn_pt = scene
        .spawn("player_spawn", scene3d::Transform3d::IDENTITY)
        .expect("spawn landmark");
    scene
        .set_meta(
            spawn_pt,
            scene3d::NodeMeta {
                payload: Some(scene3d::NodePayload::Landmark),
                material: None,
                collider: None,
            },
        )
        .expect("set landmark meta");

    let mut dl1 = DrawList3d::new();
    let mut dl2 = DrawList3d::new();
    scene.draw(&mut dl1);
    scene.draw(&mut dl2);
    assert_eq!(dl1.items(), dl2.items());
    assert!(dl1.items().len() >= 15);
    assert!(
        dl1.items()
            .iter()
            .all(|(id, _, item)| { matches!(item, DrawItem3d::Primitive { .. }) && *id < 100 })
    );

    let mut sw = SpatialWorld3d::new();
    scene.describe_spatial(&mut sw);
    assert!(
        sw.bodies
            .iter()
            .any(|b| b.role == ColliderRole3d::Static && matches!(b.shape, SpatialShape3d::Aabb(_)))
    );
    assert!(
        sw.bodies
            .iter()
            .any(|b| b.draw_id == dyn_crate.0 && b.role == ColliderRole3d::Dynamic)
    );
    assert_eq!(sw.landmarks.len(), 1);
    assert_eq!(sw.landmarks[0].name, "player_spawn");
}
