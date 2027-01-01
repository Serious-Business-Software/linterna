//! Draws a model with and without light in its skin, or measures what that costs, without a window.
//!
//! It needs `--features d3` and does not compile without it.
//!
//! `cargo run --release -p render --features d3 --example skin_light -- MODEL.glb` prints a table. With a path for a PNG
//! behind it, it draws the model instead: lit from the front, from behind by the sun and from behind by a lamp, and
//! below each the same with light in the materials that have both extensions for it.

use anyhow::{Context, Result, ensure};
use assets3d::{L3dSimBundle, L3dView};
use devtools::models3d_pack::{ModelSpec, pack_models};
use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Environment3d, LampShadows3d, Light3dKind, Mesh3dId,
    ModelPack, Pose3d, Projection3d, Sky3d,
};
use game::render::{Detail, Quality, RenderPlan};
use game::{Color, DrawList, Rgba, View};
use render::capture::Capturer;
use render::compose::{Composer, GameFrame};
use render::gpu::Gpu;
use std::collections::BTreeMap;

const SIZE: [u32; 2] = [1920, 1080];
const FRAMES: i32 = 8;
const WARM: i32 = 2;
const ROUNDS: i32 = 16;
const LIGHTS: [&str; 3] = ["sun in front", "sun behind", "lamp behind"];

/// A model without and with light in it, and the ball around it.
struct Model {
    meshes: [Mesh3dId; 2],
    middle: [f32; 3],
    size: f32,
}

fn load(path: &str) -> Result<Model> {
    let mut bytes = std::fs::read(path).with_context(|| path.to_owned())?;
    let dir = std::env::temp_dir().join(format!("linterna-skin-light-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join("with.glb"), &bytes)?;
    // Under another name, just as long, the extension means nothing.
    let name = b"KHR_materials_volume";
    while let Some(i) = bytes.windows(name.len()).position(|w| w == name) {
        bytes[i] = b'X';
    }
    std::fs::write(dir.join("without.glb"), &bytes)?;
    let spec = |name: &str| (name.to_owned(), ModelSpec::Path(format!("{name}.glb")));
    let packed = pack_models(&dir, &BTreeMap::from(["with", "without"].map(spec)));
    std::fs::remove_dir_all(&dir)?;
    let packed = packed?;
    let inside = L3dView::parse(&packed[0].l3d)?.subsurface()?;
    ensure!(!inside.is_empty(), "no material of {path} lets light in");
    let bounds = L3dSimBundle::decode(&packed[0].l3d)?.sim.bounds;
    let (middle, half) = (bounds.center(), bounds.half_extents());
    let size = [half.x, half.y, half.z].map(float);
    let meshes = [1, 0].map(|i: usize| {
        let blobs = Vec::leak(vec![&*Vec::leak(packed[i].l3d.clone())]);
        let pack = Box::leak(Box::new(ModelPack { blobs }));
        Mesh3dId { pack, index: 0 }
    });
    Ok(Model {
        meshes,
        middle: [middle.x, middle.y, middle.z].map(float),
        size: size.iter().map(|v| v * v).sum::<f32>().sqrt(),
    })
}

fn float(v: Fx) -> f32 {
    v.0 as f32 / 65536.0
}

fn fx(v: f32) -> Fx {
    Fx((v * 65536.0) as i32)
}

/// The model fills the height of the picture, and turns a little with each frame.
fn scene(model: &Model, with: bool, light: usize, frame: i32) -> DrawList3d {
    let mut list = DrawList3d::new();
    let turn = 0.4 + frame as f32 * 0.002;
    let from = |angle: f32, up: f32, far: f32| {
        let way = [angle.sin(), up, -angle.cos()];
        let [x, y, z] = [0, 1, 2].map(|i| fx(model.middle[i] + way[i] * far * model.size));
        WorldPos3::from_units(x, y, z)
    };
    let projection = Projection3d::Perspective {
        fov_y: Angle::from_degrees(30),
        near: fx(model.size / 10.0),
        far: fx(model.size * 100.0),
    };
    let (eye, to) = (from(turn, 0.0, 3.2), from(0.0, 0.0, 0.0));
    list.set_camera(Camera3d::look_at(eye, to, Vec3Fx::Y, projection));
    list.set_environment(Environment3d {
        sky: Sky3d::Gradient {
            zenith: Color::White,
            horizon: Color::Rgba(Rgba::new(110, 115, 125, 255)),
            nadir: Color::Rgba(Rgba::new(70, 68, 66, 255)),
        },
        ambient_intensity: Fx::ratio(1, 5),
        ..Environment3d::default()
    });
    let sun = |angle: f32| Light3dKind::Directional {
        direction: Vec3Fx::new(fx(-angle.sin()), fx(-0.3), fx(angle.cos())),
    };
    let (kind, intensity) = match light {
        0 => (sun(turn - 0.9), 3.0),
        1 => (sun(turn + 2.7), 5.0),
        _ => {
            list.set_lamp_shadows(LampShadows3d::default());
            let (pos, range) = (from(turn + 2.7, 0.3, 2.0), fx(model.size * 10.0));
            let kind = Light3dKind::Point { pos, range };
            (kind, 60.0 * model.size * model.size)
        }
    };
    let light = DrawItem3d::Light {
        kind,
        color: Color::White,
        intensity: fx(intensity),
        shadows: true,
    };
    list.push(1, light);
    let item = DrawItem3d::Mesh {
        pose: Pose3d {
            pos: WorldPos3::default(),
            rot: QuatFx::IDENTITY,
        },
        scale: Vec3Fx::ONE,
        mesh: model.meshes[usize::from(with)],
        submesh: None,
        material_override: None,
        cast_shadows: true,
    };
    list.push(2, item);
    list
}

/// The milliseconds that a quarter of the frames are below, since other work on a computer only ever adds time.
fn low(all: &mut [u64]) -> f64 {
    all.sort_unstable();
    all.get(all.len() / 4).map_or(f64::NAN, |&t| t as f64 / 1e6)
}

fn table(model: &Model) -> Result<()> {
    let gpu = Gpu::new_headless_timed()?;
    println!("{}, {} by {}", gpu.adapter_summary(), SIZE[0], SIZE[1]);
    let format = render::pipeline::OFFSCREEN_FORMAT;
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("measured"),
        size: wgpu::Extent3d {
            width: SIZE[0],
            height: SIZE[1],
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let target = texture.create_view(&Default::default());
    println!("\n| light | detail | graphics ms without | with | more |\n|---|---|---|---|---|");
    for (light, name) in LIGHTS.iter().enumerate() {
        for detail in Detail::ALL {
            let mut runs = [false, true].map(|with| {
                let mut composer = Composer::new(&gpu, format, &[], Some(Quality::Full));
                composer.set_detail(detail);
                composer.time_frames(&gpu);
                (with, composer, Vec::new())
            });
            // The two take turns, so that both see the same clock speeds. The first round makes pipelines.
            for round in -1..ROUNDS {
                for (with, composer, times) in &mut runs {
                    for i in -WARM..FRAMES {
                        let list = scene(model, *with, light, round * FRAMES + i);
                        let (plan, flat) = (RenderPlan::default(), DrawList::default());
                        let look = View {
                            center: WorldPos::default(),
                            half_height: Fx::from_int(10),
                        };
                        let frame =
                            GameFrame::still_3d(&flat, &list, &plan, look, None, 255, 0, 60);
                        let mut encoder = gpu.device.create_command_encoder(&Default::default());
                        composer.draw(&gpu, &mut encoder, &target, SIZE, &frame);
                        gpu.queue.submit([encoder.finish()]);
                        let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
                        let mut took = Vec::new();
                        composer.take_gpu_times(&gpu, &mut took);
                        if i >= 0 && round >= 0 {
                            times.append(&mut took);
                        }
                    }
                }
            }
            let [a, b] = runs.map(|(_, _, mut times)| low(&mut times));
            println!("| {name} | {detail:?} | {a:.2} | {b:.2} | {:+.2} |", b - a);
        }
    }
    Ok(())
}

fn picture(model: &Model, path: &str) -> Result<()> {
    let [side, lights] = [480, LIGHTS.len()];
    let mut capturer = Capturer::new()?;
    let mut pixels = Vec::new();
    for with in [false, true] {
        let mut row = Vec::new();
        for light in 0..lights {
            let list = scene(model, with, light, 0);
            let size = [side as u32; 2];
            row.push(
                capturer
                    .capture_3d(&list, &DrawList::default(), size)?
                    .pixels,
            );
        }
        for y in 0..side {
            let line = |p: &Vec<u8>| p[y * side * 4..(y + 1) * side * 4].to_vec();
            pixels.extend(row.iter().flat_map(line));
        }
    }
    let file = std::fs::File::create(path)?;
    let mut encoder = png::Encoder::new(file, (side * lights) as u32, 2 * side as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.write_header()?.write_image_data(&pixels)?;
    Ok(())
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let model = load(&args.next().context("give the path of a GLB")?)?;
    match args.next() {
        Some(path) => picture(&model, &path),
        None => table(&model),
    }
}
