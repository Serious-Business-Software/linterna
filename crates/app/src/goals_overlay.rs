//! Heat maps drawn over a capture (design by goals, rule 18's `over_capture`): the base config captured headlessly at
//! tick 0, with each cell that saw an event painted in the heat map's colour where the game's view puts it.

use crate::Catalog;
use crate::game_cmd::{DEFAULT_SIZE, capture_image};
use anyhow::{Context, bail};
use fixed::world::CHUNK_SHIFT;
use game::session::Session;
use game::{Game, View};
use goals::heat::{HeatMap, ramp};
use goals::{ResolvedFile, game_seed};
use render::draw_list::camera_for_view;
use render::readback::RgbaImage;
use runtime::config::SNAPSHOT_EVERY;
use serde_json::Value;
use std::io::Write;
use std::path::Path;

/// Game `G` with `config` and `seed` at tick 0, captured at `size` (the game's own size for `DEFAULT_SIZE`), and
/// its view.
pub(crate) fn still<G: Game>(
    config: Value,
    seed: u32,
    size: [u32; 2],
) -> anyhow::Result<(RgbaImage, View)> {
    let session =
        Session::<G>::from_json(config, seed, SNAPSHOT_EVERY).context("opening the base config")?;
    let size = match size {
        DEFAULT_SIZE => runtime::screenshot::size_for(G::SCREEN),
        size => size,
    };
    let image = capture_image(&session, size)?;
    Ok((image, G::view(session.state())))
}

fn units(decimal: &str) -> anyhow::Result<f64> {
    decimal
        .parse()
        .with_context(|| format!("{decimal:?} is not a decimal"))
}

/// Paints `heat` over `image`, a capture through `view`: every pixel whose world position falls in a cell that saw
/// an event takes that cell's colour (the ramp is opaque), so the capture shows through the empty cells.
pub fn composite(image: &mut RgbaImage, view: &View, heat: &HeatMap) -> anyhow::Result<()> {
    let (w, h) = (f64::from(image.width), f64::from(image.height));
    let camera = camera_for_view(view, (w / h) as f32);
    let [half_w, half_h] = camera.half_extent_units.map(f64::from);
    let [cx, cy] = [0, 1].map(|i| {
        let raw =
            (i64::from(view.center.chunk[i]) << CHUNK_SHIFT) + i64::from(view.center.local[i].0);
        raw as f64 / 65536.0
    });
    let (cell, ox, oy) = (
        units(&heat.cell)?,
        units(&heat.origin[0])?,
        units(&heat.origin[1])?,
    );
    for py in 0..image.height {
        for px in 0..image.width {
            let x = cx + ((f64::from(px) + 0.5) / w * 2.0 - 1.0) * half_w;
            let y = cy + (1.0 - (f64::from(py) + 0.5) / h * 2.0) * half_h;
            let (column, from_bottom) = (((x - ox) / cell).floor(), ((y - oy) / cell).floor());
            if column < 0.0 || from_bottom < 0.0 {
                continue;
            }
            let (column, from_bottom) = (column as u32, from_bottom as u32);
            if column >= heat.columns || from_bottom >= heat.rows {
                continue;
            }
            let row = heat.rows - 1 - from_bottom;
            let count = heat.counts[(row * heat.columns + column) as usize];
            if count > 0 {
                let at = ((py * image.width + px) * 4) as usize;
                image.pixels[at..at + 4].copy_from_slice(&ramp(count, heat.max));
            }
        }
    }
    Ok(())
}

/// `heat` over a capture of `file`'s base config at tick 0, with run 0's game seed, at `size`.
pub fn overlay(
    catalog: &Catalog,
    file: &ResolvedFile,
    heat: &HeatMap,
    size: [u32; 2],
) -> anyhow::Result<RgbaImage> {
    let config = file.file.config.clone().unwrap_or(Value::Null);
    let (mut image, view) =
        catalog.still(&file.file.game, config, game_seed(file.file.seed, 0), size)?;
    composite(&mut image, &view, heat)?;
    Ok(image)
}

/// Writes `heat-<name>-capture.png` beside each heat map in `folder` that asks for `over_capture`.
pub(crate) fn write_overlays(
    catalog: &Catalog,
    file: &ResolvedFile,
    folder: &Path,
    err: &mut dyn Write,
) -> anyhow::Result<()> {
    for spec in file.file.report.heat_maps.iter().filter(|s| s.over_capture) {
        let path = folder.join(format!("heat-{}.json", spec.name));
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("reading {}", path.display()))?;
        let heat: HeatMap = serde_json::from_str(&text)?;
        if heat.name != spec.name {
            bail!("{} holds heat map {:?}", path.display(), heat.name);
        }
        let out = folder.join(format!("heat-{}-capture.png", spec.name));
        overlay(catalog, file, &heat, DEFAULT_SIZE)?.write_png(&out)?;
        writeln!(
            err,
            "heat map {}: drawn over a capture in {}",
            spec.name,
            out.display()
        )?;
    }
    Ok(())
}
