//! The agent's 3D tools see clouds of particles without letting them take over the framing.

use agent::registry::DynSession;
use agent::spatial3d::{SpatialRule3d, check_session_3d, scene_bounds};
use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, EmitShape3d, Emitter3d, Emitter3dConfig, Material3d, Pose3d,
    Primitive3d, Projection3d, SpatialWorld3d,
};
use game::session::Session;
use game::{Color, ConfigError, Game, Inputs, StateHasher, TickCtx};

/// Particles in a box 20 units wide, high and deep, around a place `x` units to the right.
fn cloud(x: i32) -> Emitter3d {
    let text = |t: &str| t.to_string();
    let config = Emitter3dConfig {
        shape: EmitShape3d::Box {
            half: [text("10"), text("10"), text("10")],
        },
        cap: 2000,
        ..Emitter3dConfig::default()
    };
    let place = WorldPos3::from_units(Fx::from_int(x), Fx::ZERO, Fx::ZERO);
    let mut emitter = Emitter3d::new(&config, place).unwrap();
    emitter.burst(2000);
    emitter.tick(1, 0, 0);
    emitter
}

fn block() -> DrawItem3d {
    DrawItem3d::Primitive {
        pose: Pose3d {
            pos: WorldPos3::ORIGIN,
            rot: QuatFx::IDENTITY,
        },
        scale: Vec3Fx::ONE,
        shape: Primitive3d::Box,
        material: Material3d::pbr(Color::White),
        cast_shadows: false,
    }
}

#[test]
fn particles_frame_the_scene_only_when_asked_for_or_alone() {
    let world = SpatialWorld3d::new();
    let mut list = DrawList3d::new();
    cloud(30).draw(&mut list, 7);
    let around_cloud = |(center, radius): ([f32; 3], f32)| {
        (center[0] - 30.0).abs() < 1.0 && (15.0..20.0).contains(&radius)
    };
    assert!(around_cloud(scene_bounds(&list, &world, None)), "alone");
    list.push(8, block());
    let (center, radius) = scene_bounds(&list, &world, None);
    assert!(
        center[0].abs() < 0.01 && radius < 2.0,
        "the block is the scene"
    );
    assert!(around_cloud(scene_bounds(&list, &world, Some(&[7]))));
}

struct Storm;

impl Game for Storm {
    type Config = ();
    type State = ();
    const NAME: &'static str = "storm";
    const TICK_RATE: u32 = 60;

    fn init(_: &(), _: u32) -> Result<(), ConfigError> {
        Ok(())
    }

    fn tick(_: &mut (), _: &Inputs, _: &mut TickCtx) {}
    fn hash(_: &(), _: &mut StateHasher) {}

    fn draw_3d(_: &(), out: &mut DrawList3d) {
        out.set_camera(Camera3d::look_at(
            WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(20)),
            WorldPos3::ORIGIN,
            Vec3Fx::Y,
            Projection3d::Perspective {
                fov_y: Angle::from_degrees(60),
                near: Fx::ratio(1, 5),
                far: Fx::from_int(80),
            },
        ));
        cloud(0).draw(out, 7);
        cloud(500).draw(out, 9);
    }
}

#[test]
fn the_framing_check_finds_particles_out_of_sight() {
    let session: Box<dyn DynSession> = Box::new(Session::<Storm>::new((), 1, 10).unwrap());
    let rule = SpatialRule3d::Framing {
        ids: Vec::new(),
        camera_3d: None,
    };
    let report = check_session_3d(session.as_ref(), &[rule]).unwrap();
    let ids: Vec<&[u32]> = report.findings.iter().map(|f| f.ids.as_slice()).collect();
    assert_eq!(ids, [[9]]);
}
