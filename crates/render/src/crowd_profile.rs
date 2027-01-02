//! Optional capture-thread counters. Read and reset at frame boundaries.
use std::cell::Cell;

#[derive(Default, Clone, Copy, Debug)]
pub struct Counters {
    pub terrain_geometry: usize,
    pub terrain_pipelines: usize,
    pub diagnostic_instances: usize,
    pub capture_targets: usize,
    pub pack_us: f64,
    pub wait_us: f64,
    pub evaluations: usize,
    pub transforms: usize,
    pub hits: usize,
    pub prepared_hidden: usize,
    pub upload_bytes: usize,
    pub evictions: usize,
    /// Disjoint run boundaries by first cause, in the order given by BREAKS.
    pub breaks: [usize; 7],
}
pub const BREAKS: [&str; 7] = [
    "fallback",
    "subsurface",
    "morph",
    "gap",
    "part",
    "lod",
    "material",
];
thread_local! {static STATS:Cell<Counters>=Cell::default();}
pub fn take() -> Counters {
    STATS.take()
}
pub(crate) fn record(f: impl FnOnce(&mut Counters)) {
    let mut c = STATS.get();
    f(&mut c);
    STATS.set(c);
}
