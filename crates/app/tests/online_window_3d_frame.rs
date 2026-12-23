use app::online_window::OnlineFrameBuf;
use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Material3d, PointerMode3d, Pose3d, Primitive3d, Projection3d,
};
use game::render::Viewport;
use game::{Color, ConfigError, Game, Inputs, Netplay, StateHasher, TickCtx};
use netplay::lobby::MemoryRelay;
use netplay::online::{OnlineMatch, OnlineOptions, OnlinePhase};
use netplay::start::DelayPolicy;
use runtime::input_state::OnlinePointer;

struct OnlineThreeDGame;

impl Game for OnlineThreeDGame {
    type Config = ();
    type State = u32;
    const NAME: &'static str = "online_3d_test";
    const TICK_RATE: u32 = 60;
    const NETPLAY: Netplay = Netplay::players(2, 2);

    fn init(_config: &(), _seed: u32) -> Result<u32, ConfigError> {
        Ok(0)
    }

    fn tick(state: &mut u32, _inputs: &Inputs, _ctx: &mut TickCtx) {
        *state += 1;
    }

    fn hash(state: &u32, h: &mut StateHasher) {
        h.write_u32(*state);
    }

    fn draw_3d(state: &u32, out: &mut DrawList3d) {
        let proj = Projection3d::Perspective {
            fov_y: Angle::from_degrees(60),
            near: Fx::ratio(1, 10),
            far: Fx::from_int(100),
        };
        out.set_camera(Camera3d::look_at(
            WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(5)),
            WorldPos3::default(),
            Vec3Fx::Y,
            proj,
        ));
        out.push(
            1,
            DrawItem3d::Primitive {
                pose: Pose3d {
                    pos: WorldPos3::from_units(Fx::from_int(*state as i32), Fx::ZERO, Fx::ZERO),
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

fn opts(name: &str, seed_rng: u64) -> OnlineOptions {
    let mut s = seed_rng;
    OnlineOptions {
        name: name.into(),
        config: serde_json::json!(null),
        seed: 7,
        delay: DelayPolicy::Fixed(0),
        random: Box::new(move || {
            s = s.wrapping_add(1);
            s
        }),
    }
}

#[test]
fn online_match_builds_3d_game_frame_with_camera_and_items() {
    let mut relay = MemoryRelay::new(42);
    let mut host = OnlineMatch::<OnlineThreeDGame>::host(&mut relay, opts("host", 10)).unwrap();
    let mut joiner = None;
    let mut now_ms = 0u64;

    for _ in 0..120 {
        now_ms += 16;
        relay.set_now(now_ms);
        host.frame(now_ms, 16_000_000, &mut |_| Vec::new());
        if joiner.is_none()
            && let OnlinePhase::Waiting { code } = host.phase()
        {
            let mut j_relay = relay.clone();
            joiner = Some(
                OnlineMatch::<OnlineThreeDGame>::join(&mut j_relay, code, opts("join", 200))
                    .unwrap(),
            );
        }
        if let Some(j) = joiner.as_mut() {
            j.frame(now_ms, 16_000_000, &mut |_| Vec::new());
        }
        if host.state().is_some() && host.ticks().is_some_and(|(t, _)| t >= 2) {
            break;
        }
    }

    let state = host.state().expect("online match reached Playing state");
    let (tick, _) = host.ticks().expect("online match has tick");
    let mut buf = OnlineFrameBuf::new();
    let frame = buf.frame::<OnlineThreeDGame>(state, tick);
    assert!(frame.has_3d(), "online GameFrame must include 3D draw list");
    assert_eq!(frame.curr_3d.cameras().len(), 1);
    assert_eq!(frame.curr_3d.items().len(), 1);
}

#[test]
fn online_pointer_routes_locked_look_and_view_plane() {
    let mut ptr = OnlinePointer::default();
    ptr.feed_delta(10.0, -4.0);
    assert!(
        ptr.mouse_for(Some(PointerMode3d::LockedLook), false, [1280, 720])
            .is_none()
    );
    let locked = ptr
        .mouse_for(Some(PointerMode3d::LockedLook), true, [1280, 720])
        .expect("locked mouse");
    let delta = fixed::WorldPos::default().delta_to(locked.pos);
    assert!(delta.x.raw() > 0 && delta.y.raw() > 0);

    ptr.cursor_px = Some([640.0, 360.0]);
    let plane = ptr
        .mouse_for(
            Some(PointerMode3d::ViewPlane {
                viewport: Viewport::FULL,
            }),
            false,
            [1280, 720],
        )
        .expect("view plane mouse");
    assert_eq!(plane.pos, fixed::WorldPos::default());
}
