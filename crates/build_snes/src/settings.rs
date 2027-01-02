//! `[package.metadata.linterna]` settings for Super NES / Super Famicom `.sfc` cartridge releases.

use anyhow::{Context, Result, bail, ensure};
use builders::GameInfo;
use serde_json::Value;

/// Super NES / Super Famicom destination television standard and region header code (`$00:FFD9`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Region {
    /// Super Famicom Japan (NTSC 60 Hz, country code `$00`).
    Japan,
    /// Super NES North America (NTSC 60 Hz, country code `$01`).
    #[default]
    NorthAmerica,
    /// Super NES Europe / PAL (country code `$02`).
    Europe,
}

impl Region {
    /// SNES internal header country byte at `$00:FFD9` (`0x7FD9` in LoROM).
    pub const fn country_code(self) -> u8 {
        match self {
            Region::Japan => 0x00,
            Region::NorthAmerica => 0x01,
            Region::Europe => 0x02,
        }
    }
}

/// Validated Super NES release settings for one game crate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// 1..=21 uppercase printable ASCII title stored at `$00:FFC0..$00:FFD4`.
    pub title: String,
    /// Target console region (`snes_region`).
    pub region: Region,
    /// Rust path inside the game crate to the `Game` type (`snes_game`, default `game.name()`).
    pub game_type: String,
    /// Optional Cargo features enabled alongside `--no-default-features` (`snes_features`).
    pub features: Vec<String>,
    /// Rust path inside the game crate to a function that returns its `SoundTable` (`snes_sounds`, default none).
    pub sounds: Option<String>,
    /// How many bytes of memory the game has (`snes_memory`, 64 or 120 KiB). A game in 64 KiB is much faster.
    pub memory: u32,
}

impl Settings {
    /// Reads and validates `[package.metadata.linterna]` keys (`snes_title`, `snes_region`, `snes_game`,
    /// `snes_features`, `snes_sounds`, `snes_memory`).
    pub fn of(game: &GameInfo) -> Result<Settings> {
        let title = match single_line(game, "snes_title")? {
            Some(raw) => {
                ensure!(
                    raw.len() <= 21 && raw.bytes().all(|b| (0x20..=0x7E).contains(&b)),
                    "snes_title must be 1 to 21 printable ASCII characters, not {raw:?}"
                );
                raw.to_ascii_uppercase()
            }
            None => {
                let mut upper = game.display_name.to_ascii_uppercase();
                upper.retain(|c| (' '..='~').contains(&c));
                upper.truncate(21);
                if upper.trim().is_empty() {
                    String::from("LINTERNA GAME")
                } else {
                    upper
                }
            }
        };

        let region = match single_line(game, "snes_region")? {
            None => Region::NorthAmerica,
            Some(r) => match r.to_ascii_lowercase().as_str() {
                "ntsc" | "usa" | "na" | "us" => Region::NorthAmerica,
                "jp" | "japan" | "sfc" => Region::Japan,
                "pal" | "eur" | "europe" => Region::Europe,
                _ => bail!("snes_region must be \"ntsc\", \"jp\" or \"pal\", not {r:?}"),
            },
        };

        let rust_path = |key: &str, kind: &str, example: &str| -> Result<Option<String>> {
            let path = single_line(game, key)?;
            if let Some(path) = path.as_ref().filter(|path| !valid_rust_path(path)) {
                bail!(
                    "{key} must be a Rust {kind} path inside {}, such as {example}, not {path:?}",
                    game.package
                );
            }
            Ok(path)
        };
        let game_type = rust_path("snes_game", "type", &game.name())?.unwrap_or(game.name());
        let sounds = rust_path("snes_sounds", "function", "sounds")?;
        let memory = match game.setting("snes_memory") {
            None => 64,
            Some(value) => match value.as_u64() {
                Some(kib @ (64 | 120)) => kib as u32,
                _ => bail!("snes_memory must be 64 or 120 (KiB), not {value}"),
            },
        };

        let features = parse_features(game)?;

        Ok(Settings {
            title,
            region,
            game_type,
            features,
            sounds,
            memory: memory * 1024,
        })
    }

    /// 21-byte space-padded uppercase ASCII cartridge title for `$00:FFC0..$00:FFD4`.
    pub fn title_bytes(&self) -> [u8; 21] {
        let mut out = [b' '; 21];
        let bytes = self.title.as_bytes();
        let n = bytes.len().min(21);
        out[..n].copy_from_slice(&bytes[..n]);
        out
    }

    /// 4-character alphanumeric game code for the extended LoROM header (`$00:FFB2..$00:FFB5`).
    pub fn game_code(&self) -> [u8; 4] {
        let mut out = *b"SNES";
        let mut idx = 0;
        for b in self.title.bytes() {
            if b.is_ascii_uppercase() || b.is_ascii_digit() {
                out[idx] = b;
                idx += 1;
                if idx == 4 {
                    break;
                }
            }
        }
        out
    }
}

fn single_line(game: &GameInfo, key: &str) -> Result<Option<String>> {
    let Some(value) = game.setting(key) else {
        return Ok(None);
    };
    let text = value
        .as_str()
        .map(str::trim)
        .filter(|t| !t.is_empty() && !t.contains(['\n', '\r']))
        .with_context(|| format!("{key} must be one non-empty line of text, not {value}"))?;
    Ok(Some(text.to_string()))
}

fn valid_rust_path(path: &str) -> bool {
    !path.is_empty()
        && path.split("::").all(|seg| {
            seg.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                && seg.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
}

fn parse_features(game: &GameInfo) -> Result<Vec<String>> {
    let Some(value) = game.setting("snes_features") else {
        return Ok(Vec::new());
    };
    let odd = |c: char| !(c.is_ascii_alphanumeric() || "_-+.".contains(c));
    let parsed = value.as_array().and_then(|arr| {
        arr.iter()
            .map(|v: &Value| {
                let s = v.as_str().filter(|s| !s.is_empty() && !s.contains(odd))?;
                Some(s.to_string())
            })
            .collect::<Option<Vec<_>>>()
    });
    parsed.with_context(|| format!("snes_features must be a list of feature names, not {value}"))
}
