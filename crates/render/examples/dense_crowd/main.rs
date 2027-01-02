//! Measures 22 dense characters running in a stadium, without a window.
//!
//! It needs `--features d3` and does not compile without it.
//!
//! `cargo run --release -p render --features d3 --example dense_crowd` measures a body made here, of 150,000 and of
//! 300,000 triangles, so it runs anywhere. Paths of `.glb` or packed `.l3d` files behind it are measured in their place.
//! Options:
//!
//! - `--size 3840x2160`: the picture, 1920 by 1080 without it.
//! - `--leave-out 6-18`: the groups of parts that are not drawn, such as the other shirts of a team.
//! - `--frames 120`: how many frames of each row are measured.
//! - `--pack full` or `--pack levels`: only one way to pack. `full` has the full mesh alone, as `encode_l3d` writes it, and
//!   `levels` is what `cargo xtask assets` makes.
//! - `--pictures DIR`: also writes a PNG of each scene, and one of its levels of detail.
//! - `--fresh`: packs again. Packs are kept in `target/dense-crowd` since a dense body takes long, so use this after a
//!   change to the packer.

mod body;
mod measure;
mod scene;

use anyhow::{Context, Result};
use assets3d::{L3dVertexWords, L3dView, ModelAsset3d};
use devtools::models3d::prepare_model_for_pack;
use devtools::models3d_cook::{ModelPackOptions, cook_model_to_l3d2};
use game::DrawList;
use measure::measure;
use render::capture::Capturer;
use render::d3::CapturePass3d;
use render::gpu::Gpu;
use scene::{PLAYERS, Player, VIEWS};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// A packed model, from the last run if it is there.
fn packed(
    name: &str,
    levels: bool,
    fresh: bool,
    make: impl Fn() -> Result<ModelAsset3d>,
) -> Result<&'static [u8]> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/dense-crowd");
    let kind = if levels { "levels" } else { "full" };
    let path = dir.join(format!("{name}.{kind}.l3d"));
    if !fresh && let Ok(bytes) = std::fs::read(&path) {
        return Ok(Vec::leak(bytes));
    }
    let mut model = make()?;
    let start = Instant::now();
    let bytes = match levels {
        true => {
            prepare_model_for_pack(&mut model)?;
            cook_model_to_l3d2(&model, &ModelPackOptions::default())?
        }
        false => model.encode_l3d(),
    };
    eprintln!(
        "packed {name} ({kind}) in {:.1} s",
        start.elapsed().as_secs_f64()
    );
    std::fs::create_dir_all(&dir)?;
    std::fs::write(&path, &bytes)?;
    Ok(Vec::leak(bytes))
}

/// The bytes of vertices, indices and textures that a pack puts on the graphics card.
fn on_card(bytes: &[u8]) -> Result<[usize; 3]> {
    if let Ok(view) = L3dView::parse(bytes) {
        let raw = |tag| view.chunk_entry(tag).map_or(0, |e| e.raw_len as usize);
        let clusters = view.clusters(&view.meta()?)?;
        let simpler: usize = clusters.iter().map(|c| c.1.simpler.len() * 4).sum();
        return Ok([raw(*b"VERT"), raw(*b"INDX") + simpler, raw(*b"TEXD")]);
    }
    let model = ModelAsset3d::decode_l3d(bytes)?;
    let parts = &model.submeshes;
    Ok([
        parts
            .iter()
            .map(|p| p.vertices.len() * size_of::<L3dVertexWords>())
            .sum(),
        parts.iter().map(|p| p.indices.len() * 4).sum(),
        // Every smaller copy together is a third of the full one.
        model.textures.iter().map(|t| t.rgba.len() * 4 / 3).sum(),
    ])
}

fn save(path: &Path, size: [u32; 2], pixels: &[u8]) -> Result<()> {
    let mut encoder = png::Encoder::new(std::fs::File::create(path)?, size[0], size[1]);
    encoder.set_color(png::ColorType::Rgba);
    encoder.write_header()?.write_image_data(pixels)?;
    Ok(())
}

/// The model in a `.glb` or a packed file, without some groups of its parts.
fn read(path: &Path, leave_out: &std::ops::RangeInclusive<u8>) -> Result<ModelAsset3d> {
    let bytes = std::fs::read(path)?;
    let mut model = match path.extension().is_some_and(|e| e == "l3d") {
        true => ModelAsset3d::decode_l3d(&bytes)?,
        false => ModelAsset3d::from_glb_bytes(&bytes)?.0,
    };
    model.submeshes.retain(|s| !leave_out.contains(&s.group));
    model.sim.submesh_groups = model.submeshes.iter().map(|s| s.group).collect();
    Ok(model)
}

struct Options {
    models: Vec<PathBuf>,
    size: [u32; 2],
    frames: usize,
    packs: Vec<bool>,
    pictures: Option<PathBuf>,
    fresh: bool,
    leave_out: std::ops::RangeInclusive<u8>,
}

fn options() -> Result<Options> {
    let mut out = Options {
        models: Vec::new(),
        size: [1920, 1080],
        frames: 120,
        packs: vec![false, true],
        pictures: None,
        fresh: false,
        leave_out: std::ops::RangeInclusive::new(1, 0),
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().with_context(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--size" => {
                let text = value()?;
                let (w, h) = text.split_once('x').context("--size is like 1920x1080")?;
                out.size = [w.parse()?, h.parse()?];
            }
            "--leave-out" => {
                let text = value()?;
                let (from, to) = text.split_once('-').context("--leave-out is like 6-18")?;
                out.leave_out = from.parse()?..=to.parse()?;
            }
            "--frames" => out.frames = value()?.parse()?,
            "--pack" => out.packs = vec![value()? == "levels"],
            "--pictures" => out.pictures = Some(value()?.into()),
            "--fresh" => out.fresh = true,
            _ => out.models.push(arg.into()),
        }
    }
    Ok(out)
}

fn main() -> Result<()> {
    let options = options()?;
    type Make = Box<dyn Fn() -> Result<ModelAsset3d>>;
    let mut bodies: Vec<(String, Make)> = Vec::new();
    for path in &options.models {
        let path = path.clone();
        let long: Vec<_> = path
            .iter()
            .rev()
            .take(3)
            .map(|p| p.to_string_lossy())
            .collect();
        let name = long
            .iter()
            .rev()
            .map(|p| p.replace(['/', '.', ' '], "-"))
            .collect::<Vec<_>>();
        let leave_out = options.leave_out.clone();
        let read = move || read(&path, &leave_out);
        bodies.push((name.join("-"), Box::new(read)));
    }
    if bodies.is_empty() {
        for triangles in [150_000, 300_000] {
            bodies.push((
                format!("made-{triangles}"),
                Box::new(move || Ok(body::body(triangles))),
            ));
        }
    }
    let gpu = Gpu::new_headless_timed()?;
    let [w, h] = options.size;
    println!(
        "{}, {w} by {h}, {PLAYERS} players, {} frames a row\n",
        gpu.adapter_summary(),
        options.frames
    );
    let bowl = scene::id(packed("stands", true, options.fresh, || {
        Ok(scene::stands())
    })?);
    let mut rows = Vec::new();
    for (name, make) in &bodies {
        for &levels in &options.packs {
            let kind = if levels { "levels" } else { "full" };
            let bytes = packed(name, levels, options.fresh, make)?;
            let [v, i, t] = on_card(bytes)?.map(|b| b as f64 / 1_048_576.0);
            println!(
                "{name}, {kind}: {v:.1} MiB of vertices, {i:.1} of indices, {t:.1} of textures on the graphics card"
            );
            let player = Player::new(bytes)?;
            for (view, title) in VIEWS.iter().enumerate() {
                let scene = |frame| scene::scene(&player, bowl, view, frame);
                if let Some(dir) = &options.pictures {
                    std::fs::create_dir_all(dir)?;
                    for (pass, what) in [
                        (CapturePass3d::Color, "color"),
                        (CapturePass3d::DetailLevels, "levels"),
                    ] {
                        let list = scene(12);
                        let shot = Capturer::new()?.capture_pass_3d(
                            &list,
                            &DrawList::default(),
                            options.size,
                            pass,
                        )?;
                        save(
                            &dir.join(format!("{name}-{kind}-{view}-{what}.png")),
                            options.size,
                            &shot.pixels,
                        )?;
                    }
                }
                if options.frames > 0 {
                    rows.push((
                        format!("{name}, {kind}, {title}"),
                        measure(&gpu, options.size, options.frames, &scene),
                    ));
                }
            }
        }
    }
    println!(
        "\n| scene | draws | triangles | shadow draws | shadow triangles | processor ms | (95%) | graphics ms | (95%) | frame ms | (95%) |"
    );
    println!("|---|---|---|---|---|---|---|---|---|---|---|");
    for (name, cost) in &rows {
        let s = &cost.stats;
        let counts = format!(
            "{} | {} | {} | {}",
            s.draws, s.triangles, s.shadow_draws, s.shadow_triangles
        );
        let times = [cost.cpu, cost.gpu, cost.frame].map(|[a, b]| format!("{a:.2} | {b:.2}"));
        println!("| {name} | {counts} | {} |", times.join(" | "));
    }
    Ok(())
}
