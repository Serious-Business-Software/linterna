use agent::spatial3d::CaptureCamera3d;
use agent::{Command, Engine, NoProgress, Registry, Response, entry};
use fixed::{Fx, Vec3Fx, WorldPos3};
use game::d3::{Camera3d, DrawList3d, Projection3d};
use game::render::{PostPass, PostStage, RenderPlan, ShaderSource};
use game::{Color, ConfigError, DrawList, Game, Inputs, Rgba, StateHasher, TickCtx};
use render::readback::RgbaImage;
use std::path::{Path, PathBuf};

const SIZE: [u32; 2] = [64, 36];
const RED: &[ShaderSource] = &[ShaderSource::post(
    "overlay",
    "fn post(i: LnPostIn) -> vec4<f32> { return vec4<f32>(1.0, 0.0, 0.0, 1.0); }",
)];
const GREEN: &[ShaderSource] = &[ShaderSource::post(
    "overlay",
    "fn post(i: LnPostIn) -> vec4<f32> { return vec4<f32>(0.0, 1.0, 0.0, 1.0); }",
)];

struct Scene<const MODE: u8>;

impl<const MODE: u8> Game for Scene<MODE> {
    type Config = ();
    type State = ();
    const NAME: &'static str = match MODE {
        0 => "red_2d",
        1 => "green_3d",
        2 => "unregistered",
        _ => "unregistered_3d",
    };
    const TICK_RATE: u32 = 60;

    fn init(_: &(), _: u32) -> Result<(), ConfigError> {
        Ok(())
    }
    fn tick(_: &mut (), _: &Inputs, _: &mut TickCtx) {}
    fn hash(_: &(), _: &mut StateHasher) {}
    fn draw(_: &(), _: &mut DrawList) {}
    fn draw_3d(_: &(), out: &mut DrawList3d) {
        if matches!(MODE, 1 | 3) {
            out.set_camera(Camera3d::look_at(
                WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(3)),
                WorldPos3::ORIGIN,
                Vec3Fx::Y,
                Projection3d::Orthographic {
                    half_height: Fx::ONE,
                    near: Fx::ratio(1, 10),
                    far: Fx::from_int(10),
                },
            ));
        }
    }
    fn background(_: &()) -> Option<Color> {
        Some(Color::Rgba(Rgba::rgb(0, 0, 255)))
    }
    fn render(_: &(), plan: &mut RenderPlan) {
        plan.post(
            PostStage::Final,
            PostPass::Custom {
                shader: "overlay",
                params: [[Fx::ZERO; 4]; 4],
                textures: [None; 2],
            },
        );
    }
    fn shaders() -> &'static [ShaderSource] {
        match MODE {
            0 => RED,
            1 => GREEN,
            _ => &[],
        }
    }
}

struct ScratchDir(PathBuf);

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn open(engine: &mut Engine, game: &str) -> String {
    let command = Command::Open {
        game: game.into(),
        seed: 1,
        config: None,
        sets: Vec::new(),
    };
    let Response::Opened { session, .. } = engine.execute(command, &NoProgress).unwrap() else {
        panic!("expected an open session");
    };
    session
}

fn capture(
    engine: &mut Engine,
    session: &str,
    dir: &Path,
    camera_3d: Option<CaptureCamera3d>,
) -> (Vec<u8>, String) {
    let command = if camera_3d.is_some() {
        Command::Capture3d {
            session: session.into(),
            dir: Some(dir.into()),
            size: SIZE,
            camera_3d,
            pass: None,
        }
    } else {
        Command::Capture {
            session: session.into(),
            dir: Some(dir.into()),
            size: SIZE,
        }
    };
    let Response::Captured {
        path, description, ..
    } = engine.execute(command, &NoProgress).unwrap()
    else {
        panic!("expected a capture");
    };
    (std::fs::read(path).unwrap(), description)
}

fn solid_png(rgba: [u8; 4]) -> Vec<u8> {
    RgbaImage {
        width: SIZE[0],
        height: SIZE[1],
        pixels: rgba.repeat((SIZE[0] * SIZE[1]) as usize),
    }
    .png_bytes()
    .unwrap()
}

#[test]
fn captures_use_the_session_shaders_even_when_games_share_shader_names() {
    let dir = ScratchDir(std::env::temp_dir().join(format!(
        "linterna-agent-capture-shaders-{}",
        std::process::id()
    )));
    let mut engine = Engine::new(Registry {
        entries: vec![
            entry::<Scene<0>>("null", "2D shader"),
            entry::<Scene<1>>("null", "3D shader"),
            entry::<Scene<2>>("null", "No registered shaders"),
        ],
    });
    let red = open(&mut engine, Scene::<0>::NAME);
    let green = open(&mut engine, Scene::<1>::NAME);
    let unregistered = open(&mut engine, Scene::<2>::NAME);

    for (session, folder, color, fallback) in [
        (&red, "2d", [255, 0, 0, 255], false),
        (&green, "3d", [0, 255, 0, 255], false),
        (&unregistered, "unregistered", [0, 0, 255, 255], true),
        (&red, "back-to-2d", [255, 0, 0, 255], false),
    ] {
        let (png, description) = capture(&mut engine, session, &dir.0.join(folder), None);
        assert_eq!(
            description.contains("fallback: shaders/overlay.wgsl:"),
            fallback,
            "{folder}: {description}"
        );
        assert!(
            png == solid_png(color),
            "{folder}: expected solid {color:?}"
        );
    }
}

#[test]
fn three_dimensional_colour_captures_report_shader_fallbacks_once() {
    let dir = ScratchDir(std::env::temp_dir().join(format!(
        "linterna-agent-capture-shader-fallback-{}",
        std::process::id()
    )));
    let mut engine = Engine::new(Registry {
        entries: vec![entry::<Scene<3>>("null", "No registered 3D shaders")],
    });
    let session = open(&mut engine, Scene::<3>::NAME);

    for (folder, camera) in [
        ("active", CaptureCamera3d::Active),
        ("sheet", CaptureCamera3d::Sheet4Up),
    ] {
        let (_, description) = capture(&mut engine, &session, &dir.0.join(folder), Some(camera));
        assert_eq!(
            description
                .matches("fallback: shaders/overlay.wgsl:")
                .count(),
            1,
            "{folder}: {description}"
        );
    }
}
