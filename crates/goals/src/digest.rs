//! An evaluation's digest (rule 20): its records, field by field, through the engine's `StateHasher`.

use crate::error::GoalsError;
use crate::record::RunRecord;
use fixed::StateHash;
use game::StateHasher;

/// The digest of `records` in order. Each record is written field by field in declaration order: `u32` and `u16`
/// with `write_u32`; an `i64` as its low then high 32 bits; a `StateHash` as `a` then `b`; an `Option` as 0, or 1
/// then the value; a `Vec` as its length then its items; an array or tuple element by element. A `Vec` longer than
/// `u32::MAX` is refused.
pub fn digest(records: &[RunRecord]) -> Result<StateHash, GoalsError> {
    let mut h = StateHasher::new();
    for r in records {
        for v in [r.candidate, u32::from(r.profile), r.run, r.game_seed] {
            h.write_u32(v);
        }
        len(&mut h, r.bot_seeds.len())?;
        for s in &r.bot_seeds {
            h.write_u32(*s);
        }
        for v in [
            u32::from(r.stopped_by),
            r.ticks,
            r.final_hash.a,
            r.final_hash.b,
        ] {
            h.write_u32(v);
        }
        len(&mut h, r.metrics.len())?;
        for m in &r.metrics {
            option(&mut h, *m);
        }
        len(&mut h, r.positions.len())?;
        for (map, [x, y]) in &r.positions {
            h.write_u32(u32::from(*map));
            int(&mut h, *x);
            int(&mut h, *y);
        }
        option(&mut h, r.progress);
    }
    Ok(h.finish())
}

fn len(h: &mut StateHasher, n: usize) -> Result<(), GoalsError> {
    let n = u32::try_from(n)
        .map_err(|_| GoalsError::Other(format!("a record holds a list of {n} items, past u32")))?;
    h.write_u32(n);
    Ok(())
}

fn int(h: &mut StateHasher, v: i64) {
    h.write_u32(v as u32);
    h.write_u32((v >> 32) as u32);
}

fn option(h: &mut StateHasher, v: Option<i64>) {
    match v {
        None => h.write_u32(0),
        Some(v) => {
            h.write_u32(1);
            int(h, v);
        }
    }
}
