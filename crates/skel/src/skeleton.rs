//! `SkeletonId`, the static handle to bound data, and `Skeleton`, the per-instance value a game keeps in its state
//! (rule 11): the data handle and what the game and the animation state decide, never the pose.

use crate::data::{EventValues, SkeletonData};
use crate::ids::{AnimId, EventId, IkId, SkinId, SlotId};
use crate::state::{AnimState, Entry, MAX_TRACKS, TrackPlay};
use fixed::{Affine, Fx, Sat, Vec2Fx};
use game::TickCtx;

/// A static handle used in game state. Equality and `Debug` use the name and fingerprint, never the pointer.
#[derive(Clone, Copy)]
pub struct SkeletonId(&'static SkeletonData);

impl SkeletonId {
    /// Leaks bound, validated data to `&'static`, baking its Bezier curves (rule 8) so data built in code samples
    /// like loaded data; generated code calls this once per skeleton.
    pub fn leak(mut data: SkeletonData) -> SkeletonId {
        data.bake_curves();
        // Data edited after reading, or built in code, would otherwise keep a stale fingerprint (rule 4).
        data.fingerprint = data.compute_fingerprint();
        SkeletonId(Box::leak(Box::new(data)))
    }

    pub fn data(self) -> &'static SkeletonData {
        self.0
    }
}

impl PartialEq for SkeletonId {
    fn eq(&self, other: &SkeletonId) -> bool {
        self.0.name == other.0.name && self.0.fingerprint == other.0.fingerprint
    }
}

impl Eq for SkeletonId {}

impl std::fmt::Debug for SkeletonId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "SkeletonId({:?}, {:016x})",
            self.0.name, self.0.fingerprint
        )
    }
}

/// An event an `update` emitted: `tick` is the tick it belongs to (rule 16). `name` is the data's event name, or
/// `skel.loop` or `skel.complete` (with no `event`), whose int value is the track.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FiredEvent {
    pub name: &'static str,
    pub event: Option<EventId>,
    pub track: u8,
    pub tick: u32,
    pub time_us: u32,
    pub values: EventValues,
}

/// One animated character. `Clone` copies everything; the pose is derived from it, never stored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skeleton {
    pub(crate) data: SkeletonId,
    pub(crate) instance: u32,
    pub(crate) skins: Vec<SkinId>,
    pub(crate) anim: AnimState,
    pub(crate) ik_targets: Vec<Option<Vec2Fx>>,
    pub(crate) slot_overrides: Vec<(SlotId, Option<String>)>,
    pub(crate) flip_x: bool,
    pub(crate) flip_y: bool,
    pub(crate) tick_rate: u32,
}

impl Skeleton {
    /// A skeleton in its setup pose at tick `now` (a game passes `ctx.tick()`), so mutators called before its first
    /// `update` act at the right tick.
    pub fn new(data: SkeletonId, instance: u32, tick_rate: u32, now: u32) -> Skeleton {
        Skeleton {
            data,
            instance,
            skins: Vec::new(),
            anim: AnimState {
                now,
                tracks: Vec::new(),
            },
            ik_targets: vec![None; data.data().ik.len()],
            slot_overrides: Vec::new(),
            flip_x: false,
            flip_y: false,
            tick_rate,
        }
    }

    pub fn data(&self) -> SkeletonId {
        self.data
    }

    pub fn instance(&self) -> u32 {
        self.instance
    }

    pub fn tick_rate(&self) -> u32 {
        self.tick_rate
    }

    pub fn anim(&self) -> &AnimState {
        &self.anim
    }

    fn entry(&self, track: usize, animation: AnimId, play: TrackPlay) -> Option<Entry> {
        let ok = track < MAX_TRACKS && animation.belongs_to(self.data.data());
        debug_assert!(ok, "track {track} or {animation:?} is not this skeleton's");
        ok.then(|| Entry::new(animation, play, self.anim.now))
    }

    /// Replaces the track's entry and clears its queue (rule 13).
    pub fn set(&mut self, track: usize, animation: AnimId, play: TrackPlay) {
        if let Some(entry) = self.entry(track, animation, play) {
            self.anim.set(track, entry);
        }
    }

    /// Plays after the last queued or current entry of the track (rule 13).
    pub fn queue(&mut self, track: usize, animation: AnimId, play: TrackPlay) {
        if let Some(entry) = self.entry(track, animation, play) {
            let data = self.data.data();
            self.anim.queue(track, entry, data, self.tick_rate);
        }
    }

    /// Mixes the track out to nothing over `mix_ticks`.
    pub fn clear(&mut self, track: usize, mix_ticks: u32) {
        debug_assert!(track < MAX_TRACKS, "track {track}");
        if track < MAX_TRACKS {
            self.anim.clear(track, mix_ticks);
        }
    }

    /// Sets the skin set after `default` (rule 9): later skins win.
    pub fn set_skins(&mut self, skins: &[SkinId]) {
        let data = self.data.data();
        let ok = skins
            .iter()
            .all(|s| s.belongs_to(data) && s.index() < data.skins.len());
        debug_assert!(ok, "{skins:?} are not all this skeleton's");
        if ok {
            self.skins = skins.to_vec();
        }
    }

    /// The skin set as indices into the data's skins.
    pub fn skin_indices(&self) -> Vec<u16> {
        self.skins.iter().map(|s| s.index() as u16).collect()
    }

    /// Shows `name` on `slot` whatever the animations key (`None` shows nothing), until cleared with
    /// [`Skeleton::clear_attachment`]. Applied after the tracks (rule 15).
    pub fn set_attachment(&mut self, slot: SlotId, name: Option<&str>) {
        let ok = slot.belongs_to(self.data.data()) && slot.index() < self.data.data().slots.len();
        debug_assert!(ok, "{slot:?} is not this skeleton's");
        if ok {
            self.clear_attachment(slot);
            self.slot_overrides.push((slot, name.map(str::to_string)));
        }
    }

    /// Lets the animations decide `slot`'s attachment again.
    pub fn clear_attachment(&mut self, slot: SlotId) {
        self.slot_overrides.retain(|(s, _)| *s != slot);
    }

    pub(crate) fn overrides(&self) -> &[(SlotId, Option<String>)] {
        &self.slot_overrides
    }

    /// Mirrors the whole pose across the skeleton's y axis (`x`) or x axis (`y`) (rule 18).
    pub fn set_flip(&mut self, x: bool, y: bool) {
        (self.flip_x, self.flip_y) = (x, y);
    }

    /// The flips as the reflection `[[fx, 0], [0, fy]]`.
    pub fn flip(&self) -> Affine {
        let sign = |on: bool| if on { Fx(-Fx::ONE.raw()) } else { Fx::ONE };
        Affine {
            a: sign(self.flip_x),
            d: sign(self.flip_y),
            ..Affine::IDENTITY
        }
    }

    /// Sets IK constraint `ik`'s target in flipped skeleton space, like every pose value, or `None` to follow its
    /// target bone again.
    pub fn set_ik_target(&mut self, ik: IkId, target: Option<Vec2Fx>) {
        let ok = ik.belongs_to(self.data.data()) && ik.index() < self.ik_targets.len();
        debug_assert!(ok, "{ik:?} is not this skeleton's");
        if ok {
            self.ik_targets[ik.index()] = target;
        }
    }

    /// Constraint `i`'s target in unflipped skeleton space: the game's, mapped back through the flips (their own
    /// inverse), else the target bone's position in `world`.
    pub(crate) fn ik_target(&self, i: usize, world: &[Affine], sat: &mut Sat) -> Vec2Fx {
        let flip = |v: Fx, on: bool, sat: &mut Sat| if on { Fx::ZERO.sub_sat_c(v, sat) } else { v };
        match self.ik_targets.get(i).copied().flatten() {
            Some(t) => Vec2Fx::new(flip(t.x, self.flip_x, sat), flip(t.y, self.flip_y, sat)),
            None => {
                let bone = self.data.data().ik[i].target;
                world
                    .get(usize::from(bone))
                    .map_or(Vec2Fx::ZERO, |m| Vec2Fx::new(m.tx, m.ty))
            }
        }
    }

    /// Advances to `ctx.tick()` and emits, in rule 16's order, every event that belongs to a tick passed, as
    /// `ctx.emit(name, instance, int)`. Called once per tick from `Game::tick`.
    pub fn update(&mut self, ctx: &mut TickCtx) {
        let mut fired = Vec::new();
        self.advance(ctx.tick(), &mut fired);
        for f in fired {
            ctx.emit(f.name, self.instance, f.values.int);
        }
    }

    /// Advances to `tick` for code without a `TickCtx`, appending the events that belong to the ticks passed.
    pub fn advance(&mut self, tick: u32, out: &mut Vec<FiredEvent>) {
        let data = self.data.data();
        let spans = self.anim.update(tick, data, self.tick_rate);
        out.extend(crate::events::events(data, self.tick_rate, &spans));
    }
}
