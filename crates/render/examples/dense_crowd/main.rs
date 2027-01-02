//! Draws 22 dense characters running in a stadium, without a window.
//!
//! It needs `--features d3` and does not compile without it. The pictures are in `target/dense-crowd`.

mod body;
mod scene;

use anyhow::Result;
use assets3d::{L3dVertexWords, L3dView, ModelAsset3d};
use devtools::models3d::prepare_model_for_pack;
use devtools::models3d_cook::{ModelPackOptions, cook_model_to_l3d2};
use game::DrawList;
use render::capture::Capturer;
use render::d3::CapturePass3d;
use scene::{Player, VIEWS};
use std::path::Path;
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

fn main() -> Result<()> {
    let size = [1920, 1080];
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/dense-crowd");
    let stands = scene::id(packed("stands", true, true, || Ok(scene::stands()))?);
    for triangles in [150_000, 300_000] {
        let name = format!("made-{triangles}");
        let bytes = packed(&name, true, true, || Ok(body::body(triangles)))?;
        let [v, i, t] = on_card(bytes)?.map(|b| b as f64 / 1_048_576.0);
        println!(
            "{name}: {v:.1} MiB of vertices, {i:.1} of indices, {t:.1} of textures on the graphics card"
        );
        let player = Player::new(bytes)?;
        for view in 0..VIEWS.len() {
            let list = scene::scene(&player, stands, view, 12);
            let pass = CapturePass3d::Color;
            let shot = Capturer::new()?.capture_pass_3d(&list, &DrawList::default(), size, pass)?;
            save(&dir.join(format!("{name}-{view}.png")), size, &shot.pixels)?;
        }
    }
    Ok(())
}
