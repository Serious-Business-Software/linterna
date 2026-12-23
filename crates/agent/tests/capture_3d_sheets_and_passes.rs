use agent::spatial3d::{CaptureCamera3d, CapturePassArg, render_capture_3d};
use agent::{Command, Engine, NoProgress, Registry, Response, entry, parse_command};
use fixed::{Aabb3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, ColliderRole3d, DrawItem3d, DrawList3d, Environment3d, Light3dKind, Material3d,
    Pose3d, Primitive3d, Projection3d, Sky3d, SpatialBody3d, SpatialShape3d, SpatialWorld3d,
    Tonemap3d,
};
use game::{Color, ConfigError, DrawList, Game, Inputs, Rgba, StateHasher, TickCtx};
use render::capture::Capturer;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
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

struct BoxScene;

impl Game for BoxScene {
    type Config = BoxCfg;
    type State = BoxState;
    const NAME: &'static str = "box_scene_c3";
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
        let cam = Camera3d::look_at(
            WorldPos3::from_units(Fx::from_int(0), Fx::from_int(3), Fx::from_int(8)),
            WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::ZERO),
            Vec3Fx::Y,
            Projection3d::Perspective {
                fov_y: Angle::from_degrees(60),
                near: Fx::ratio(1, 5),
                far: Fx::from_int(100),
            },
        );
        out.set_camera(cam);
        out.set_environment(Environment3d {
            sky: Sky3d::Solid(Color::Rgba(Rgba::new(26, 32, 46, 255))),
            ambient_intensity: Fx::ratio(1, 2),
            fog: None,
            tonemap: Tonemap3d::None,
        });
        out.push(
            1,
            DrawItem3d::Light {
                kind: Light3dKind::Directional {
                    direction: Vec3Fx::new(Fx::ratio(-1, 2), Fx::from_int(-1), Fx::ratio(-1, 3)),
                },
                color: Color::White,
                intensity: Fx::from_int(2),
                shadows: false,
            },
        );
        out.push(
            2,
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
        out.push(
            3,
            DrawItem3d::Primitive {
                pose: Pose3d {
                    pos: WorldPos3::from_units(Fx::from_int(3), Fx::ZERO, Fx::from_int(-1)),
                    rot: QuatFx::IDENTITY,
                },
                scale: Vec3Fx::splat(Fx::from_int(2)),
                shape: Primitive3d::Sphere,
                material: Material3d::pbr(Color::Cyan),
                cast_shadows: false,
            },
        );
    }

    fn spatial_3d(_s: &BoxState, out: &mut SpatialWorld3d) {
        out.bodies.push(SpatialBody3d {
            draw_id: 2,
            role: ColliderRole3d::Static,
            shape: SpatialShape3d::Aabb(Aabb3 {
                min: Vec3Fx::splat(Fx::from_int(-1)),
                max: Vec3Fx::splat(Fx::ONE),
            }),
        });
        out.bodies.push(SpatialBody3d {
            draw_id: 3,
            role: ColliderRole3d::Dynamic,
            shape: SpatialShape3d::Sphere {
                center: Vec3Fx::new(Fx::from_int(3), Fx::ZERO, Fx::from_int(-1)),
                radius: Fx::ONE,
            },
        });
    }
}

fn read_png_ihdr(path: &std::path::Path) -> (u32, u32, Vec<u8>) {
    let bytes = std::fs::read(path).expect("read png");
    assert!(
        bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "valid PNG signature"
    );
    let w = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
    let h = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
    (w, h, bytes)
}

fn quadrant_bytes(w: u32, h: u32, px: &[u8], qx: u32, qy: u32) -> Vec<u8> {
    let (qw, qh) = (w / 2, h / 2);
    let mut out = Vec::with_capacity((qw * qh * 4) as usize);
    for y in (qy * qh)..((qy + 1) * qh) {
        let start = ((y * w + qx * qw) * 4) as usize;
        out.extend_from_slice(&px[start..start + (qw * 4) as usize]);
    }
    out
}

#[test]
fn capture_2d_response_stays_byte_compatible() {
    let plain = parse_command(r#"{"command":"capture","session":"s1","size":[320,180]}"#)
        .expect("parse plain capture");
    assert!(matches!(
        plain,
        Command::Capture {
            ref session,
            dir: None,
            size: [320, 180]
        } if session == "s1"
    ));

    let nulls = parse_command(
        r#"{"command":"capture","session":"s1","size":[320,180],"camera_3d":null,"pass":null}"#,
    )
    .expect("parse null 3d args");
    assert!(matches!(nulls, Command::Capture { .. }));

    let tmp = TempDir::new("c2d_compat");
    let reg = Registry {
        entries: vec![entry::<pong::Pong>("{}", "pong")],
    };
    let mut eng = Engine::with_root(reg, &tmp.0).expect("engine");
    eng.execute(
        parse_command(r#"{"command":"open","game":"pong","seed":1}"#).unwrap(),
        &NoProgress,
    )
    .expect("open pong");
    let resp = eng.execute(plain, &NoProgress).expect("capture pong");
    let val = serde_json::to_value(&resp).expect("serialize");
    let obj = val.as_object().expect("json object");
    assert_eq!(obj["response"], "captured");
    assert!(obj["description"].as_str().unwrap().contains("draw items"));
    assert_eq!(
        obj.keys().cloned().collect::<BTreeSet<_>>(),
        ["description", "path", "response", "size"]
            .into_iter()
            .map(String::from)
            .collect::<BTreeSet<_>>()
    );
}

#[test]
fn capture_3d_sheets_and_passes_work_through_engine() {
    let c3 = parse_command(
        r#"{"command":"capture","session":"s1","size":[320,180],"camera_3d":"sheet_4up"}"#,
    )
    .expect("parse sheet_4up");
    assert!(matches!(
        c3,
        Command::Capture3d {
            camera_3d: Some(CaptureCamera3d::Sheet4Up),
            pass: None,
            ..
        }
    ));

    let tmp = TempDir::new("c3d_sheets");
    let reg = Registry {
        entries: vec![entry::<BoxScene>("{}", "3d test box scene")],
    };
    let mut eng = Engine::with_root(reg, &tmp.0).expect("engine");
    eng.execute(
        parse_command(r#"{"command":"open","game":"box_scene_c3","seed":1}"#).unwrap(),
        &NoProgress,
    )
    .expect("open box_scene_c3");

    let sheet_cmd = parse_command(
        r#"{"command":"capture","session":"s1","dir":"sheet","size":[320,180],"camera_3d":"sheet_4up"}"#,
    )
    .unwrap();
    let Response::Captured { path, size, .. } =
        eng.execute(sheet_cmd, &NoProgress).expect("sheet_4up")
    else {
        panic!("expected Captured");
    };
    assert_eq!(size, [320, 180]);
    let (w, h, file_bytes) = read_png_ihdr(&path);
    assert_eq!((w, h), (320, 180));

    let sess = game::session::Session::<BoxScene>::from_json(serde_json::json!({}), 1, 60).unwrap();
    let mut cap = Capturer::new().expect("gpu");
    let (sheet_img, _) = render_capture_3d(
        &mut cap,
        &sess,
        [320, 180],
        Some(&CaptureCamera3d::Sheet4Up),
        None,
    )
    .expect("direct sheet_4up");
    assert_eq!(file_bytes, sheet_img.png_bytes().unwrap());
    let q0 = quadrant_bytes(w, h, &sheet_img.pixels, 0, 0);
    let q1 = quadrant_bytes(w, h, &sheet_img.pixels, 1, 0);
    let q2 = quadrant_bytes(w, h, &sheet_img.pixels, 0, 1);
    let q3 = quadrant_bytes(w, h, &sheet_img.pixels, 1, 1);
    assert_ne!(q0, q1);
    assert_ne!(q0, q2);
    assert_ne!(q1, q3);

    let mut pass_files = BTreeSet::new();
    for (tag, arg, dir) in [
        ("depth", CapturePassArg::Depth, "d"),
        ("id", CapturePassArg::Id, "i"),
        ("colliders", CapturePassArg::Colliders, "c"),
    ] {
        let cmd = parse_command(&format!(
            r#"{{"command":"capture","session":"s1","dir":"{dir}","size":[160,90],"pass":"{tag}"}}"#
        ))
        .unwrap();
        assert!(matches!(
            cmd,
            Command::Capture3d { pass: Some(p), .. } if p == arg
        ));
        let Response::Captured { path, .. } = eng.execute(cmd, &NoProgress).expect(tag) else {
            panic!("expected Captured");
        };
        let (pw, ph, pbytes) = read_png_ihdr(&path);
        assert_eq!((pw, ph), (160, 90));
        pass_files.insert(pbytes);
    }
    assert_eq!(pass_files.len(), 3);
}
