//! An agent can ask for the pictures that show how much detail things are drawn with.

use agent::spatial3d::{CaptureCamera3d, CapturePassArg, render_capture_3d};
use agent::{Command, parse_command};
use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Material3d, Mesh3dId, ModelPack, Pose3d, Primitive3d,
    Projection3d,
};
use game::session::Session;
use game::{Color, ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx};
use render::capture::Capturer;
use render::d3::ONE_PIECE_RGB;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

static PROPS: ModelPack = ModelPack {
    blobs: &[include_bytes!(
        "../../samples/packed/models/beacon_prop.l3d"
    )],
};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
struct Config {}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct State {}

/// A packed model on the left and a box on the right.
struct Props;

impl Game for Props {
    type Config = Config;
    type State = State;
    const NAME: &'static str = "props";
    const TICK_RATE: u32 = 60;

    fn init(_config: &Config, _seed: u32) -> Result<State, ConfigError> {
        Ok(State {})
    }

    fn tick(_state: &mut State, _inputs: &Inputs, _ctx: &mut TickCtx) {}

    fn hash(_state: &State, _h: &mut StateHasher) {}

    fn draw(_state: &State, _out: &mut DrawList) {}

    fn draw_3d(_state: &State, out: &mut DrawList3d) {
        let projection = Projection3d::Perspective {
            fov_y: Angle::from_degrees(60),
            near: Fx::ratio(1, 5),
            far: Fx::from_int(200),
        };
        let at = |x, z| WorldPos3::from_units(Fx::from_int(x), Fx::ZERO, Fx::from_int(z));
        out.set_camera(Camera3d::look_at(at(0, 8), at(0, 0), Vec3Fx::Y, projection));
        let pose = |x| Pose3d {
            pos: at(x, 0),
            rot: QuatFx::IDENTITY,
        };
        out.push(
            1,
            DrawItem3d::Mesh {
                pose: pose(-3),
                scale: Vec3Fx::ONE,
                mesh: Mesh3dId {
                    pack: &PROPS,
                    index: 0,
                },
                submesh: None,
                material_override: None,
                cast_shadows: false,
            },
        );
        out.push(
            2,
            DrawItem3d::Primitive {
                pose: pose(3),
                scale: Vec3Fx::splat(Fx::from_int(2)),
                shape: Primitive3d::Box,
                material: Material3d::pbr(Color::Red),
                cast_shadows: false,
            },
        );
    }
}

fn pass(name: &str) -> CapturePassArg {
    let text =
        format!(r#"{{"command":"capture","session":"s1","size":[320,180],"pass":"{name}"}}"#);
    match parse_command(&text) {
        Ok(Command::Capture3d { pass: Some(p), .. }) => p,
        other => panic!("{other:?}"),
    }
}

/// The colors in the picture, without those of pixels that show nothing.
fn colors(cap: &mut Capturer, name: &str, camera: Option<&CaptureCamera3d>) -> BTreeSet<[u8; 3]> {
    let session = Session::<Props>::from_json(serde_json::json!({}), 1, 60).unwrap();
    let (image, about) =
        render_capture_3d(cap, &session, [320, 180], camera, Some(pass(name))).unwrap();
    assert!(
        camera.is_some() || about.contains(&format!("pass={:?}", pass(name))),
        "{about}"
    );
    let shown = image.pixels.chunks_exact(4).filter(|p| p[3] != 0);
    shown.map(|p| [p[0], p[1], p[2]]).collect()
}

/// Both things have one version, so they are gray, and in the ordinary picture they are not.
#[test]
fn an_agent_sees_clusters_and_levels_of_detail() {
    let mut cap = Capturer::new().unwrap();
    let gray = BTreeSet::from([ONE_PIECE_RGB]);
    assert_eq!(colors(&mut cap, "clusters", None), gray);
    assert_eq!(colors(&mut cap, "detail_levels", None), gray);
    assert!(colors(&mut cap, "color", None).len() > 1);
    assert_eq!(pass("clusters"), CapturePassArg::Clusters);
    assert_eq!(pass("detail_levels"), CapturePassArg::DetailLevels);
}

#[test]
fn the_sheet_of_four_views_shows_them_too() {
    let mut cap = Capturer::new().unwrap();
    for name in ["clusters", "detail_levels"] {
        let sheet = colors(&mut cap, name, Some(&CaptureCamera3d::Sheet4Up));
        assert!(sheet.contains(&ONE_PIECE_RGB), "{name}: {sheet:?}");
    }
}
