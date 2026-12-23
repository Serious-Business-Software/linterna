use fixed::{Angle, Fx, QuatFx, StateHash, Vec3Fx, WorldPos, WorldPos3};
use game::d3::{AlphaMode3d, DrawItem3d, DrawList3d, LookTracker, PointerMode3d, Primitive3d};
use game::render::Viewport;
use game::session::Session;
use game::{
    ConfigError, DrawList, Game, Inputs, Shell, Space, StateHasher, TickCtx, View, buttons,
};
use render::draw_list::camera_for_view;
use runtime::input::{ActionManifest, ActionMap, DeviceEvent, MouseButton, RunnerInput};
use runtime::launch::{LiveSession, MemoryProfile, ScriptedClock};
use runtime::plans::Plans;
use runtime::rewind::Rewind;

struct GhostTestGame;

impl Game for GhostTestGame {
    const NAME: &'static str = "ghost_3d_test";
    const TICK_RATE: u32 = 60;
    type Config = ();
    type State = u32;

    fn init(_cfg: &Self::Config, _seed: u32) -> Result<Self::State, ConfigError> {
        Ok(0)
    }

    fn tick(state: &mut Self::State, inputs: &Inputs, _ctx: &mut TickCtx) {
        if inputs.players[0].axis[0] > 0 {
            *state += 1;
        }
    }

    fn hash(state: &Self::State, h: &mut StateHasher) {
        h.write_u32(*state);
    }

    fn draw_3d(state: &Self::State, out: &mut DrawList3d) {
        out.push(
            1,
            DrawItem3d::Primitive {
                pose: game::d3::Pose3d {
                    pos: WorldPos3::from_units(Fx::from_int(*state as i32), Fx::ZERO, Fx::ZERO),
                    rot: QuatFx::IDENTITY,
                },
                scale: Vec3Fx::ONE,
                shape: Primitive3d::Box,
                material: game::d3::Material3d::pbr(game::Color::Red),
                cast_shadows: false,
            },
        );
    }

    fn ghost_3d(state: &Self::State) -> Option<WorldPos3> {
        Some(WorldPos3::from_units(
            Fx::from_int(*state as i32),
            Fx::from_int(2),
            Fx::ZERO,
        ))
    }

    fn pointer_3d(_state: &Self::State) -> Option<PointerMode3d> {
        Some(PointerMode3d::LockedLook)
    }
}

#[test]
fn plans_frame_3d_and_rewind_ghost_3d() {
    let plans = Plans::new::<GhostTestGame>(&0);
    let (l2_prev, l2_curr) = (DrawList::default(), DrawList::default());
    let (mut l3_prev, mut l3_curr) = (DrawList3d::new(), DrawList3d::new());
    GhostTestGame::draw_3d(&0, &mut l3_prev);
    GhostTestGame::draw_3d(&1, &mut l3_curr);

    let f2 = plans.frame::<GhostTestGame>(&1, [&l2_prev, &l2_curr], 1, 0.5);
    assert!(!f2.has_3d());
    let f3 =
        plans.frame_3d::<GhostTestGame>(&1, [&l2_prev, &l2_curr], [&l3_prev, &l3_curr], 1, 0.5);
    assert!(f3.has_3d());
    assert_eq!(f3.curr_3d.items().len(), 1);

    let mut session = Session::<GhostTestGame>::new((), 1, 60).expect("session");
    let mut right = Inputs::default();
    right.players[0].axis[0] = 1;
    for _ in 0..4 {
        session.step(&right);
    }
    let mut live: LiveSession<GhostTestGame, MemoryProfile, ScriptedClock> =
        LiveSession::from_session(session, None, 60).expect("live");
    let mut rewind = Rewind::<GhostTestGame>::new();
    rewind.open(&live);
    let _: StateHash = rewind.seek(&mut live, 1).expect("seek");
    rewind.resume();
    rewind.after_step();

    assert!(rewind.shows());
    let mut out = DrawList3d::new();
    rewind.draw_3d_on(&mut out);
    assert_eq!(out.items().len(), 1);
    match &out.items()[0].2 {
        DrawItem3d::Primitive {
            shape,
            material,
            pose,
            ..
        } => {
            assert_eq!(*shape, Primitive3d::Sphere);
            assert_eq!(material.alpha_mode, AlphaMode3d::Blend);
            assert_eq!(
                pose.pos,
                WorldPos3::from_units(Fx::from_int(2), Fx::from_int(2), Fx::ZERO)
            );
        }
        other => panic!("expected Sphere ghost marker, got {other:?}"),
    }
}

#[test]
fn view_plane_and_locked_look_preserve_pause_resume_continuity() {
    let map =
        ActionMap::from_profile(&ActionManifest::default(), &Default::default()).expect("map");
    let mut input = RunnerInput::new(map, [1280, 720]);
    let cam = camera_for_view(
        &View {
            center: WorldPos::default(),
            half_height: Fx::from_int(10),
        },
        16.0 / 9.0,
    );

    // ViewPlane maps (960, 180) on 1280x720 FULL to (Fx::ratio(8, 9), Fx::ratio(1, 2)).
    input.set_pointer_mode(
        Some(PointerMode3d::ViewPlane {
            viewport: Viewport::FULL,
        }),
        false,
    );
    input.push_device(DeviceEvent::Pointer([960.0, 180.0]));
    input.begin_frame();
    let vp_inputs = input.take_tick_inputs(&cam, Space::World);
    let pos = vp_inputs.mouse.expect("view plane mouse").pos;
    assert_eq!(pos, WorldPos::from_units(Fx::ratio(8, 9), Fx::ratio(1, 2)));

    // LockedLook -> raw delta -> Shell Pause (cursor click at 640, 280) -> Resume gives [0, 0].
    let mut shell = Session::<Shell<GhostTestGame>>::new((), 1, 60).expect("shell session");
    let mut start = Inputs::default();
    start.players[0].buttons = buttons::START;
    shell.step(&start);
    assert_eq!(
        <Shell<GhostTestGame> as Game>::pointer_3d(shell.state()),
        Some(PointerMode3d::LockedLook)
    );

    let mut tracker = LookTracker::default();
    input.set_pointer_mode(
        <Shell<GhostTestGame> as Game>::pointer_3d(shell.state()),
        true,
    );
    input.push_device(DeviceEvent::RawMouseDelta([120.0, -40.0]));
    input.begin_frame();
    let t1 = input.take_tick_inputs(&cam, Space::World);
    assert_eq!(tracker.step(&t1, 0, Angle::ZERO, 60), [0, 0]);

    input.push_device(DeviceEvent::RawMouseDelta([80.0, 0.0]));
    input.begin_frame();
    let t2 = input.take_tick_inputs(&cam, Space::World);
    let [dyaw, _] = tracker.step(&t2, 0, Angle::ZERO, 60);
    assert!(dyaw < 0, "turning right should produce negative +Y yaw");

    // Modal UiTree / unlocked while mode is still LockedLook must omit `mouse`.
    input.set_pointer_mode(Some(PointerMode3d::LockedLook), false);
    input.push_device(DeviceEvent::Pointer([640.0, 280.0]));
    input.begin_frame();
    assert!(input.take_tick_inputs(&cam, Space::World).mouse.is_none());

    // Shell Pause returns pointer_3d = None; cursor clicks at (640, 280), raw delta ignored.
    let mut back = Inputs::default();
    back.players[0].buttons = buttons::BACK;
    shell.step(&back);
    assert_eq!(
        <Shell<GhostTestGame> as Game>::pointer_3d(shell.state()),
        None
    );
    input.set_pointer_mode(None, false);
    input.push_device(DeviceEvent::Pointer([640.0, 280.0]));
    input.push_device(DeviceEvent::MouseButton(MouseButton::Left, true));
    input.push_device(DeviceEvent::RawMouseDelta([500.0, 500.0]));
    input.begin_frame();
    let _paused_tick = input.take_tick_inputs(&cam, Space::World);

    // Release Back, then press Back to resume back to Playing: first resumed tick must have zero look jump!
    shell.step(&Inputs::default());
    shell.step(&back);
    assert_eq!(
        <Shell<GhostTestGame> as Game>::pointer_3d(shell.state()),
        Some(PointerMode3d::LockedLook)
    );
    input.set_pointer_mode(
        <Shell<GhostTestGame> as Game>::pointer_3d(shell.state()),
        true,
    );
    input.begin_frame();
    let resumed = input.take_tick_inputs(&cam, Space::World);
    assert_eq!(tracker.step(&resumed, 0, Angle::ZERO, 60), [0, 0]);
}
