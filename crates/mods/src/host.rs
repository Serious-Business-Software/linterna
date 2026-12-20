//! The mods of a session, kept in the game's state at `/mods` (rules 20 and 22).

use crate::api::ModApi;
use crate::call::{CallData, run};
use crate::module::{FaultKind, ModuleSet, Rejection, check};
use crate::view::{ModView, Outcome};
use content::ContentSet;
use game::{HashState, StateHasher, TickCtx};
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

    fn stop(&mut self, ctx: &mut TickCtx, out: &mut Outcome, i: usize, r: Rejection) {
        let fault = Fault {
            tick: ctx.tick(),
            kind: r.kind,
            reason: r.reason,
        };
        ctx.emit("mod_fault", i as u32, fault.kind.code() as i32);
        self.slots[i].fault = Some(fault);
        out.faulted.push(i);
    }

    /// Runs `hook` on every live mod that exports it, in load order (rule 22). Panics if the API has no such hook
    /// or `args` does not match it, which is a bug in the game.
    pub fn call(
        &mut self,
        api: &ModApi,
        ctx: &mut TickCtx,
        hook: &str,
        args: &[i64],
        view: &ModView,
    ) -> Outcome {
        let spec = api.hooks.iter().find(|h| h.name == hook);
        let spec = spec.unwrap_or_else(|| panic!("the mod API has no hook {hook:?}"));
        assert_eq!(
            args.len(),
            spec.params.len(),
            "the hook {hook:?} takes {} arguments",
            spec.params.len()
        );
        let mut out = Outcome::default();
        if self.slots.is_empty() {
            return out;
        }
        let set = ModuleSet::of(ctx.content());
        let same = |(s, m): (&ModSlot, &crate::module::Compiled)| {
            (&s.slot.pack, &s.slot.name, &s.slot.module_hash) == (&m.pack, &m.name, &m.hash)
        };
        if self.slots.len() != set.mods.len() || !self.slots.iter().zip(&set.mods).all(same) {
            for i in 0..self.slots.len() {
                if self.slots[i].fault.is_some() {
                    continue;
                }
                let reason = "the saved mods do not match the loaded ones".to_string();
                self.stop(
                    ctx,
                    &mut out,
                    i,
                    Rejection {
                        kind: FaultKind::Host,
                        reason,
                    },
                );
            }
            return out;
        }
        let tick = ctx.tick();
        for (i, m) in set.mods.iter().enumerate() {
            let Ok((module, scan)) = &m.module else {
                continue;
            };
            if self.slots[i].fault.is_some() || module.get_export(hook).is_none() {
                continue;
            }
            if self.slots[i].fuel.0 != tick {
                self.slots[i].fuel = (tick, 0);
            }
            let mut data = CallData::new(api, view, ctx.randomness(), tick, i);
            data.store = self.slots[i].store.clone();
            let fuel = api.limits.fuel_per_call.saturating_sub(scan.charge());
            match run(&set.engine, (module, scan), api, data, (hook, args), fuel) {
                Ok(done) => {
                    let slot = &mut self.slots[i];
                    slot.fuel.1 = slot.fuel.1.saturating_add(done.spent);
                    slot.store = done.data.store;
                    out.results.extend(done.value.map(|v| (i, v)));
                    out.commands.extend(done.data.commands);
                    for (id, value) in done.data.events {
                        ctx.emit("mod", id, value);
                    }
                    for line in done.data.logs {
                        ctx.mod_log(i, line);
                    }
                }
                Err(rejection) => {
                    let slot = &mut self.slots[i];
                    slot.fuel.1 = slot.fuel.1.saturating_add(api.limits.fuel_per_call);
                    self.stop(ctx, &mut out, i, rejection);
                }
            }
        }
        out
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
