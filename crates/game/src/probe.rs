//! Probes (replay-queries contract rules 8 to 10): decision details a game publishes with [`TickCtx::probe`] for a
//! replay query to read. Only a step given a [`ProbeLog`] ([`Session::step_probed`]) ever runs a probe's closure;
//! every other step pays one `Option` check. A probe is not an event: it is never hashed or recorded.
//!
//! [`TickCtx::probe`]: crate::TickCtx::probe
//! [`Session::step_probed`]: crate::session::Session::step_probed

use crate::prelude::*;
use serde_json::Value;

/// So a game can build probe values without depending on `serde_json` itself.
pub use serde_json::json;

/// The most filters one log holds (one per `probes` question).
pub const MAX_PROBE_FILTERS: usize = 32;
/// The most probes a filter keeps per tick; the rest are counted as dropped.
pub const MAX_PROBES_PER_TICK: usize = 1024;

/// One probe a filter kept: its kind, id and value.
#[derive(Clone, Debug, PartialEq)]
pub struct Probe {
    pub kind: &'static str,
    pub id: u32,
    pub value: Value,
}

/// What a filter saw during one step.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProbeMatches {
    /// The first matching probes, at most [`MAX_PROBES_PER_TICK`], with their values.
    pub probes: Vec<Probe>,
    /// Matching probes past [`MAX_PROBES_PER_TICK`]: counted, their closures not run for this filter.
    pub dropped: u64,
    /// Matching probes while the filter was not listing: counted, their closures not run for this filter.
    pub unlisted: u64,
}

#[derive(Clone, Debug, Default)]
struct Filter {
    kind: Option<String>,
    id: Option<u32>,
    listing: bool,
    seen: ProbeMatches,
}

impl Filter {
    fn wants(&self, kind: &str, id: u32) -> bool {
        self.kind.as_deref().is_none_or(|k| k == kind) && self.id.is_none_or(|i| i == id)
    }
}

/// The filters a probed step offers its probes to, and what each one saw during the step.
#[derive(Clone, Debug, Default)]
pub struct ProbeLog {
    filters: Vec<Filter>,
}

impl ProbeLog {
    pub fn new() -> ProbeLog {
        ProbeLog::default()
    }

    /// Adds a filter for probes of `kind` and `id` (either `None` for any) and returns its index, or `None` when the
    /// log already holds [`MAX_PROBE_FILTERS`]. A new filter is listing.
    pub fn add(&mut self, kind: Option<&str>, id: Option<u32>) -> Option<usize> {
        if self.filters.len() >= MAX_PROBE_FILTERS {
            return None;
        }
        let kind = kind.map(str::to_string);
        let filter = Filter {
            kind,
            id,
            listing: true,
            seen: ProbeMatches::default(),
        };
        self.filters.push(filter);
        Some(self.filters.len() - 1)
    }

    /// Sets whether filter `index` still wants probe values. One that does not only counts its matches as
    /// `unlisted`, so a query whose list is full stops running closures for it.
    pub fn set_listing(&mut self, index: usize, listing: bool) {
        if let Some(f) = self.filters.get_mut(index) {
            f.listing = listing;
        }
    }

    /// What each filter saw since the last call, in the order they were added, leaving them empty for the next step.
    pub fn take(&mut self) -> Vec<ProbeMatches> {
        (self.filters.iter_mut())
            .map(|f| core::mem::take(&mut f.seen))
            .collect()
    }

    /// Offers one probe to every filter, running `value` once if some matching filter has room and is listing.
    pub(crate) fn offer(&mut self, kind: &'static str, id: u32, value: impl FnOnce() -> Value) {
        let mut wanted = false;
        for f in self.filters.iter_mut().filter(|f| f.wants(kind, id)) {
            if f.seen.probes.len() >= MAX_PROBES_PER_TICK {
                f.seen.dropped += 1;
            } else if !f.listing {
                f.seen.unlisted += 1;
            } else {
                wanted = true;
            }
        }
        if !wanted {
            return;
        }
        let value = value();
        for f in self.filters.iter_mut().filter(|f| f.wants(kind, id)) {
            if f.listing && f.seen.probes.len() < MAX_PROBES_PER_TICK {
                let value = value.clone();
                f.seen.probes.push(Probe { kind, id, value });
            }
        }
    }
}
