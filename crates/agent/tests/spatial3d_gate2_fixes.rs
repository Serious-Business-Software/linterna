use agent::{Engine, ErrorCode, NoProgress, Registry, Response, entry, parse_command};
use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{Camera3d, DrawItem3d, DrawList3d, Material3d, Pose3d, Primitive3d, Projection3d};
use game::{Color, ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx};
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
struct BoxCfg {}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct BoxState {
    tick: u32,
}

struct GateBoxGame;

impl Game for GateBoxGame {
    type Config = BoxCfg;
    type State = BoxState;
    const NAME: &'static str = "gate_box_f1";
    const TICK_RATE: u32 = 60;

    fn init(_cfg: &BoxCfg, _seed: u32) -> Result<BoxState, ConfigError> {
        Ok(BoxState::default())
    }

    fn tick(s: &mut BoxState, _inputs: &Inputs, _ctx: &mut TickCtx) {
        s.tick += 1;
    }

    fn hash(s: &BoxState, h: &mut StateHasher) {
        h.write(&s.tick);
    }

    fn draw(_s: &BoxState, _out: &mut DrawList) {}

    fn draw_3d(_s: &BoxState, out: &mut DrawList3d) {
        out.set_camera(Camera3d::look_at(
            WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(6)),
            WorldPos3::ORIGIN,
            Vec3Fx::Y,
            Projection3d::Perspective {
                fov_y: Angle::from_degrees(60),
                near: Fx::ratio(1, 5),
                far: Fx::from_int(100),
            },
        ));
        out.push(
            1,
            DrawItem3d::Primitive {
                pose: Pose3d {
                    pos: WorldPos3::ORIGIN,
                    rot: QuatFx::IDENTITY,
                },
                scale: Vec3Fx::splat(Fx::from_int(2)),
                shape: Primitive3d::Box,
                material: Material3d::pbr(Color::Red),
                cast_shadows: false,
            },
        );
    }
}

#[test]
fn inspect_3d_large_oob_pixels_return_none_without_overflow() {
    let tmp = TempDir::new("f1_oob");
    let reg = Registry {
        entries: vec![entry::<GateBoxGame>("{}", "gate box")],
    };
    let mut eng = Engine::with_root(reg, &tmp.0).unwrap();
    eng.execute(
        parse_command(r#"{"command":"open","game":"gate_box_f1","seed":1}"#).unwrap(),
        &NoProgress,
    )
    .unwrap();
    let cmd = parse_command(
        r#"{"command":"inspect_3d","session":"s1","size":[64,64],"pixels":[[100000000,100000000],[4294967295,1]]}"#,
    )
    .unwrap();
    let Response::Inspected3d { picks, .. } = eng.execute(cmd, &NoProgress).unwrap() else {
        panic!("expected Inspected3d");
    };
    assert_eq!(picks.len(), 2);
    assert!(picks[0].hit.is_none());
    assert!(picks[1].hit.is_none());
}

#[test]
fn sheet_4up_handles_tiny_and_rejects_oversized_sizes_cleanly() {
    let tmp = TempDir::new("f1_sheet");
    let reg = Registry {
        entries: vec![entry::<GateBoxGame>("{}", "gate box")],
    };
    let mut eng = Engine::with_root(reg, &tmp.0).unwrap();
    eng.execute(
        parse_command(r#"{"command":"open","game":"gate_box_f1","seed":1}"#).unwrap(),
        &NoProgress,
    )
    .unwrap();

    let tiny = parse_command(
        r#"{"command":"capture","session":"s1","dir":"tiny","size":[1,1],"camera_3d":"sheet_4up"}"#,
    )
    .unwrap();
    let Response::Captured { size, .. } = eng.execute(tiny, &NoProgress).expect("1x1 sheet_4up")
    else {
        panic!("expected Captured");
    };
    assert_eq!(size, [1, 1]);

    for bad_size in ["[32768,32768]", "[4294967295,1]"] {
        let cmd = parse_command(&format!(
            r#"{{"command":"capture","session":"s1","dir":"bad","size":{bad_size},"camera_3d":"sheet_4up"}}"#
        ))
        .unwrap();
        let err = eng
            .execute(cmd, &NoProgress)
            .expect_err("oversized sheet_4up must return Capture error");
        assert_eq!(err.code, ErrorCode::Capture);
    }
}
