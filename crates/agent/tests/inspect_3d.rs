use agent::{Command, Engine, NoProgress, Registry, Response, entry, parse_command};
use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Environment3d, Light3dKind, Material3d, Pose3d, Primitive3d,
    Projection3d, Sky3d, Tonemap3d,
};
use game::{Color, ConfigError, DrawList, Game, Inputs, Rgba, StateHasher, TickCtx};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("agent_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
struct WallCfg {}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct WallState {
    tick: u32,
}

struct WallScene;

impl Game for WallScene {
    type Config = WallCfg;
    type State = WallState;
    const NAME: &'static str = "wall_scene_i3";
    const TICK_RATE: u32 = 60;

    fn init(_cfg: &WallCfg, _seed: u32) -> Result<WallState, ConfigError> {
        Ok(WallState::default())
    }

    fn tick(s: &mut WallState, _inputs: &Inputs, _ctx: &mut TickCtx) {
        s.tick += 1;
    }

    fn hash(s: &WallState, h: &mut StateHasher) {
        h.write(&s.tick);
    }

    fn draw(_s: &WallState, _out: &mut DrawList) {}

    fn draw_3d(_s: &WallState, out: &mut DrawList3d) {
        let cam = Camera3d::look_at(
            WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(8)),
            WorldPos3::ORIGIN,
            Vec3Fx::Y,
            Projection3d::Perspective {
                fov_y: Angle::from_degrees(60),
                near: Fx::ratio(1, 5),
                far: Fx::from_int(100),
            },
        );
        out.set_camera(cam);
        out.set_environment(Environment3d {
            sky: Sky3d::Solid(Color::Rgba(Rgba::new(20, 24, 34, 255))),
            ambient_intensity: Fx::ratio(1, 2),
            fog: None,
            tonemap: Tonemap3d::None,
        });
        out.push(
            99,
            DrawItem3d::Light {
                kind: Light3dKind::Directional {
                    direction: Vec3Fx::new(Fx::ZERO, Fx::from_int(-1), Fx::from_int(-1)),
                },
                color: Color::White,
                intensity: Fx::from_int(2),
                shadows: false,
            },
        );
        out.push(
            1,
            DrawItem3d::Primitive {
                pose: Pose3d {
                    pos: WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(2)),
                    rot: QuatFx::IDENTITY,
                },
                scale: Vec3Fx::new(Fx::from_int(3), Fx::from_int(3), Fx::ratio(1, 2)),
                shape: Primitive3d::Box,
                material: Material3d::pbr(Color::Red),
                cast_shadows: false,
            },
        );
        out.push(
            10,
            DrawItem3d::Primitive {
                pose: Pose3d {
                    pos: WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(-2)),
                    rot: QuatFx::IDENTITY,
                },
                scale: Vec3Fx::splat(Fx::from_int(2)),
                shape: Primitive3d::Box,
                material: Material3d::pbr(Color::Blue),
                cast_shadows: false,
            },
        );
        out.push(
            20,
            DrawItem3d::Primitive {
                pose: Pose3d {
                    pos: WorldPos3::from_units(Fx::from_int(50), Fx::ZERO, Fx::from_int(-2)),
                    rot: QuatFx::IDENTITY,
                },
                scale: Vec3Fx::splat(Fx::from_int(2)),
                shape: Primitive3d::Box,
                material: Material3d::pbr(Color::Green),
                cast_shadows: false,
            },
        );
        out.push(
            30,
            DrawItem3d::Primitive {
                pose: Pose3d {
                    pos: WorldPos3::from_units(Fx::from_int(3), Fx::ZERO, Fx::ZERO),
                    rot: QuatFx::IDENTITY,
                },
                scale: Vec3Fx::splat(Fx::from_int(2)),
                shape: Primitive3d::Box,
                material: Material3d::pbr(Color::Cyan),
                cast_shadows: false,
            },
        );
    }
}

#[test]
fn inspect_3d_distinguishes_occluded_object_from_offscreen_object() {
    let tmp = TempDir::new("i3d_occ");
    let reg = Registry {
        entries: vec![entry::<WallScene>("{}", "wall scene")],
    };
    let mut eng = Engine::with_root(reg, &tmp.0).expect("engine");
    eng.execute(
        parse_command(r#"{"command":"open","game":"wall_scene_i3","seed":1}"#).unwrap(),
        &NoProgress,
    )
    .unwrap();
    let cmd = parse_command(
        r#"{"command":"inspect_3d","session":"s1","size":[320,180],"pixels":[[160,90],[5,5]],"targets":[10,20,30]}"#,
    )
    .expect("parse inspect_3d");
    assert!(matches!(cmd, Command::Inspect3d { .. }));
    let Response::Inspected3d {
        tick,
        has_3d,
        size,
        picks,
        visibility,
    } = eng.execute(cmd, &NoProgress).expect("inspect_3d")
    else {
        panic!("expected Inspected3d");
    };
    assert_eq!(tick, 0);
    assert!(has_3d);
    assert_eq!(size, [320, 180]);
    assert_eq!(picks.len(), 2);
    let wall_hit = picks[0].hit.as_ref().expect("center pixel hits wall");
    assert_eq!(wall_hit.draw_id, 1);
    assert!(picks[1].hit.is_none(), "corner pixel hits sky");

    let behind_wall = visibility.iter().find(|v| v.draw_id == 10).unwrap();
    let offscreen = visibility.iter().find(|v| v.draw_id == 20).unwrap();
    let visible = visibility.iter().find(|v| v.draw_id == 30).unwrap();
    assert!(behind_wall.projected_pixels > 0 && behind_wall.visible_pixels == 0);
    assert_eq!(behind_wall.blockers[0].draw_id, 1);
    assert_eq!(offscreen.projected_pixels, 0);
    assert!(offscreen.blockers.is_empty());
    assert!(visible.visible_pixels > 0 && visible.bbox.is_some());
}

#[test]
fn inspect_3d_on_pure_2d_session_returns_has_3d_false() {
    let tmp = TempDir::new("i3d_2d");
    let reg = Registry {
        entries: vec![entry::<pong::Pong>("{}", "pong")],
    };
    let mut eng = Engine::with_root(reg, &tmp.0).expect("engine");
    eng.execute(
        parse_command(r#"{"command":"open","game":"pong","seed":1}"#).unwrap(),
        &NoProgress,
    )
    .unwrap();
    let cmd = parse_command(
        r#"{"command":"inspect_3d","session":"s1","pixels":[[10,10]],"targets":[1]}"#,
    )
    .unwrap();
    let Response::Inspected3d {
        has_3d,
        picks,
        visibility,
        ..
    } = eng.execute(cmd, &NoProgress).expect("inspect_3d 2d")
    else {
        panic!("expected Inspected3d");
    };
    assert!(!has_3d);
    assert_eq!(picks.len(), 1);
    assert!(picks[0].hit.is_none());
    assert!(visibility.is_empty());
}
