//! Metric and heat-map extraction during a run (rule 10), and one run's `RunRecord` (rule 11).

use crate::bot::Bot;
use crate::error::GoalsError;
use crate::file::{EventMatch, Field, MetricSpec};
use crate::record::RunRecord;
use crate::resolve::ResolvedFile;
use crate::run::{Stop, event_matches, play_session, state_json};
use fixed::CHUNK_SHIFT;
use game::replay::GameReplay;
use game::session::Session;
use game::{Event, Game};
use serde_json::Value;
use std::collections::BTreeMap;

/// The most heat-map positions a record keeps: the first ones, in event order, so the result stays deterministic.
/// A long run full of matching events would otherwise hold one position per event and map.
pub const MAX_POSITIONS: usize = 4096;

/// The position stored for a heat-map event that had neither an emitted position nor a readable pointer: such
/// events are counted and not mapped. No real position folds to it (a world position is below 2^58 in size).
pub const UNMAPPED: [i64; 2] = [i64::MIN, i64::MIN];

/// How a category's number reads in a report: its name in `names`, else `other:<n>`.
pub fn category_name(names: &BTreeMap<String, i64>, n: i64) -> String {
    match names.iter().find(|(_, v)| **v == n) {
        Some((name, _)) => name.clone(),
        None => format!("other:{n}"),
    }
}

/// The raw Q16.16 position held at `pointer` in `state`: a `serde_pos` `WorldPos` (`{"chunk": [x, y], "local":
/// [x, y]}`, folded as `chunk << CHUNK_SHIFT` plus local) or an `[x, y]` integer pair in whole units (times 65536).
pub fn position_at(state: &Value, pointer: &str) -> Option<[i64; 2]> {
    let v = state.pointer(pointer)?;
    let coords = |v: &Value| -> Option<Vec<i64>> {
        let a = v.as_array().filter(|a| matches!(a.len(), 2 | 3))?;
        a.iter().map(|x| x.as_i64()).collect()
    };
    match v.as_object() {
        Some(o) => {
            let (chunk, local) = (coords(o.get("chunk")?)?, coords(o.get("local")?)?);
            if chunk.len() != local.len() {
                return None;
            }
            let fold = |i: usize| {
                let c = i64::from(i32::try_from(chunk[i]).ok()?);
                let l = i64::from(i32::try_from(local[i]).ok()?);
                Some((c << CHUNK_SHIFT) + l)
            };
            match chunk.len() {
                2 => Some([fold(0)?, fold(1)?]),
                3 => Some([fold(0)?, -fold(2)?]),
                _ => None,
            }
        }
        None => {
            let p = coords(v)?;
            let y_or_neg_z = if p.len() == 3 { -p[2] } else { p[1] };
            Some([p[0].checked_mul(65536)?, y_or_neg_z.checked_mul(65536)?])
        }
    }
}

/// One metric being extracted.
enum Metric {
    TimeTo(Stop, Option<i64>),
    Count(EventMatch, i64),
    Final(String),
    StoppedBy,
    Category(String, Field, Option<i64>),
    Progress(String),
}

/// Collects a run's metrics and positions, called after every step and once at the stop.
pub struct Extractor {
    metrics: Vec<Metric>,
    maps: Vec<(EventMatch, Option<String>)>,
    positions: Vec<(u16, [i64; 2])>,
    every: u32,
}

impl Extractor {
    /// An extractor for the file's metrics (in key order) and heat maps (in file order).
    pub fn new(file: &ResolvedFile) -> Result<Extractor, GoalsError> {
        let mut metrics = Vec::new();
        for spec in file.file.metrics.values() {
            metrics.push(match spec {
                MetricSpec::TimeTo(stop) => Metric::TimeTo(Stop::new(stop)?, None),
                MetricSpec::Count(m) => Metric::Count(m.clone(), 0),
                MetricSpec::Final(p) => Metric::Final(p.clone()),
                MetricSpec::StoppedBy => Metric::StoppedBy,
                MetricSpec::Category { event, field, .. } => {
                    Metric::Category(event.clone(), *field, None)
                }
                MetricSpec::Progress(p) => Metric::Progress(p.clone()),
            });
        }
        let maps = file.file.report.heat_maps.iter();
        Ok(Extractor {
            metrics,
            maps: maps.map(|m| (m.event.clone(), m.pointer.clone())).collect(),
            positions: Vec::new(),
            every: file.file.run.check_every.max(1),
        })
    }

    /// Reads the tick just stepped: time-to stops not yet reached (conditions every `check_every` ticks, as rule 8
    /// checks them), counts, categories and heat-map positions. The state's JSON is made at most once, when needed.
    pub fn tick<G: Game>(&mut self, session: &Session<G>, run: u32) -> Result<(), GoalsError> {
        let tick = session.tick_index();
        let mut json: Option<Value> = None;
        let due = tick.is_multiple_of(self.every);
        for m in &mut self.metrics {
            match m {
                Metric::TimeTo(stop @ Stop::Condition(_), at @ None) if due => {
                    let state = cached(&mut json, session, run)?;
                    if stop.matches(session, Some(state), run)? {
                        *at = Some(i64::from(tick));
                    }
                }
                Metric::TimeTo(stop, at @ None) if stop.matches(session, None, run)? => {
                    *at = Some(i64::from(tick));
                }
                Metric::Count(m, n) => {
                    *n += session
                        .events()
                        .iter()
                        .filter(|e| event_matches(m, e))
                        .count() as i64;
                }
                Metric::Category(kind, field, last) => {
                    let mut matching = session.events().iter().filter(|e| e.kind == kind);
                    if let Some(e) = matching.next_back() {
                        *last = Some(category_value(e, *field));
                    }
                }
                _ => {}
            }
        }
        for (i, e) in session.events().iter().enumerate() {
            for (map, (m, pointer)) in self.maps.iter().enumerate() {
                if !event_matches(m, e) {
                    continue;
                }
                let emitted = session
                    .event_positions()
                    .get(&i)
                    .map(|p| {
                        let fold = |k: usize| {
                            (i64::from(p.0.chunk[k]) << CHUNK_SHIFT) + i64::from(p.0.local[k].raw())
                        };
                        [fold(0), fold(1)]
                    })
                    .or_else(|| {
                        session.event_positions_3d().get(&i).map(|p| {
                            let (pos2, _) = p.0.ground_2d();
                            let fold = |k: usize| {
                                (i64::from(pos2.chunk[k]) << CHUNK_SHIFT)
                                    + i64::from(pos2.local[k].raw())
                            };
                            [fold(0), fold(1)]
                        })
                    });
                let at = match (emitted, pointer) {
                    (Some(at), _) => Some(at),
                    (None, Some(p)) => position_at(cached(&mut json, session, run)?, p),
                    (None, None) => None,
                };
                if self.positions.len() < MAX_POSITIONS {
                    self.positions.push((map as u16, at.unwrap_or(UNMAPPED)));
                }
            }
        }
        Ok(())
    }

    /// The metrics in file order, the positions and the progress value, read at the stop.
    #[allow(clippy::type_complexity)]
    pub fn finish<G: Game>(
        self,
        session: &Session<G>,
        stopped_by: u16,
        run: u32,
    ) -> Result<(Vec<Option<i64>>, Vec<(u16, [i64; 2])>, Option<i64>), GoalsError> {
        let needs_state = self
            .metrics
            .iter()
            .any(|m| matches!(m, Metric::Final(_) | Metric::Progress(_)));
        let state = match needs_state {
            true => Some(state_json(session, run)?),
            false => None,
        };
        let read = |p: &str| {
            state
                .as_ref()
                .and_then(|s| s.pointer(p))
                .and_then(Value::as_i64)
        };
        let mut progress = None;
        let values = self
            .metrics
            .iter()
            .map(|m| match m {
                Metric::TimeTo(_, at) => *at,
                Metric::Count(_, n) => Some(*n),
                Metric::Final(p) => read(p),
                Metric::StoppedBy => Some(i64::from(stopped_by)),
                Metric::Category(_, _, last) => *last,
                Metric::Progress(p) => {
                    progress = read(p);
                    progress
                }
            })
            .collect();
        Ok((values, self.positions, progress))
    }
}

fn category_value(e: &Event, field: Field) -> i64 {
    match field {
        Field::Id => i64::from(e.id),
        Field::Value => i64::from(e.value),
    }
}

fn cached<'a, G: Game>(
    json: &'a mut Option<Value>,
    session: &Session<G>,
    run: u32,
) -> Result<&'a Value, GoalsError> {
    if json.is_none() {
        *json = Some(state_json(session, run)?);
    }
    Ok(json.as_ref().expect("just set"))
}

/// Plays one run (rule 8) and returns its record (rule 11), with its replay when `recorded` (rule 19).
pub fn record_run<G: Game, B: Bot<G>>(
    file: &ResolvedFile,
    config: &Value,
    candidate: u32,
    profile: u16,
    run: u32,
    recorded: bool,
) -> Result<(RunRecord, Option<GameReplay>), GoalsError> {
    let mut extractor = Extractor::new(file)?;
    let (outcome, session) =
        play_session::<G, B>(file, config, profile, run, recorded, &mut |s, _| {
            extractor.tick(s, run)
        })?;
    let (metrics, positions, progress) = extractor.finish(&session, outcome.stopped_by, run)?;
    let record = RunRecord {
        candidate,
        profile,
        run,
        game_seed: outcome.game_seed,
        bot_seeds: outcome.bot_seeds,
        stopped_by: outcome.stopped_by,
        ticks: outcome.ticks,
        final_hash: outcome.final_hash,
        metrics,
        positions,
        progress,
    };
    Ok((record, outcome.replay))
}
