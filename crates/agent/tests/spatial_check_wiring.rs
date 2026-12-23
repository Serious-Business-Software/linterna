use agent::{Command, Engine, NoProgress, Registry, Response, entry, parse_command};
use fixed::{Aabb3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, ColliderRole3d, DrawItem3d, DrawList3d, Material3d, Pose3d, Primitive3d,
    Projection3d, SpatialBody3d, SpatialShape3d, SpatialWorld3d,
};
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
struct SceneCfg {}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct SceneState {
    tick: u32,
}

fn box_body(id: u32, role: ColliderRole3d, min: [Fx; 3], max: [Fx; 3]) -> SpatialBody3d {
    SpatialBody3d {
        draw_id: id,
        role,
        shape: SpatialShape3d::Aabb(Aabb3 {
            min: Vec3Fx::new(min[0], min[1], min[2]),
            max: Vec3Fx::new(max[0], max[1], max[2]),
        }),
    }
}

fn fx(s: &str) -> Fx {
    Fx::from_decimal(s).expect("decimal")
}

struct TableCratesScene;

impl Game for TableCratesScene {
    type Config = SceneCfg;
    type State = SceneState;
    const NAME: &'static str = "table_crates_sc";
    const TICK_RATE: u32 = 60;

    fn init(_cfg: &SceneCfg, _seed: u32) -> Result<SceneState, ConfigError> {
        Ok(SceneState::default())
    }

    fn tick(s: &mut SceneState, _inputs: &Inputs, _ctx: &mut TickCtx) {
        s.tick += 1;
    }

    fn hash(s: &SceneState, h: &mut StateHasher) {
        h.write(&s.tick);
    }

    fn draw(_s: &SceneState, _out: &mut DrawList) {}

    fn draw_3d(_s: &SceneState, out: &mut DrawList3d) {
        out.set_camera(Camera3d::look_at(
            WorldPos3::from_units(Fx::ZERO, fx("3"), fx("8")),
            WorldPos3::ORIGIN,
            Vec3Fx::Y,
            Projection3d::Perspective {
                fov_y: Angle::from_degrees(60),
                near: fx("0.2"),
                far: fx("100"),
            },
        ));
        out.push(
            1,
            DrawItem3d::Primitive {
                pose: Pose3d {
                    pos: WorldPos3::from_units(fx("-1"), fx("1.7"), Fx::ZERO),
                    rot: QuatFx::IDENTITY,
                },
                scale: Vec3Fx::ONE,
                shape: Primitive3d::Box,
                material: Material3d::pbr(Color::Green),
                cast_shadows: false,
            },
        );
        out.push(
            6,
            DrawItem3d::Primitive {
                pose: Pose3d {
                    pos: WorldPos3::from_units(fx("100"), fx("0.5"), Fx::ZERO),
                    rot: QuatFx::IDENTITY,
                },
                scale: Vec3Fx::ONE,
                shape: Primitive3d::Box,
                material: Material3d::pbr(Color::Red),
                cast_shadows: false,
            },
        );
    }

    fn spatial_3d(_s: &SceneState, out: &mut SpatialWorld3d) {
        // Floor y in [-0.2, 0.0]
        out.bodies.push(box_body(
            10,
            ColliderRole3d::Static,
            [fx("-10"), fx("-0.2"), fx("-10")],
            [fx("10"), Fx::ZERO, fx("10")],
        ));
        // Table top at y = 1.2
        out.bodies.push(box_body(
            11,
            ColliderRole3d::Static,
            [fx("-2"), Fx::ZERO, fx("-2")],
            [fx("2"), fx("1.2"), fx("2")],
        ));
        // Crate 1 resting flush on y = 1.2 table
        out.bodies.push(box_body(
            1,
            ColliderRole3d::Dynamic,
            [fx("-1.5"), fx("1.2"), fx("-1.5")],
            [fx("-0.5"), fx("2.2"), fx("-0.5")],
        ));
        // Crate 2 floating 0.6000 above y = 1.2 table
        out.bodies.push(box_body(
            2,
            ColliderRole3d::Dynamic,
            [fx("0.5"), fx("1.8"), fx("-1.5")],
            [fx("1.5"), fx("2.8"), fx("-0.5")],
        ));
        // Crate 3 sinking -0.2500 into table (and separated in XZ from crate 1 & 2)
        out.bodies.push(box_body(
            3,
            ColliderRole3d::Dynamic,
            [fx("-0.5"), fx("0.95"), fx("0.5")],
            [fx("0.5"), fx("1.95"), fx("1.5")],
        ));
    }
}

#[test]
fn spatial_check_grounding_finds_elevated_support_and_flags_floating_or_sinking() {
    let tmp = TempDir::new("sc_ground");
    let reg = Registry {
        entries: vec![entry::<TableCratesScene>("{}", "table crates")],
    };
    let mut eng = Engine::with_root(reg, &tmp.0).expect("engine");
    eng.execute(
        parse_command(r#"{"command":"open","game":"table_crates_sc","seed":1}"#).unwrap(),
        &NoProgress,
    )
    .unwrap();
    let cmd = parse_command(
        r#"{"command":"spatial_check","session":"s1","checks":[{"kind":"grounding","ids":[1,2,3]}]}"#,
    )
    .expect("parse spatial_check");
    assert!(matches!(cmd, Command::SpatialCheck { .. }));
    let Response::SpatialChecked {
        has_3d,
        ok,
        findings,
        ..
    } = eng.execute(cmd, &NoProgress).expect("spatial_check")
    else {
        panic!("expected SpatialChecked");
    };
    assert!(has_3d);
    assert!(!ok);
    assert!(
        findings
            .iter()
            .any(|f| f.ids == vec![2] && f.measure == "0.6000"),
        "expected crate 2 floating 0.6000, got {findings:?}"
    );
    assert!(
        findings
            .iter()
            .any(|f| f.ids == vec![3] && f.measure == "-0.2500"),
        "expected crate 3 sinking -0.2500, got {findings:?}"
    );
    assert!(
        !findings.iter().any(|f| f.ids == vec![1]),
        "crate 1 resting on y=1.2 table should pass: {findings:?}"
    );
}

#[test]
fn spatial_check_intersections_framing_and_2d_fallback() {
    let tmp = TempDir::new("sc_all");
    let reg = Registry {
        entries: vec![
            entry::<TableCratesScene>("{}", "table crates"),
            entry::<pong::Pong>("{}", "pong"),
        ],
    };
    let mut eng = Engine::with_root(reg, &tmp.0).expect("engine");
    eng.execute(
        parse_command(r#"{"command":"open","game":"table_crates_sc","seed":1}"#).unwrap(),
        &NoProgress,
    )
    .unwrap();
    // Crate 3 overlaps static table 11 by 0.2500 along Y
    let ix_cmd = parse_command(
        r#"{"command":"spatial_check","session":"s1","checks":[{"kind":"intersections"},{"kind":"framing","ids":[1,6]}]}"#,
    )
    .unwrap();
    let Response::SpatialChecked { ok, findings, .. } = eng.execute(ix_cmd, &NoProgress).unwrap()
    else {
        panic!("expected SpatialChecked");
    };
    assert!(!ok);
    assert!(
        findings
            .iter()
            .any(|f| f.kind == "intersection" && f.ids.contains(&3) && f.ids.contains(&11)),
        "expected crate 3 / table 11 intersection: {findings:?}"
    );
    assert!(
        findings
            .iter()
            .any(|f| f.kind == "framing" && f.ids == vec![6]),
        "expected offscreen id 6 framing finding: {findings:?}"
    );
    assert!(
        !findings
            .iter()
            .any(|f| f.kind == "framing" && f.ids == vec![1])
    );

    // 2D session fallback
    eng.execute(
        parse_command(r#"{"command":"open","game":"pong","seed":1}"#).unwrap(),
        &NoProgress,
    )
    .unwrap();
    let p_cmd = parse_command(r#"{"command":"spatial_check","session":"s2"}"#).unwrap();
    let Response::SpatialChecked {
        has_3d,
        ok,
        findings,
        ..
    } = eng.execute(p_cmd, &NoProgress).unwrap()
    else {
        panic!("expected SpatialChecked");
    };
    assert!(!has_3d && ok && findings.is_empty());
}
