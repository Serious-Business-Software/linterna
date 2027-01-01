//! Measures what the shadows of lamps cost in a room with torches, without a window.
//!
//! It needs `--features d3` and does not compile without it.
//!
//! `cargo run --release -p render --features d3 --example lamp_shadows` prints a table. With a path for a PNG behind it,
//! it draws the room instead, without the shadows and with them.
//!
//! "every map anew" draws all maps in every frame, and the others keep those in which nothing changed. "no casters" has
//! the maps, cleared and looked up but with nothing in them.

use anyhow::Result;
use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Environment3d, LampShadows3d, Light3dKind, Lighting3d,
    Material3d, Pose3d, Primitive3d, Projection3d,
};
use game::render::{Detail, Quality, RenderPlan};
use game::{Color, DrawList, Rgba, View};
use render::capture::Capturer;
use render::compose::{Composer, GameFrame};
use render::d3::{LampShadowStats3d, ViewStats3d};
use render::gpu::Gpu;
use std::time::Instant;

const SIZE: [u32; 2] = [1920, 1080];
/// Of each turn of a scene, those that count and those before them, and how many turns each has.
const FRAMES: i32 = 8;
const WARM: i32 = 2;
const ROUNDS: i32 = 16;

/// Whether things that keep still cast shadows, and whether those that move do.
type Casters = [bool; 2];
const ALL: Casters = [true, true];

fn fx(v: f32) -> Fx {
    Fx((v * 65536.0) as i32)
}

fn at([x, y, z]: [f32; 3]) -> WorldPos3 {
    WorldPos3::from_units(fx(x), fx(y), fx(z))
}

fn thing(
    place: [f32; 3],
    size: [f32; 3],
    shape: Primitive3d,
    shade: u8,
    cast_shadows: bool,
) -> DrawItem3d {
    DrawItem3d::Primitive {
        pose: Pose3d {
            pos: at(place),
            rot: QuatFx::IDENTITY,
        },
        scale: Vec3Fx::new(fx(size[0]), fx(size[1]), fx(size[2])),
        shape,
        material: Material3d::pbr(Color::Rgba(Rgba::new(shade, shade, shade - 20, 255))),
        cast_shadows,
    }
}

/// A hall of 32 by 20 units with 21 pillars, 120 crates, 40 balls and 8 torches, as many of which cast as asked. With
/// `moves` the balls roll.
fn room(frame: i32, lamps: usize, moves: bool, casters: Casters) -> DrawList3d {
    let mut list = DrawList3d::new();
    let turn = frame as f32 * 0.05;
    let eye = [turn.sin() * 11.0, 2.2, 7.5];
    let to = [turn.sin() * 5.0, 1.0, -3.0];
    let projection = Projection3d::Perspective {
        fov_y: Angle::from_degrees(65),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(100),
    };
    list.set_camera(Camera3d::look_at(at(eye), at(to), Vec3Fx::Y, projection));
    list.set_environment(Environment3d {
        ambient_intensity: Fx::ratio(1, 20),
        ..Environment3d::default()
    });
    list.set_lighting(Lighting3d::LIGHTS_ONLY);
    let put = |list: &mut DrawList3d, place, size, shape, shade, still: bool| {
        let casts = casters[usize::from(!still)];
        list.push(1, thing(place, size, shape, shade, casts));
    };
    let block = Primitive3d::Box;
    put(
        &mut list,
        [0.0, -0.5, 0.0],
        [34.0, 1.0, 22.0],
        block,
        150,
        true,
    );
    put(
        &mut list,
        [0.0, 6.5, 0.0],
        [34.0, 1.0, 22.0],
        block,
        120,
        true,
    );
    for side in [-1.0, 1.0] {
        put(
            &mut list,
            [16.5 * side, 3.0, 0.0],
            [1.0, 6.0, 20.0],
            block,
            140,
            true,
        );
        put(
            &mut list,
            [0.0, 3.0, 10.5 * side],
            [32.0, 6.0, 1.0],
            block,
            140,
            true,
        );
    }
    for i in 0..21 {
        let place = [(i % 7) as f32 * 4.6 - 13.8, 3.0, (i / 7) as f32 * 6.0 - 6.0];
        put(
            &mut list,
            place,
            [0.9, 6.0, 0.9],
            Primitive3d::Cylinder,
            170,
            true,
        );
    }
    for i in 0..120 {
        let (x, z) = (
            (i * 37 % 120) as f32 * 0.26 - 15.5,
            (i * 53 % 119) as f32 * 0.16 - 9.4,
        );
        let size = 0.35 + (i % 5) as f32 * 0.12;
        put(&mut list, [x, size / 2.0, z], [size; 3], block, 190, true);
    }
    for i in 0..40 {
        let along = i as f32 * 0.7 + if moves { turn * 3.0 } else { 0.0 };
        let place = [
            along.sin() * (4.0 + i as f32 * 0.25),
            0.3,
            along.cos() * 8.0,
        ];
        put(&mut list, place, [0.6; 3], Primitive3d::Sphere, 220, !moves);
    }
    for i in 0..8 {
        let kind = Light3dKind::Point {
            pos: at([(i % 4) as f32 * 8.5 - 12.0, 2.6, (i / 4) as f32 * 7.0 - 3.5]),
            range: Fx::from_int(11),
        };
        let light = DrawItem3d::Light {
            kind,
            color: Color::Rgba(Rgba::new(255, 190, 120, 255)),
            intensity: fx(9.0 + i as f32),
            shadows: i < lamps,
        };
        list.push(2, light);
    }
    if lamps > 0 {
        list.set_lamp_shadows(LampShadows3d::default());
    }
    list
}

/// A scene, what it is drawn with, and what its frames took.
struct Run {
    name: String,
    lamps: usize,
    moves: bool,
    casters: Casters,
    composer: Composer,
    stats: Vec<(ViewStats3d, LampShadowStats3d)>,
    /// Milliseconds to list and submit a frame.
    cpu: Vec<f64>,
    /// Nanoseconds of the graphics card.
    gpu: Vec<u64>,
}

/// The value that a quarter of them are below, since other work on a computer only ever adds time.
fn low(mut all: Vec<f64>) -> f64 {
    all.sort_by(f64::total_cmp);
    all.get(all.len() / 4).copied().unwrap_or(f64::NAN)
}

impl Run {
    fn new(
        gpu: &Gpu,
        detail: Detail,
        (name, lamps): (String, usize),
        moves: bool,
        (casters, keep): (Casters, bool),
    ) -> Self {
        let format = render::pipeline::OFFSCREEN_FORMAT;
        let mut composer = Composer::new(gpu, format, &[], Some(Quality::Full));
        composer.set_detail(detail);
        composer.time_frames(gpu);
        composer.d3_mut().keep_lamp_maps(keep);
        Self {
            name,
            lamps,
            moves,
            casters,
            composer,
            stats: Vec::new(),
            cpu: Vec::new(),
            gpu: Vec::new(),
        }
    }

    /// Draws the frames of one turn, of which the first ones do not count.
    fn turn(&mut self, gpu: &Gpu, view: &wgpu::TextureView, round: i32) {
        let (plan, flat, mut times) = (RenderPlan::default(), DrawList::default(), Vec::new());
        for i in -WARM..FRAMES {
            let list = room(round * FRAMES + i, self.lamps, self.moves, self.casters);
            let look = View {
                center: WorldPos::default(),
                half_height: Fx::from_int(10),
            };
            let start = Instant::now();
            let frame = GameFrame::still_3d(&flat, &list, &plan, look, None, 255, 0, 60);
            let mut encoder = gpu.device.create_command_encoder(&Default::default());
            self.composer.draw(gpu, &mut encoder, view, SIZE, &frame);
            gpu.queue.submit([encoder.finish()]);
            let cpu = start.elapsed().as_secs_f64() * 1e3;
            let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
            times.clear();
            self.composer.take_gpu_times(gpu, &mut times);
            if i >= 0 && round >= 0 {
                let d3 = self.composer.d3();
                self.stats.push((d3.view_stats(), d3.lamp_shadow_stats()));
                self.cpu.push(cpu);
                self.gpu.append(&mut times);
            }
        }
    }

    fn times(&self) -> [f64; 2] {
        let gpu = self.gpu.iter().map(|&t| t as f64 / 1e6);
        [low(self.cpu.clone()), low(gpu.collect())]
    }

    fn row(&mut self, base: [f64; 2]) {
        self.stats.sort_by_key(|s| s.0.shadow_draws);
        let (v, l) = self.stats[self.stats.len() / 2];
        let [cpu, gpu] = self.times();
        println!(
            "| {} | {} | {} | {} | {} | {} | {} | {cpu:.2} | {:+.2} | {gpu:.2} | {:+.2} |",
            self.name,
            l.lamps,
            l.drawn,
            l.kept,
            l.skipped,
            v.shadow_draws,
            v.shadow_triangles,
            cpu - base[0],
            gpu - base[1],
        );
    }
}

fn table() -> Result<()> {
    let gpu = Gpu::new_headless_timed()?;
    println!("{}, {} by {}", gpu.adapter_summary(), SIZE[0], SIZE[1]);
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
        format: render::pipeline::OFFSCREEN_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    for detail in Detail::ALL {
        let run = |(name, lamps): (&str, usize), moves, (casters, keep)| {
            Run::new(
                &gpu,
                detail,
                (name.to_owned(), lamps),
                moves,
                (casters, keep),
            )
        };
        let mut runs = vec![run(("no lamp casts", 0), false, (ALL, true))];
        for lamps in 1..=8 {
            let name = format!("still, {lamps} may cast");
            runs.push(run((&name, lamps), false, (ALL, true)));
        }
        let anew = ("still, 8, every map anew", 8);
        runs.push(run(anew, false, (ALL, false)));
        let none = ("still, 8, no casters", 8);
        runs.push(run(none, false, ([false, false], true)));
        runs.push(run(("moving, 8 may cast", 8), true, (ALL, true)));
        let anew = ("moving, 8, every map anew", 8);
        runs.push(run(anew, true, (ALL, false)));
        runs.push(run(
            ("moving, 8, only still casters", 8),
            true,
            ([true, false], true),
        ));
        // The scenes take turns, so that all of them see the same clock speeds. The first round makes pipelines.
        for round in -1..ROUNDS {
            for run in &mut runs {
                run.turn(&gpu, &view, round);
            }
        }
        let bytes = runs[8].composer.d3().lamp_shadow_stats().texture_bytes;
        println!("\n{detail:?}: the maps take {} MiB\n", bytes >> 20);
        println!(
            "| room | lamps | maps drawn | kept | left out | shadow draws | shadow triangles | processor ms | more | graphics ms | more |"
        );
        println!("|---|---|---|---|---|---|---|---|---|---|---|");
        let base = runs[0].times();
        runs.iter_mut().for_each(|run| run.row(base));
    }
    Ok(())
}

fn picture(path: &str) -> Result<()> {
    let size = [960, 540];
    let mut capturer = Capturer::new()?;
    let mut pixels = Vec::new();
    for lamps in [0, 8] {
        let list = room(6, lamps, false, ALL);
        pixels.extend(
            capturer
                .capture_3d(&list, &DrawList::default(), size)?
                .pixels,
        );
    }
    let file = std::fs::File::create(path)?;
    let mut encoder = png::Encoder::new(file, size[0], 2 * size[1]);
    encoder.set_color(png::ColorType::Rgba);
    encoder.write_header()?.write_image_data(&pixels)?;
    Ok(())
}

fn main() -> Result<()> {
    match std::env::args().nth(1) {
        Some(path) => picture(&path),
        None => table(),
    }
}
