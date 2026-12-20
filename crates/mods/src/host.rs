//! The mods of a session, kept in the game's state at `/mods` (rules 20 and 22).

use crate::api::{ModApi, ModLimits};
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
#[serde(try_from = "Unchecked")]
pub struct ModHost {
    slots: Vec<ModSlot>,
    /// The tick of the last call and the fuel all mods spent in that tick.
    total: (u32, u64),
}

/// A host as read, before the checks that keep a tampered save from breaking the budget arithmetic (rule 20).
#[derive(Deserialize)]
struct Unchecked {
    slots: Vec<ModSlot>,
    total: (u32, u64),
}

impl TryFrom<Unchecked> for ModHost {
    type Error = String;

    fn try_from(u: Unchecked) -> Result<ModHost, String> {
        let max = ModLimits::MAX;
        if u.total.1 > max.fuel_per_tick_total
            || u.slots.iter().any(|s| s.fuel.1 > max.fuel_per_tick)
        {
            return Err("a mod fuel record is above the largest budget".into());
        }
        for s in &u.slots {
            if s.store.len() > 65_536 || s.store.values().any(|&v| v == 0) {
                return Err(format!(
                    "the store of mod {} has a zero value or too many keys",
                    s.slot.name
                ));
            }
        }
        Ok(ModHost {
            slots: u.slots,
            total: u.total,
        })
    }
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
            total: (0, 0),
        }
    }

    /// Whether the host has no mods (a game can skip serializing it then, keeping its state JSON unchanged).
    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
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

    /// A mod the shared fuel could not pay for this tick: a `mod_skipped` event (id: the slot) lets a game or an
    /// agent notice a mod that later mods' budgets keep starving.
    fn skip(ctx: &mut TickCtx, out: &mut Outcome, i: usize) {
        ctx.emit("mod_skipped", i as u32, 0);
        out.skipped.push(i);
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
        let (tick, limits) = (ctx.tick(), &api.limits);
        if self.total.0 != tick {
            self.total = (tick, 0);
        }
        let mut exhausted = false;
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
            // A save may clear a refused mod's fault; the checks run again so it can never reach the interpreter.
            if let Err(rejection) = check(api, m) {
                self.stop(ctx, &mut out, i, rejection);
                continue;
            }
            // A save may hold more store keys than this game allows (at most 65,536); every call copies the store.
            let keys = self.slots[i].store.len();
            if keys > limits.store_keys as usize {
                let reason = format!(
                    "holds {keys} store keys, more than the game allows ({})",
                    limits.store_keys
                );
                self.stop(
                    ctx,
                    &mut out,
                    i,
                    Rejection {
                        kind: FaultKind::Host,
                        reason,
                    },
                );
                continue;
            }
            let charge = scan.charge();
            let own = limits.fuel_per_tick.saturating_sub(self.slots[i].fuel.1);
            let shared = limits.fuel_per_tick_total.saturating_sub(self.total.1);
            // A hungry early mod spends the shared budget, never an honest later mod's life (rule 22).
            // A mod runs only with its whole budget, so running out of fuel always faults it: a mod that never stops
            // cannot spend the shared fuel tick after tick as a skipped mod.
            exhausted |= shared < charge.max(limits.fuel_per_call.min(own));
            if exhausted {
                Self::skip(ctx, &mut out, i);
                continue;
            }
            if own < charge {
                let reason = format!("spent its fuel for this tick ({})", limits.fuel_per_tick);
                self.stop(
                    ctx,
                    &mut out,
                    i,
                    Rejection {
                        kind: FaultKind::TickBudget,
                        reason,
                    },
                );
                continue;
            }
            let budget = limits.fuel_per_call.min(own);
            let mut data = CallData::new(api, view, ctx.randomness(), tick, i);
            data.store = self.slots[i].store.clone();
            let result = run(
                &set.engine,
                (module, scan),
                api,
                data,
                (hook, args),
                budget.saturating_sub(charge),
            );
            let spent = result.as_ref().map_or(budget, |done| done.spent);
            self.slots[i].fuel.1 = self.slots[i].fuel.1.saturating_add(spent);
            self.total.1 = self.total.1.saturating_add(spent);
            match result {
                Ok(done) => {
                    self.slots[i].store = done.data.store;
                    out.results.extend(done.value.map(|v| (i, v)));
                    out.commands.extend(done.data.commands);
                    for (id, value) in done.data.events {
                        ctx.emit("mod", id, value);
                    }
                    for line in done.data.logs {
                        ctx.mod_log(i, line);
                    }
                }
                Err(r) if r.kind == FaultKind::OutOfFuel && budget < limits.fuel_per_call => {
                    let reason = format!("spent its fuel for this tick ({})", limits.fuel_per_tick);
                    self.stop(
                        ctx,
                        &mut out,
                        i,
                        Rejection {
                            kind: FaultKind::TickBudget,
                            reason,
                        },
                    );
                }
                Err(rejection) => self.stop(ctx, &mut out, i, rejection),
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
        if !self.slots.is_empty() {
            h.write(&self.total);
        }
    }
}
