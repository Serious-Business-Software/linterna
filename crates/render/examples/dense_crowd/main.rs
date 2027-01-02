//! Packs dense bodies with a skeleton, without a window.
//!
//! It needs `--features d3` and does not compile without it.

mod body;

use anyhow::Result;
use assets3d::ModelAsset3d;
use devtools::models3d::prepare_model_for_pack;
use devtools::models3d_cook::{ModelPackOptions, cook_model_to_l3d2};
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

fn main() -> Result<()> {
    for triangles in [150_000, 300_000] {
        for levels in [false, true] {
            let name = format!("made-{triangles}");
            let bytes = packed(&name, levels, true, || Ok(body::body(triangles)))?;
            println!("{name}: {} bytes", bytes.len());
        }
    }
    Ok(())
}
