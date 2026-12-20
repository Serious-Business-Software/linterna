//! The mods of a session, kept in the game's state at `/mods` (rules 20 and 22).

use crate::api::ModApi;
use crate::module::{FaultKind, ModuleSet, check};
use content::ContentSet;
use game::{HashState, StateHasher};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Which mod a slot holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Slot {
    pub pack: String,
    pub name: String,
    pub module_hash: String,
}

/// Why and when a mod stopped. A faulted mod is never called again in the session.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fault {
    pub tick: u32,
    pub kind: FaultKind,
    pub reason: String,
}

impl FaultKind {
    /// The number hashed for this kind.
    pub fn code(self) -> u32 {
        self as u32 + 1
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct ModSlot {
    #[serde(flatten)]
    slot: Slot,
    store: BTreeMap<i32, i64>,
    fault: Option<Fault>,
    /// The tick of the last call and the fuel spent in that tick.
    fuel: (u32, u64),
}

/// Every mod of a session in load order, with its store, its fault and its fuel record. Hashes nothing when empty.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModHost {
    slots: Vec<ModSlot>,
}

impl ModHost {
    /// A host with no mods.
    pub fn none() -> ModHost {
        ModHost::default()
    }

    /// The mods of `content`, each checked against `api`; a bad mod starts faulted (rule 21). Never fails.
    pub fn new(api: &ModApi, content: &ContentSet) -> ModHost {
        let set = ModuleSet::of(content);
        let slots = set.mods.iter().map(|m| ModSlot {
            slot: Slot {
                pack: m.pack.clone(),
                name: m.name.clone(),
                module_hash: m.hash.clone(),
            },
            store: BTreeMap::new(),
            fault: check(api, m).err().map(|r| Fault {
                tick: 0,
                kind: r.kind,
                reason: r.reason,
            }),
            fuel: (0, 0),
        });
        ModHost {
            slots: slots.collect(),
        }
    }

    pub fn slots(&self) -> Vec<&Slot> {
        self.slots.iter().map(|s| &s.slot).collect()
    }

    pub fn fault(&self, slot: usize) -> Option<&Fault> {
        self.slots.get(slot)?.fault.as_ref()
    }

    pub fn store(&self, slot: usize) -> Option<&BTreeMap<i32, i64>> {
        Some(&self.slots.get(slot)?.store)
    }

    /// The tick of a mod's last call and the fuel it spent in that tick.
    pub fn fuel(&self, slot: usize) -> Option<(u32, u64)> {
        Some(self.slots.get(slot)?.fuel)
    }
}

impl HashState for ModHost {
    fn hash(&self, h: &mut StateHasher) {
        for s in &self.slots {
            h.write(&s.slot.pack);
            h.write(&s.slot.name);
            h.write(&s.slot.module_hash);
            h.write_u32(s.store.len() as u32);
            for (&k, &v) in &s.store {
                h.write_i32(k);
                h.write(&v);
            }
            h.write(&s.fault.as_ref().map(|f| (f.tick, f.kind.code())));
            h.write(&s.fuel);
        }
    }
}
