//! `cargo xtask import-map` (shapes and maps contract, fixed rule 9): reads a GeoJSON or Overpass
//! file and its rules, and writes `shapes.base.json`, `tiles.base.json`, `points.json` and
//! `report.txt`. Parsing, building and rendering live in `world::import`; this is only file IO.

use std::path::PathBuf;

use anyhow::Context;
use clap::{Parser, ValueEnum};
use world::import::{GeoFormat, import_map, projection_args};

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum Format {
    Geojson,
    Overpass,
}

/// Bake a large GeoJSON or Overpass file into base shape and tile layers.
#[derive(Debug, Parser)]
#[command(name = "import-map")]
pub struct ImportMapArgs {
    #[arg(long, value_enum)]
    pub format: Format,
    /// The rules file (`world::import::GeoRules` as JSON).
    #[arg(long)]
    pub rules: PathBuf,
    /// The Local projection's origin, `<lat>,<lon>` in degrees.
    #[arg(
        long,
        allow_hyphen_values = true,
        conflicts_with = "planar",
        required_unless_present = "planar"
    )]
    pub origin: Option<String>,
    /// The Planar projection's origin, `<north>,<east>` in meters.
    #[arg(long, allow_hyphen_values = true)]
    pub planar: Option<String>,
    /// World units per meter (default 1).
    #[arg(long)]
    pub units_per_meter: Option<String>,
    /// Where the origin lands, `<x>,<y>` in world units (default 0,0).
    #[arg(long, allow_hyphen_values = true)]
    pub world_origin: Option<String>,
    #[arg(long = "in")]
    pub input: PathBuf,
    #[arg(long)]
    pub out: PathBuf,
}

/// Runs the import and writes its four files into `--out`.
pub fn run(args: &ImportMapArgs) -> anyhow::Result<()> {
    let read = |path: &PathBuf| {
        std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))
    };
    let projection = projection_args(
        args.origin.as_deref(),
        args.planar.as_deref(),
        args.units_per_meter.as_deref(),
        args.world_origin.as_deref(),
    )?;
    let format = match args.format {
        Format::Geojson => GeoFormat::GeoJson,
        Format::Overpass => GeoFormat::Overpass,
    };
    let files = import_map(
        format,
        &read(&args.input)?,
        &read(&args.rules)?,
        &projection,
    )?;
    std::fs::create_dir_all(&args.out)
        .with_context(|| format!("creating {}", args.out.display()))?;
    for (name, text) in [
        ("shapes.base.json", &files.shapes),
        ("tiles.base.json", &files.tiles),
        ("points.json", &files.points),
        ("report.txt", &files.report),
    ] {
        let path = args.out.join(name);
        std::fs::write(&path, text).with_context(|| format!("writing {}", path.display()))?;
    }
    print!("{}", files.report);
    Ok(())
}
