//! `[package.metadata.linterna]` settings for a Mattel Intellivision cartridge release.

use anyhow::{Context, Result, bail, ensure};
use builders::GameInfo;

/// Validated Intellivision metadata for one game crate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// Uppercase printable ASCII title shown in the `$5000` Mattel EXEC header (`1..=40` chars).
    pub title: String,
    /// Copyright year stored in the EXEC header (`1978..=2155`, encoded as `year - 1900`).
    pub year: u16,
    /// Rust path to the `Game` implementation inside the game crate (e.g. `AstroDisc` or `play::StarDisc`).
    pub game_type: String,
    /// Extra cargo features enabled alongside `--no-default-features` when compiling for Intellivision.
    pub features: Vec<String>,
}

impl Settings {
    pub fn of(game: &GameInfo) -> Result<Settings> {
        let title = match game.setting("intellivision_title") {
            None => game.display_name.to_ascii_uppercase(),
            Some(val) => {
                let s = val
                    .as_str()
                    .map(str::trim)
                    .filter(|s| !s.is_empty() && !s.contains(['\n', '\r']))
                    .with_context(|| {
                        format!("intellivision_title must be one non-empty line of ASCII text, not {val}")
                    })?;
                ensure!(
                    s.len() <= 40 && s.bytes().all(|b| b.is_ascii_graphic() || b == b' '),
                    "intellivision_title must be 1..=40 printable ASCII characters, not {s:?}"
                );
                s.to_ascii_uppercase()
            }
        };

        let year = match game.setting("intellivision_year") {
            None => 2026,
            Some(val) => {
                let y = val.as_u64().with_context(|| {
                    format!("intellivision_year must be an integer year (1978..=2155), not {val}")
                })?;
                if !(1978..=2155).contains(&y) {
                    bail!("intellivision_year must be between 1978 and 2155, not {y}");
                }
                y as u16
            }
        };

        let game_type = match game.setting("intellivision_game") {
            None => game.name(),
            Some(val) => {
                let s = val
                    .as_str()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .with_context(|| {
                        format!("intellivision_game must be a Rust type path, not {val}")
                    })?;
                ensure!(
                    s.split("::").all(valid_ident),
                    "intellivision_game must be a valid Rust path such as {}, not {s:?}",
                    game.name()
                );
                s.to_string()
            }
        };

        let features = parse_features(game)?;

        Ok(Settings {
            title,
            year,
            game_type,
            features,
        })
    }
}

fn valid_ident(seg: &str) -> bool {
    seg.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && seg.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn parse_features(game: &GameInfo) -> Result<Vec<String>> {
    let Some(val) = game.setting("intellivision_features") else {
        return Ok(Vec::new());
    };
    let bad_char = |c: char| !(c.is_ascii_alphanumeric() || "_-+.".contains(c));
    let parsed = val.as_array().and_then(|arr| {
        arr.iter()
            .map(|item| {
                let s = item
                    .as_str()
                    .filter(|s| !s.is_empty() && !s.contains(bad_char))?;
                Some(s.to_string())
            })
            .collect::<Option<Vec<String>>>()
    });
    parsed.with_context(|| {
        format!("intellivision_features must be a list of feature names, not {val}")
    })
}
