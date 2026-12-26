//! Out-of-band profile scopes for `tick` and `draw`.
//!
//! The `game` crate never reads a clock itself: a runner supplies a [`ProfileClock`] inside a
//! [`ScopeRecorder`], while headless runs, replays, tests and agent tools attach none. Timings
//! never enter state, `TickEvents`, hashes, recorded inputs, replays or captures.

use crate::prelude::*;
use alloc::sync::Arc;

/// Maximum scopes stored in one [`ScopeRecorder`] before extra scopes are counted in
/// [`TickProfile::dropped`]. Runners share one recorder across both `tick` and `draw` (wrapping
/// them in `"tick"` and `"draw"`), so the 254 remaining slots are a shared combined budget for
/// game scopes across `tick` and `draw` together — not 254 each.
pub const MAX_SCOPES_PER_TICK: usize = 256;

/// Monotonic time source supplied by a runner for profile scopes.
pub trait ProfileClock: Send + Sync {
    /// Current monotonic timestamp in nanoseconds.
    fn now_ns(&self) -> u64;
}

/// One recorded profile scope.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScopeSample {
    pub name: &'static str,
    /// Enclosing scope index in [`TickProfile::scopes`], or `None` for a top-level scope.
    pub parent: Option<u16>,
    /// Nesting depth (0 for top-level).
    pub depth: u16,
    /// Start timestamp in nanoseconds from the runner's clock.
    pub start_ns: u64,
    /// Elapsed duration in nanoseconds, clamped to 0 if the clock moved backwards.
    pub duration_ns: u64,
}

/// Out-of-band profile scopes collected during one tick or draw pass.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TickProfile {
    /// Recorded scopes in pre-order (every parent precedes its children).
    pub scopes: Vec<ScopeSample>,
    /// Scopes entered past [`MAX_SCOPES_PER_TICK`] that were not stored.
    pub dropped: u32,
}

pub(crate) struct ScopeRecorderInner {
    clock: Arc<dyn ProfileClock>,
    profile: TickProfile,
    stack: Vec<u16>,
}

impl ScopeRecorderInner {
    pub(crate) fn enter(&mut self, name: &'static str) -> Option<u16> {
        if self.profile.scopes.len() >= MAX_SCOPES_PER_TICK {
            self.profile.dropped = self.profile.dropped.saturating_add(1);
            return None;
        }
        let start_ns = self.clock.now_ns();
        let index = self.profile.scopes.len() as u16;
        let parent = self.stack.last().copied();
        let depth = self.stack.len() as u16;
        self.profile.scopes.push(ScopeSample {
            name,
            parent,
            depth,
            start_ns,
            duration_ns: 0,
        });
        self.stack.push(index);
        Some(index)
    }

    pub(crate) fn exit(&mut self, index: Option<u16>) {
        let Some(index) = index else { return };
        let end_ns = self.clock.now_ns();
        if self.stack.last() == Some(&index) {
            self.stack.pop();
        } else if let Some(pos) = self.stack.iter().rposition(|&s| s == index) {
            self.stack.truncate(pos);
        }
        if let Some(sample) = self.profile.scopes.get_mut(usize::from(index)) {
            sample.duration_ns = end_ns.saturating_sub(sample.start_ns);
        }
    }
}

/// Reusable per-tick recorder attached to `TickCtx` or `DrawList` by a runner.
pub struct ScopeRecorder {
    inner: Option<Box<ScopeRecorderInner>>,
}

impl ScopeRecorder {
    pub fn new(clock: Arc<dyn ProfileClock>) -> ScopeRecorder {
        ScopeRecorder {
            inner: Some(Box::new(ScopeRecorderInner {
                clock,
                profile: TickProfile::default(),
                stack: Vec::new(),
            })),
        }
    }

    /// Clears recorded scopes and the dropped count while keeping allocated capacity.
    pub fn reset(&mut self) {
        if let Some(inner) = self.inner.as_deref_mut() {
            inner.profile.scopes.clear();
            inner.profile.dropped = 0;
            inner.stack.clear();
        }
    }

    /// Enters a named scope directly; pass the returned token to [`ScopeRecorder::exit`].
    pub fn enter(&mut self, name: &'static str) -> Option<u16> {
        self.inner.as_deref_mut().and_then(|r| r.enter(name))
    }

    /// Closes a scope previously opened by [`ScopeRecorder::enter`].
    pub fn exit(&mut self, token: Option<u16>) {
        if let Some(inner) = self.inner.as_deref_mut() {
            inner.exit(token);
        }
    }

    /// Runs `f` inside a named scope, closing it even if `f` unwinds.
    pub fn scope<R>(&mut self, name: &'static str, f: impl FnOnce(&mut Self) -> R) -> R {
        run_scope(self, |r| &mut r.inner, name, f)
    }

    pub fn profile(&self) -> &TickProfile {
        static EMPTY: TickProfile = TickProfile {
            scopes: Vec::new(),
            dropped: 0,
        };
        self.inner.as_deref().map_or(&EMPTY, |r| &r.profile)
    }

    /// Takes the recorded profile and leaves the recorder empty for the next tick.
    pub fn take_profile(&mut self) -> TickProfile {
        self.take_profile_with(TickProfile::default())
    }

    /// Takes the recorded profile and installs `recycle` (cleared while preserving its `Vec`
    /// capacity) as the recorder's next buffer so steady-state profiling avoids per-tick heap
    /// allocations.
    pub fn take_profile_with(&mut self, mut recycle: TickProfile) -> TickProfile {
        recycle.scopes.clear();
        recycle.dropped = 0;
        self.inner
            .as_deref_mut()
            .map_or_else(TickProfile::default, |inner| {
                inner.stack.clear();
                core::mem::replace(&mut inner.profile, recycle)
            })
    }
}

type Slot<T> = fn(&mut T) -> &mut Option<Box<ScopeRecorderInner>>;

pub(crate) fn run_scope<T, R>(
    target: &mut T,
    slot: Slot<T>,
    name: &'static str,
    f: impl FnOnce(&mut T) -> R,
) -> R {
    struct Guard<'a, T>(&'a mut T, Slot<T>, Option<u16>);
    impl<T> Drop for Guard<'_, T> {
        fn drop(&mut self) {
            if let Some(rec) = (self.1)(self.0).as_deref_mut() {
                rec.exit(self.2);
            }
        }
    }
    let Some(rec) = slot(target).as_deref_mut() else {
        return f(target);
    };
    let token = rec.enter(name);
    let guard = Guard(target, slot, token);
    f(guard.0)
}

pub(crate) fn run_attached<T, R>(
    target: &mut T,
    slot: Slot<T>,
    recorder: &mut ScopeRecorder,
    f: impl FnOnce(&mut T) -> R,
) -> R {
    struct Guard<'a, T> {
        target: &'a mut T,
        slot: Slot<T>,
        recorder: &'a mut ScopeRecorder,
        prev: Option<Box<ScopeRecorderInner>>,
    }
    impl<T> Drop for Guard<'_, T> {
        fn drop(&mut self) {
            self.recorder.inner = core::mem::replace((self.slot)(self.target), self.prev.take());
        }
    }
    let prev = core::mem::replace(slot(target), recorder.inner.take());
    let guard = Guard {
        target,
        slot,
        recorder,
        prev,
    };
    f(guard.target)
}
