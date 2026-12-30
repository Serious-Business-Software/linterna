use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Environment3d, Material3d, Mesh3dId, ModelPack, Pose3d,
    Primitive3d, Projection3d, Sky3d, Tonemap3d,
};
use game::render::Viewport;
use game::session::Session;
use game::{Color, ConfigError, Game, Inputs, StateHasher, TickCtx};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Cube {
    #[serde(with = "game::serde_pos3")]
    pos: WorldPos3,
}

struct CubeGame;

impl Game for CubeGame {
    type Config = ();
    type State = Cube;
    const NAME: &'static str = "cube_3d";
    const TICK_RATE: u32 = 60;

    fn init(_: &(), _: u32) -> Result<Cube, ConfigError> {
        Ok(Cube {
            pos: WorldPos3::ORIGIN,
        })
    }

    fn tick(s: &mut Cube, _: &Inputs, _: &mut TickCtx) {
        s.pos = s.pos.offset(Vec3Fx::NEG_Z);
    }

    fn hash(s: &Cube, h: &mut StateHasher) {
        for c in s.pos.chunk {
            h.write_i32(c);
        }
        for l in s.pos.local {
            h.write_fx(l);
        }
    }

    fn draw_3d(s: &Cube, out: &mut DrawList3d) {
        out.push(
            1,
            DrawItem3d::Primitive {
                pose: Pose3d {
                    pos: s.pos,
                    rot: QuatFx::IDENTITY,
                },
                scale: Vec3Fx::ONE,
                shape: Primitive3d::Box,
                material: Material3d::pbr(Color::White),
                cast_shadows: true,
            },
        );
    }
}

#[test]
fn pure_3d_game_needs_no_2d_boilerplate_and_defaults_non_plastic_roughness() {
    let mut session = Session::<CubeGame>::new((), 1, 60).unwrap();
    session.step(&Inputs::default());
    let mut list = DrawList3d::new();
    CubeGame::draw_3d(session.state(), &mut list);
    assert_eq!(list.items().len(), 1);
    assert_eq!(Material3d::pbr(Color::White).roughness, 180);

    // Equality and hashing use pack address and index, never blob bytes.
    static A: ModelPack = ModelPack {
        blobs: &[&[1, 2, 3]],
    };
    static B: ModelPack = ModelPack {
        blobs: &[&[1, 2, 3]],
    };
    let id_a = Mesh3dId { pack: &A, index: 0 };
    let id_b = Mesh3dId { pack: &B, index: 0 };
    assert_eq!(id_a, Mesh3dId { pack: &A, index: 0 });
    assert_ne!(id_a, id_b);
    let hash_of = |id: Mesh3dId| {
        let mut h = DefaultHasher::new();
        id.hash(&mut h);
        h.finish()
    };
    assert_ne!(hash_of(id_a), hash_of(id_b));
    assert_eq!(format!("{id_a:?}"), "Mesh3dId(0)");
}

#[test]
fn draw_list_3d_empty_cameras_environment_and_snapping() {
    assert!(DrawList3d::EMPTY.is_empty());
    assert!(DrawList3d::EMPTY.cameras().is_empty());

    let proj = Projection3d::Perspective {
        fov_y: Angle::from_degrees(60),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(100),
    };
    let cam0 = Camera3d::look_at(
        WorldPos3::ORIGIN,
        WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(-10)),
        Vec3Fx::Y,
        proj,
    );
    assert_eq!(cam0.orientation, QuatFx::IDENTITY);
    assert_eq!(cam0.viewport, Viewport::FULL);

    let mut list = DrawList3d::new();
    list.set_camera(cam0);
    for q in 0..5u8 {
        let mut cam = cam0;
        cam.viewport = Viewport::quadrant(q);
        list.add_camera(cam);
    }
    assert_eq!(list.cameras().len(), 4);
    assert!(!list.is_empty());

    list.set_environment(Environment3d {
        sky: Sky3d::Solid(Color::Dim),
        ambient_intensity: Fx::ratio(1, 2),
        fog: None,
        tonemap: Tonemap3d::Agx,
    });
    assert_eq!(list.environment().sky, Sky3d::Solid(Color::Dim));

    list.push_snapped(
        9,
        DrawItem3d::Primitive {
            pose: Pose3d::default(),
            scale: Vec3Fx::ONE,
            shape: Primitive3d::Sphere,
            material: Material3d::pbr(Color::Cyan),
            cast_shadows: false,
        },
    );
    assert_eq!(list.items().len(), 1);
    assert!(list.items()[0].1);

    list.clear();
    assert!(list.is_empty());
}

#[test]
fn the_memory_for_streamed_models_is_set_for_a_frame() {
    let mut list = DrawList3d::new();
    assert_eq!(list.streaming_memory(), 64);
    for (asked, given) in [(0, 0), (200, 200), (u32::MAX, 4096)] {
        list.set_streaming_memory(asked);
        assert_eq!(list.streaming_memory(), given);
        assert!(!list.is_empty());
    }
    list.clear();
    assert!(list.is_empty());
    assert_eq!(list.streaming_memory(), 64);
}
