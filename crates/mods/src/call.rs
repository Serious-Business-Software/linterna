//! One call of one mod (rule 22): a fresh store and instance, ABI 1 bound to this call's buffers, fuel metered.

use crate::api::ModApi;
use crate::module::{FaultKind, Import, Rejection};
use crate::scan::Scan;
use crate::view::{Command, ModView};
use game::Randomness;
use std::collections::BTreeMap;
use wasmi::{
    Caller, Engine, Error, Extern, Instance, Module, Store, StoreLimits, StoreLimitsBuilder,
    TrapCode, Val,
};

/// A call's inputs and its buffers, which commit only when the call succeeds.
pub(crate) struct CallData {
    pub view: ModView,
    pub rand: Randomness,
    pub tick: u32,
    pub slot: usize,
    pub store: BTreeMap<i32, i64>,
    pub store_keys: u32,
    pub max_commands: u32,
    pub commands: Vec<Command>,
    pub events: Vec<(u32, i32)>,
    pub logs: Vec<String>,
    pub refusal: Option<Rejection>,
    limits: StoreLimits,
}

impl CallData {
    pub fn new(api: &ModApi, view: &ModView, rand: Randomness, tick: u32, slot: usize) -> CallData {
        let limits = StoreLimitsBuilder::new()
            .memory_size(api.limits.memory_pages as usize * 65_536)
            .instances(1)
            .memories(1)
            .tables(1)
            .table_elements(10_000)
            .build();
        CallData {
            view: view.clone(),
            rand,
            tick,
            slot,
            store: BTreeMap::new(),
            store_keys: api.limits.store_keys,
            max_commands: api.limits.commands_per_call,
            commands: Vec::new(),
            events: Vec::new(),
            logs: Vec::new(),
            refusal: None,
            limits,
        }
    }
}

/// Records why a host function refused and returns the trap that stops the call.
pub(crate) fn refuse(data: &mut CallData, kind: FaultKind, reason: String) -> Error {
    let error = Error::new(reason.clone());
    data.refusal = Some(Rejection { kind, reason });
    error
}

/// A successful call: the hook's value, the fuel spent (with the charge) and the buffers to commit.
pub(crate) struct Done {
    pub value: Option<i64>,
    pub spent: u64,
    pub data: CallData,
}

/// Runs `hook` with `fuel` units after paying the scan's charge; a failure carries its reason.
pub(crate) fn run(
    engine: &Engine,
    (module, scan): (&Module, &Scan),
    api: &ModApi,
    data: CallData,
    (hook, args): (&str, &[i64]),
    fuel: u64,
) -> Result<Done, Rejection> {
    let mut store = Store::new(engine, data);
    store.limiter(|d| &mut d.limits);
    store.set_fuel(fuel).expect("fuel metering is on");
    let mut imports = Vec::new();
    for import in module.imports() {
        let found = Import::resolve(api, import.module(), import.name());
        let found = found.expect("a checked module imports only what ABI 1 and the API name");
        imports.push(Extern::Func(crate::abi::bind(&mut store, found)));
    }
    let failed = |store: &mut Store<CallData>, e: Error, start: bool| {
        if let Some(r) = store.data_mut().refusal.take() {
            return r;
        }
        if e.as_trap_code() == Some(TrapCode::OutOfFuel) {
            let reason = format!("ran out of fuel ({} per call)", api.limits.fuel_per_call);
            return Rejection {
                kind: FaultKind::OutOfFuel,
                reason,
            };
        }
        let what = if start { "could not start" } else { "trapped" };
        Rejection {
            kind: FaultKind::Trap,
            reason: format!("{what}: {e}"),
        }
    };
    let instance =
        Instance::new(&mut store, module, &imports).map_err(|e| failed(&mut store, e, true))?;
    let func = instance
        .get_func(&store, hook)
        .expect("the caller checked the export");
    let params: Vec<Val> = args.iter().map(|&a| Val::I64(a)).collect();
    let mut results = vec![Val::I64(0); func.ty(&store).results().len()];
    func.call(&mut store, &params, &mut results)
        .map_err(|e| failed(&mut store, e, false))?;
    let left = store.get_fuel().expect("fuel metering is on");
    let value = results.first().and_then(Val::i64);
    let spent = scan.charge().saturating_add(fuel - left);
    Ok(Done {
        value,
        spent,
        data: store.into_data(),
    })
}

/// The `memory` export of the calling instance, if it has one.
pub(crate) fn memory(caller: &Caller<'_, CallData>) -> Option<wasmi::Memory> {
    caller.get_export("memory").and_then(Extern::into_memory)
}
