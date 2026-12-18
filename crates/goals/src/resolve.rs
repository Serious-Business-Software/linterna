//! Resolving a goals file (rules 1 and 2): defaults filled in, profiles and units converted, and every problem found
//! listed before any run.

use crate::error::GoalsError;
use crate::file::{GoalsFile, MetricSpec, Stat, StopSpec, Target, Unit};
use crate::goal_check;
use crate::profile::{ProfileRef, ProfileSpec};
use crate::skill::SkillProfile;
use game::query::Condition;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The most stops, metrics, profiles or heat maps a file may have: records store their numbers as `u16`.
pub const MAX_LIST: usize = 256;

/// A validated goals file with its defaults resolved; the report stores it and remote workers receive it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResolvedFile {
    /// The file as written, with `config` set to the base config actually used.
    pub file: GoalsFile,
    pub tick_rate: u32,
    /// `run.max_seconds` in ticks.
    pub max_ticks: u32,
    /// Every profile in key order (its index is its number).
    pub profiles: Vec<SkillProfile>,
    /// The profiles the goals name, by number, ascending: the ones an evaluation runs.
    pub run_profiles: Vec<u16>,
    /// The metric names in key order (a record's `metrics` order).
    pub metric_names: Vec<String>,
    /// The goals with profile and metric numbers and every number in internal units.
    pub goals: Vec<ResolvedGoal>,
}

/// A goal in internal units: ticks for time metrics, per-mille for rates.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResolvedGoal {
    pub name: String,
    pub profile: u16,
    pub metric: u16,
    pub stat: Stat,
    pub target: Target,
    pub unit: Unit,
    pub weight: u32,
}

/// Resolves `file` for a game at `tick_rate` whose default config is `default_config`. `game_check` adds the game's
/// own checks (its name, bots, pointers and `init`), given the file with its base config filled in. Every problem
/// found is returned, not only the first.
pub fn resolve(
    mut file: GoalsFile,
    tick_rate: u32,
    default_config: Value,
    game_check: &dyn Fn(&GoalsFile) -> Result<(), Vec<GoalsError>>,
) -> Result<ResolvedFile, Vec<GoalsError>> {
    let mut errors = Vec::new();
    let mut bad = |field: String, reason: &str| errors.push(GoalsError::invalid(field, reason));
    let config = file.config.take().unwrap_or(default_config);
    file.config = Some(config);
    if file.version != 1 {
        bad("version".into(), "must be 1");
    }
    if file.players.is_empty() {
        bad("players".into(), "at least one bot slot is needed");
    }
    for (i, slot) in file.players.iter().enumerate() {
        if slot.slot > 3 || file.players[..i].iter().any(|s| s.slot == slot.slot) {
            bad(
                format!("players[{i}].slot"),
                "must be 0 to 3 and not repeat",
            );
        }
        if slot.bot != file.players[0].bot {
            bad(
                format!("players[{i}].bot"),
                "every slot of one file names the same bot",
            );
        }
        if slot
            .profile
            .as_ref()
            .is_some_and(|p| !file.profiles.contains_key(p))
        {
            bad(
                format!("players[{i}].profile"),
                "names no profile in `profiles`",
            );
        }
    }
    let names = file.profiles.keys().map(|n| format!("profiles.{n}"));
    let names = names.chain(file.metrics.keys().map(|n| format!("metrics.{n}")));
    for field in names {
        if !plain_name(field.split_once('.').map_or("", |(_, n)| n)) {
            bad(field, PLAIN_NAME);
        }
    }
    let mut profiles = Vec::new();
    for (name, profile) in &file.profiles {
        match resolve_profile(name, profile) {
            Ok(p) => profiles.push(p),
            Err((field, reason)) => bad(format!("profiles.{name}{field}"), &reason),
        }
    }
    let lists = [
        ("run.stops", file.run.stops.len()),
        ("metrics", file.metrics.len()),
        ("profiles", file.profiles.len()),
        ("report.heat_maps", file.report.heat_maps.len()),
    ];
    for (field, len) in lists {
        if len > MAX_LIST {
            bad(field.into(), &format!("at most {MAX_LIST} entries"));
        }
    }
    if !(1..=7200).contains(&file.run.max_seconds) {
        bad("run.max_seconds".into(), "must be 1 to 7200");
    }
    if file.run.check_every == 0 {
        bad("run.check_every".into(), "must be at least 1");
    }
    for (i, stop) in file.run.stops.iter().enumerate() {
        if let Err(reason) = check_stop(stop) {
            bad(format!("run.stops[{i}]"), &reason);
        }
    }
    let progress = file
        .metrics
        .values()
        .filter(|m| matches!(m, MetricSpec::Progress(_)));
    if progress.count() > 1 {
        bad("metrics".into(), "at most one progress metric");
    }
    for (name, metric) in &file.metrics {
        let reason = match metric {
            MetricSpec::TimeTo(stop) => check_stop(stop).err(),
            MetricSpec::Final(p) | MetricSpec::Progress(p) => check_pointer(p).err(),
            MetricSpec::Category { names, .. } if names.is_empty() => {
                Some("names no category".into())
            }
            _ => None,
        };
        if let Some(reason) = reason {
            bad(format!("metrics.{name}"), &reason);
        }
    }
    let metric_names: Vec<String> = file.metrics.keys().cloned().collect();
    let goals = goal_check::resolve_goals(&file, &metric_names, tick_rate, &mut bad);
    let mut run_profiles: Vec<u16> = goals.iter().map(|g| g.profile).collect();
    run_profiles.sort_unstable();
    run_profiles.dedup();
    let config = file.config.as_ref().expect("filled in above");
    goal_check::check_tuning(&file, config, run_profiles.len() as u64, &mut bad);
    if errors.is_empty() {
        game_check(&file)?;
    } else if let Err(more) = game_check(&file) {
        errors.extend(more);
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    Ok(ResolvedFile {
        max_ticks: file.run.max_seconds * tick_rate,
        file,
        tick_rate,
        profiles,
        run_profiles,
        metric_names,
        goals,
    })
}

/// A profile reference as a full `SkillProfile` named `name`, or the field and reason it is refused.
/// What a name that becomes part of a file name must be (a profile in kept replays, a metric in curves, a heat map).
pub(crate) const PLAIN_NAME: &str =
    "must be 1 to 64 characters with no `/`, `\\` or control characters, not starting with `.`";

/// Whether a file named after `name` stays in its folder: 1 to 64 bytes, no path separator or control character,
/// and no leading `.` (so neither `.` nor `..`).
pub(crate) fn plain_name(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && !name.starts_with('.')
        && !name
            .chars()
            .any(|c| c == '/' || c == '\\' || c.is_control())
}

fn resolve_profile(name: &str, profile: &ProfileRef) -> Result<SkillProfile, (String, String)> {
    let spec = match profile {
        ProfileRef::Preset(preset) => ProfileSpec {
            preset: Some(preset.clone()),
            ..ProfileSpec::default()
        },
        ProfileRef::Custom(spec) => spec.clone(),
    };
    let base = match &spec.preset {
        Some(preset) => SkillProfile::preset(preset)
            .ok_or_else(|| (preset_field(profile), format!("no preset named {preset:?}")))?,
        None => {
            let complete = spec.reaction_ms.is_some()
                && spec.hesitation_ms.is_some()
                && spec.min_hold_ms.is_some()
                && spec.aim_error_deg.is_some()
                && spec.press_miss_per_mille.is_some()
                && spec.hands.is_some();
            if !complete {
                let reason = "without a preset, every field is needed".to_string();
                return Err((String::new(), reason));
            }
            SkillProfile::perfect()
        }
    };
    let p = SkillProfile {
        name: name.to_string(),
        reaction_ms: spec.reaction_ms.unwrap_or(base.reaction_ms),
        hesitation_ms: spec.hesitation_ms.unwrap_or(base.hesitation_ms),
        min_hold_ms: spec.min_hold_ms.unwrap_or(base.min_hold_ms),
        aim_error_deg: spec.aim_error_deg.unwrap_or(base.aim_error_deg),
        press_miss_per_mille: spec
            .press_miss_per_mille
            .unwrap_or(base.press_miss_per_mille),
        hands: spec.hands.unwrap_or(base.hands),
    };
    let limits = [
        (
            ".reaction_ms",
            p.reaction_ms[0] > p.reaction_ms[1] || p.reaction_ms[1] > 2000,
            "must be in order and at most 2000",
        ),
        (
            ".hesitation_ms",
            p.hesitation_ms > 5000,
            "must be at most 5000",
        ),
        (".min_hold_ms", p.min_hold_ms > 5000, "must be at most 5000"),
        (".aim_error_deg", p.aim_error_deg > 90, "must be at most 90"),
        (
            ".press_miss_per_mille",
            p.press_miss_per_mille > 1000,
            "must be at most 1000",
        ),
    ];
    match limits.into_iter().find(|(_, broken, _)| *broken) {
        Some((field, _, reason)) => Err((field.to_string(), reason.to_string())),
        None => Ok(p),
    }
}

/// The field a bad preset name is reported at: the profile itself for a bare name.
fn preset_field(profile: &ProfileRef) -> String {
    match profile {
        ProfileRef::Preset(_) => String::new(),
        ProfileRef::Custom(_) => ".preset".into(),
    }
}

/// A stop's condition must parse and pass `Condition::check`; an event needs a kind.
fn check_stop(stop: &StopSpec) -> Result<(), String> {
    match stop {
        StopSpec::Event(m) if m.kind.is_empty() => Err("an event stop needs a kind".into()),
        StopSpec::Condition(text) => Condition::parse(text)
            .and_then(|c| c.check())
            .map_err(|e| e.to_string()),
        _ => Ok(()),
    }
}

pub(crate) fn check_pointer(pointer: &str) -> Result<(), String> {
    match pointer.starts_with('/') {
        true => Ok(()),
        false => Err(format!(
            "{pointer:?} is not a JSON pointer starting with '/'"
        )),
    }
}
