//! `linterna rooms`: generate levels from room templates headlessly, sweep seeds and time them
//! (room generator contract, rule 30).

use anyhow::{Context, bail};
use clap::{Args, Subcommand};
use std::path::{Path, PathBuf};
use world::rooms::{Recipe, TemplateSet, generate, sweep};

/// The most seeds one `rooms sweep` covers.
pub const MAX_SWEEP_SEEDS: u32 = 1_000_000;

#[derive(Args, Debug)]
pub struct RoomsArgs {
    #[command(subcommand)]
    pub command: RoomsCommand,
}

#[derive(Args, Debug, Clone)]
pub struct RoomsInput {
    /// The folder of room templates (`*.tmj` and `*.tmj.json`).
    #[arg(long)]
    pub templates: PathBuf,
    /// The recipe JSON file.
    #[arg(long)]
    pub recipe: PathBuf,
}

#[derive(Subcommand, Debug)]
pub enum RoomsCommand {
    /// Generate one level and print its JSON summary; exits 1 with the error when there is none.
    Generate {
        #[command(flatten)]
        input: RoomsInput,
        #[arg(long)]
        seed: u32,
        /// Write a preview picture here.
        #[arg(long)]
        png: Option<PathBuf>,
        /// Pixels per tile in the preview.
        #[arg(long, default_value_t = 4)]
        scale: u32,
        /// Write the summary here instead of printing it.
        #[arg(long)]
        json: Option<PathBuf>,
    },
    /// Generate every seed in `a..b` and print a report of successes, failures and statistics.
    Sweep {
        #[command(flatten)]
        input: RoomsInput,
        /// Seeds as `a..b` (b excluded).
        #[arg(long, value_parser = parse_seeds)]
        seeds: std::ops::Range<u32>,
        /// Write the report here instead of printing it.
        #[arg(long)]
        json: Option<PathBuf>,
    },
    /// Time generation per seed and print the figures.
    Bench {
        #[command(flatten)]
        input: RoomsInput,
        /// Seeds as `a..b` (b excluded).
        #[arg(long, value_parser = parse_seeds, default_value = "0..200")]
        seeds: std::ops::Range<u32>,
    },
}

/// Parses `a..b`.
pub fn parse_seeds(text: &str) -> Result<std::ops::Range<u32>, String> {
    let (a, b) = text
        .split_once("..")
        .ok_or_else(|| format!("{text:?} is not a..b"))?;
    let a: u32 = a.parse().map_err(|e| format!("{a:?}: {e}"))?;
    let b: u32 = b.parse().map_err(|e| format!("{b:?}: {e}"))?;
    if b < a {
        return Err(format!("{text:?} ends before it starts"));
    }
    Ok(a..b)
}

fn load(input: &RoomsInput) -> anyhow::Result<(TemplateSet, Recipe)> {
    let templates = TemplateSet::load_dir(&input.templates)?;
    let json = std::fs::read_to_string(&input.recipe)
        .with_context(|| format!("reading {}", input.recipe.display()))?;
    Ok((templates, Recipe::from_json(&json)?))
}

fn emit(value: &serde_json::Value, path: Option<&Path>) -> anyhow::Result<()> {
    let text = serde_json::to_string_pretty(value)?;
    match path {
        Some(path) => {
            std::fs::write(path, text + "\n").with_context(|| format!("writing {}", path.display()))
        }
        None => {
            println!("{text}");
            Ok(())
        }
    }
}

pub fn run(args: RoomsArgs) -> anyhow::Result<()> {
    match args.command {
        RoomsCommand::Generate {
            input,
            seed,
            png,
            scale,
            json,
        } => {
            let (templates, recipe) = load(&input)?;
            let level = generate(&templates, &recipe, seed)?;
            if let Some(path) = png {
                let ([width, height], pixels) = level.preview_rgba(&templates, scale);
                render::readback::RgbaImage {
                    width,
                    height,
                    pixels,
                }
                .write_png(&path)?;
            }
            emit(&level.summary(), json.as_deref())
        }
        RoomsCommand::Sweep { input, seeds, json } => {
            if seeds.len() > MAX_SWEEP_SEEDS as usize {
                bail!("at most {MAX_SWEEP_SEEDS} seeds per sweep");
            }
            let (templates, recipe) = load(&input)?;
            emit(
                &sweep(&templates, &recipe, seeds).summary(),
                json.as_deref(),
            )
        }
        RoomsCommand::Bench { input, seeds } => {
            let (templates, recipe) = load(&input)?;
            let (mut micros, mut attempts, mut rooms, mut failed) = (Vec::new(), 0u64, 0u64, 0u32);
            for seed in seeds.clone() {
                let start = web_time::Instant::now();
                let result = generate(&templates, &recipe, seed);
                micros.push(start.elapsed().as_micros() as u64);
                match result {
                    Ok(level) => {
                        attempts += u64::from(level.stats.attempts);
                        rooms += u64::from(level.stats.rooms);
                    }
                    Err(_) => failed += 1,
                }
            }
            micros.sort_unstable();
            let at = |q: usize| {
                micros
                    .get((micros.len().saturating_sub(1)) * q / 100)
                    .copied()
                    .unwrap_or(0)
            };
            let report = serde_json::json!({
                "attempts": attempts, "failed": failed, "max_us": at(100), "median_us": at(50),
                "min_us": at(0), "p95_us": at(95), "rooms": rooms, "seeds": seeds.len(),
            });
            emit(&report, None)
        }
    }
}
