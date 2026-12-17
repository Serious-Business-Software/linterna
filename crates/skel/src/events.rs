//! Frame events (rule 16): which tick each event key, `skel.loop` and `skel.complete` belongs to, from the ticks an
//! entry owned in one `update`, and their sort order.

use crate::anim::Timeline;
use crate::data::{EventValues, SkeletonData};
use crate::ids::EventId;
use crate::skeleton::FiredEvent;
use crate::state::{Entry, Span};

/// The event an entry fires when it reaches its duration; its value is the track index.
pub const COMPLETE: &str = "skel.complete";
/// The event a looping entry fires each time it wraps; its value is the track index.
pub const LOOP: &str = "skel.loop";

/// The first tick whose elapsed time reaches `abs` microseconds (the start for speed 0, where only 0 is reached).
fn tick_of(entry: &Entry, abs: u64, tick_rate: u32) -> u32 {
    let speed = u128::from(entry.speed.raw().max(0) as u32);
    if speed == 0 {
        return entry.start;
    }
    let need = u128::from(abs) * 65536 * u128::from(tick_rate.max(1));
    let ticks = need.div_ceil(1_000_000 * speed);
    u32::try_from(u128::from(entry.start) + ticks).unwrap_or(u32::MAX)
}

/// `ceil(a / b)` for `a >= 0` and `b > 0`.
fn up(a: i128, b: i128) -> i128 {
    (a + b - 1) / b
}

/// `(tick, track, entry start, entry order, absolute time, loop index, kind, key order)`, then the event.
type Sorted = ((u32, usize, u32, usize, u64, u64, u8, usize), FiredEvent);

/// Every event `span`'s entry owns, unsorted: those whose absolute time `abs` has `lo < abs <= hi`, where `hi` is
/// the elapsed time at `to` and `lo` the elapsed time at `from - 1` (or below 0 when `from` is the start).
fn span_events(data: &'static SkeletonData, tick_rate: u32, span: &Span, out: &mut Vec<Sorted>) {
    let e = &span.entry;
    let Some(anim) = data.animations.get(e.animation.index()) else {
        return;
    };
    let d = u64::from(anim.duration_us);
    let lo = if span.from <= e.start {
        -1
    } else {
        i128::from(e.elapsed_us(span.from - 1, tick_rate))
    };
    let hi = i128::from(e.elapsed_us(span.to, tick_rate));
    let wraps = e.looping && d > 0;
    let mut push = |abs: u64, lap: u64, kind: u8, key: usize, fired: FiredEvent| {
        let tick = tick_of(e, abs, tick_rate);
        let order = (tick, span.track, e.start, span.order, abs, lap, kind, key);
        out.push((order, FiredEvent { tick, ..fired }));
    };
    let fired = |name: &'static str, event, time_us, values| FiredEvent {
        name,
        event,
        track: span.track as u8,
        tick: 0,
        time_us,
        values,
    };
    let keys = anim.timelines.iter().filter_map(|t| match t {
        Timeline::Event { keys } => Some(keys),
        _ => None,
    });
    for (key, (k, ev, values)) in keys.flatten().enumerate() {
        let Some(def) = data.events.get(usize::from(*ev)) else {
            continue;
        };
        let id = EventId::new(usize::from(*ev), data);
        let (k, step) = (i128::from(*k), if wraps { i128::from(d) } else { 0 });
        let laps = if wraps {
            up((lo + 1 - k).max(0), step)..=(hi - k).div_euclid(step)
        } else {
            0..=i128::from(lo < k && k <= hi) - 1
        };
        for lap in laps {
            let abs = (lap * step + k) as u64;
            let event = fired(def.name.as_str(), Some(id), k as u32, values.clone());
            push(abs, lap as u64, 0, key, event);
        }
    }
    let int = |track: usize| EventValues {
        int: track as i32,
        string: None,
    };
    if wraps {
        let step = i128::from(d);
        for lap in up((lo + 1).max(step), step)..=hi.div_euclid(step) {
            let event = fired(LOOP, None, 0, int(span.track));
            push((lap * step) as u64, lap as u64 - 1, 1, 0, event);
        }
    } else if !e.looping && e.speed.raw() > 0 && lo < i128::from(d) && i128::from(d) <= hi {
        push(d, 0, 2, 0, fired(COMPLETE, None, d as u32, int(span.track)));
    }
}

/// The events of `spans` in rule 16's order.
pub fn events(data: &'static SkeletonData, tick_rate: u32, spans: &[Span]) -> Vec<FiredEvent> {
    let mut all = Vec::new();
    spans
        .iter()
        .for_each(|s| span_events(data, tick_rate, s, &mut all));
    all.sort_by_key(|a| a.0);
    all.into_iter().map(|(_, f)| f).collect()
}
