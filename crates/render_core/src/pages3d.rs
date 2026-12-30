//! Which pages of streamed meshes are kept in a fixed amount of memory.
//!
//! The pages that a picture gets depend only on what its cameras need and on the memory, never on the pictures before it.
//! What was loaded before only saves loading it again.

use crate::clusters3d::Need;
use std::collections::BTreeMap;

/// A page that nothing needed for this many frames is dropped.
const IDLE: u32 = 300;

/// A page: the number of its mesh, and its number in it.
pub type PageId = [u32; 2];

/// Something to put into a slot, in place of what is there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Load {
    pub slot: u32,
    pub page: PageId,
}

/// What a slot holds.
#[derive(Clone, Copy, Debug)]
struct Kept {
    page: PageId,
    /// How many frames ago it was chosen.
    idle: u32,
}

/// The pages in memory, in slots of the same size.
#[derive(Debug, Default)]
pub struct Pages {
    slots: Vec<Option<Kept>>,
    places: BTreeMap<PageId, u32>,
    needs: BTreeMap<PageId, Need>,
    chosen: Vec<PageId>,
    wanted: usize,
    /// Pages that cannot be loaded.
    broken: Vec<PageId>,
}

impl Pages {
    /// Says that a camera needs a page.
    pub fn need(&mut self, page: PageId, need: Need) {
        let most = self.needs.entry(page).or_insert(need);
        *most = need.max(*most);
    }

    /// Chooses the pages that are needed most and fit into `room` slots, and says which of them to load now: those that
    /// are missing, but no more than `most`. Starts over with what is needed.
    pub fn choose(&mut self, room: u32, most: usize) -> Vec<Load> {
        let mut needs: Vec<_> = std::mem::take(&mut self.needs).into_iter().collect();
        needs.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        self.wanted = needs.len();
        self.chosen.clear();
        self.chosen
            .extend(needs.iter().take(room as usize).map(|n| n.0));
        self.age(room as usize);
        let missing = self
            .chosen
            .iter()
            .filter(|p| !self.places.contains_key(*p) && !self.broken.contains(p));
        let missing: Vec<PageId> = missing.take(most).copied().collect();
        // Free slots first, then those that were not chosen for the longest time.
        let mut open: Vec<(u32, u32)> = (0..)
            .zip(&self.slots)
            .filter_map(|(slot, kept)| match kept {
                Some(kept) if kept.idle == 0 => None,
                Some(kept) => Some((kept.idle, slot)),
                None => Some((u32::MAX, slot)),
            })
            .collect();
        open.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        let loads = missing.into_iter().zip(open);
        let loads: Vec<Load> = loads.map(|(page, (_, slot))| Load { slot, page }).collect();
        for &Load { slot, page } in &loads {
            self.empty(slot as usize);
            self.slots[slot as usize] = Some(Kept { page, idle: 0 });
            self.places.insert(page, slot);
        }
        loads
    }

    /// Counts a frame, and drops what does not fit into `room` slots any more and what nothing needed for long.
    fn age(&mut self, room: usize) {
        for slot in room..self.slots.len() {
            self.empty(slot);
        }
        self.slots.resize(room, None);
        for kept in self.slots.iter_mut().flatten() {
            kept.idle += 1;
        }
        for page in &self.chosen {
            if let Some(&slot) = self.places.get(page)
                && let Some(kept) = &mut self.slots[slot as usize]
            {
                kept.idle = 0;
            }
        }
        for slot in 0..room {
            if self.slots[slot].is_some_and(|kept| kept.idle > IDLE) {
                self.empty(slot);
            }
        }
    }

    fn empty(&mut self, slot: usize) {
        if let Some(kept) = self.slots[slot].take() {
            self.places.remove(&kept.page);
        }
    }

    /// Says that what was to go into a slot is damaged. It is not tried again.
    pub fn broken(&mut self, load: Load) {
        self.empty(load.slot as usize);
        self.broken.push(load.page);
    }

    /// The slot of a page that is loaded.
    pub fn slot(&self, page: PageId) -> Option<u32> {
        self.places.get(&page).copied()
    }

    /// Whether a page is loaded and was given room for the last frame.
    pub fn in_use(&self, page: PageId) -> bool {
        let slot = self.slot(page).map(|s| self.slots[s as usize]);
        slot.flatten().is_some_and(|kept| kept.idle == 0)
    }

    /// The pages that the last frame was given room for, the most needed first.
    pub fn chosen(&self) -> &[PageId] {
        &self.chosen
    }

    /// How many pages the last frame needed, also those without room.
    pub fn wanted(&self) -> usize {
        self.wanted
    }

    /// How many pages are loaded.
    pub fn loaded(&self) -> usize {
        self.places.len()
    }

    /// Whether any of these slots holds a page.
    pub fn any(&self, mut slots: std::ops::Range<u32>) -> bool {
        slots.any(|s| self.slots.get(s as usize).is_some_and(Option::is_some))
    }
}
