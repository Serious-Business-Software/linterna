use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos, WorldPos3};
use game::d3::{
    Camera3d, ColliderRole3d, DrawItem3d, DrawList3d, LookTracker, Material3d, PointerMode3d,
    Pose3d, Primitive3d, Projection3d, SpatialShape3d, SpatialWorld3d,
};
use game::progress::DrawCtx;
use game::session::Session;
use game::{
    Color, ConfigError, Game, Inputs, MouseInput, PlayerInput, RunEnd, Shell, ShellPhase,
    StateHasher, TickCtx, buttons,
};

#[test]
fn view_plane_ray_hits_same_world_point_across_aspect_ratios() {
    let persp = Camera3d::look_at(
        WorldPos3::ORIGIN,
        WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(-10)),
        Vec3Fx::Y,
        Projection3d::Perspective {
            fov_y: Angle::from_degrees(90),
            near: Fx::ratio(1, 10),
            far: Fx::from_int(100),
        },
    );
    let plane_pos = WorldPos::from_units(Fx::ratio(1, 2), Fx::ratio(1, 4));
    let (origin, ray) = persp.view_plane_ray(plane_pos, Fx::from_int(50)).unwrap();
    assert_eq!(origin, WorldPos3::ORIGIN);
    let [dx, dy, dz] = ray.dir_q30.map(i64::from);
    // One Q16.16 unit of error in tan(fov / 2) moves these by about 1 << 14.
    assert!((dx * 2 - (-dz)).abs() <= 1 << 15);
    assert!((dy * 4 - (-dz)).abs() <= 1 << 15);

    let ortho = Camera3d::look_at(
        WorldPos3::ORIGIN,
        WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(-10)),
        Vec3Fx::Y,
        Projection3d::Orthographic {
            half_height: Fx::from_int(5),
            near: Fx::ZERO,
            far: Fx::from_int(100),
        },
    );
    let (o_origin, o_ray) = ortho.view_plane_ray(plane_pos, Fx::from_int(50)).unwrap();
    assert_eq!(
        o_origin,
        WorldPos3::from_units(Fx::ratio(5, 2), Fx::ratio(5, 4), Fx::ZERO)
    );
    assert_eq!(o_ray.dir_q30, [0, 0, -(1 << 30)]);

    let box_at = fixed::Aabb3::from_center_half_extents(
        Vec3Fx::new(Fx::from_int(4), Fx::ZERO, Fx::from_int(-10)),
        Vec3Fx::splat(Fx::ratio(1, 2)),
    );
    let (_, hit_ray) = persp
        .view_plane_ray(
            WorldPos::from_units(Fx::ratio(2, 5), Fx::ZERO),
            Fx::from_int(50),
        )
        .unwrap();
    assert!(hit_ray.intersect_aabb(box_at).is_some());
}

#[test]
fn look_tracker_snaps_first_sample_and_turns_right_handed() {
    let mut tracker = LookTracker::default();
    let mut inputs = Inputs {
        mouse: Some(MouseInput {
            pos: WorldPos::from_units(Fx::from_int(640), Fx::from_int(360)),
            buttons: 0,
            wheel: 0,
        }),
        ..Inputs::default()
    };
    assert_eq!(tracker.step(&inputs, 0, Angle::QUARTER_TURN, 60), [0, 0]);
    // Moving mouse +1/4 turn right rotates right-handed +Y yaw by -QUARTER_TURN (-Z -> +X).
    inputs.mouse.as_mut().unwrap().pos =
        WorldPos::from_units(Fx::from_int(640) + Fx::ratio(1, 4), Fx::from_int(360));
    let [dyaw, dpitch] = tracker.step(&inputs, 0, Angle::QUARTER_TURN, 60);
    assert_eq!(dyaw, -i64::from(Angle::QUARTER_TURN.bits()));
    assert_eq!(dpitch, 0);
    assert_eq!(tracker.step(&inputs, 0, Angle::QUARTER_TURN, 60), [0, 0]);

    // Temporary unlocked ticks with mouse: None preserve baseline without jumping on resume.
    inputs.mouse = None;
    assert_eq!(tracker.step(&inputs, 0, Angle::QUARTER_TURN, 60), [0, 0]);
    inputs.mouse = Some(MouseInput {
        pos: WorldPos::from_units(Fx::from_int(640) + Fx::ratio(1, 4), Fx::from_int(360)),
        buttons: 0,
        wheel: 0,
    });
    assert_eq!(tracker.step(&inputs, 0, Angle::QUARTER_TURN, 60), [0, 0]);

    // Stick aim combines deterministically and reset clears baseline.
    let mut h1 = StateHasher::new();
    tracker.hash_into(&mut h1);
    inputs.mouse = None;
    inputs.aim[0] = Some([32_767, 16_383]);
    let [ayaw, apitch] = tracker.step(&inputs, 0, Angle::QUARTER_TURN, 60);
    assert!(ayaw < 0 && apitch > 0);
    tracker.reset();
    let mut h2 = StateHasher::new();
    tracker.hash_into(&mut h2);
    assert_ne!(h1.finish(), h2.finish());
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct ThreeDState {
    ticks: u32,
    ended: bool,
}

struct ThreeDTestGame;

impl Game for ThreeDTestGame {
    type Config = ();
    type State = ThreeDState;
    const NAME: &'static str = "three_d_shell_test";
    const TICK_RATE: u32 = 60;

    fn init(_: &(), _: u32) -> Result<ThreeDState, ConfigError> {
        Ok(ThreeDState {
            ticks: 0,
            ended: false,
        })
    }

    fn tick(s: &mut ThreeDState, inputs: &Inputs, _: &mut TickCtx) {
        s.ticks += 1;
        if inputs.players[0].buttons & buttons::ACTION != 0 {
            s.ended = true;
        }
    }

    fn hash(s: &ThreeDState, h: &mut StateHasher) {
        h.write_u32(s.ticks);
        h.write_u32(u32::from(s.ended));
    }

    fn run_end(s: &ThreeDState) -> Option<RunEnd> {
        s.ended.then(|| RunEnd {
            title: "Done".into(),
            details: vec![],
        })
    }

    fn draw_3d(s: &ThreeDState, out: &mut DrawList3d) {
        out.push(
            1,
            DrawItem3d::Primitive {
                pose: Pose3d {
                    pos: WorldPos3::from_units(Fx::from_int(s.ticks as i32), Fx::ZERO, Fx::ZERO),
                    rot: QuatFx::IDENTITY,
                },
                scale: Vec3Fx::ONE,
                shape: Primitive3d::Box,
                material: Material3d::pbr(Color::White),
                cast_shadows: true,
            },
        );
    }

    fn pointer_3d(_: &ThreeDState) -> Option<PointerMode3d> {
        Some(PointerMode3d::LockedLook)
    }

    fn spatial_3d(_: &ThreeDState, out: &mut SpatialWorld3d) {
        out.push_aabb(
            1,
            ColliderRole3d::Static,
            fixed::Aabb3::from_center_half_extents(Vec3Fx::ZERO, Vec3Fx::ONE),
        );
    }

    fn ghost_3d(s: &ThreeDState) -> Option<WorldPos3> {
        Some(WorldPos3::from_units(
            Fx::from_int(s.ticks as i32),
            Fx::ONE,
            Fx::ZERO,
        ))
    }
}

#[test]
fn shell_forwards_draw_3d_while_playing_and_replaying_and_unlocks_pointer_outside_playing() {
    let mut session = Session::<Shell<ThreeDTestGame>>::new((), 1, 60).unwrap();
    let check_state = |s: &Shell<ThreeDTestGame>, has_draw: bool, has_ptr: bool| {
        let mut list = DrawList3d::new();
        Shell::<ThreeDTestGame>::draw_3d(s, &mut list);
        assert_eq!(!list.items().is_empty(), has_draw);
        let mut list_with = DrawList3d::new();
        Shell::<ThreeDTestGame>::draw_3d_with(s, &DrawCtx::plain(), &mut list_with);
        assert_eq!(!list_with.items().is_empty(), has_draw);
        let mut spatial = SpatialWorld3d::new();
        Shell::<ThreeDTestGame>::spatial_3d(s, &mut spatial);
        assert_eq!(!spatial.bodies.is_empty(), has_draw);
        if has_draw {
            assert!(matches!(spatial.bodies[0].shape, SpatialShape3d::Aabb(_)));
        }
        assert_eq!(Shell::<ThreeDTestGame>::ghost_3d(s).is_some(), has_draw);
        assert_eq!(
            Shell::<ThreeDTestGame>::pointer_3d(s),
            has_ptr.then_some(PointerMode3d::LockedLook)
        );
    };

    assert_eq!(session.state().phase(), ShellPhase::Title);
    check_state(session.state(), false, false);

    let press = |btn: u16| Inputs {
        players: [
            PlayerInput {
                axis: [0, 0],
                buttons: btn,
            },
            PlayerInput::default(),
            PlayerInput::default(),
            PlayerInput::default(),
        ],
        ..Inputs::default()
    };

    // Title -> Playing
    session.step(&press(buttons::START));
    assert_eq!(session.state().phase(), ShellPhase::Playing);
    check_state(session.state(), true, true);

    // Step once, then end run: Playing -> Ended
    session.step(&Inputs::default());
    assert_eq!(session.state().phase(), ShellPhase::Playing);
    session.step(&press(buttons::ACTION));
    assert_eq!(session.state().phase(), ShellPhase::Ended);
    check_state(session.state(), false, false);

    // Ended -> Replaying
    session.step(&press(buttons::START));
    assert_eq!(session.state().phase(), ShellPhase::Replaying);
    check_state(session.state(), true, false);
}
