//! ABI 1's host functions (the contract's table). Each checks its arguments and traps instead of panicking.
//! `rand`, `emit`, `log`, table cells and commands arrive in MD-10b; until then a mod that imports one traps.

use crate::call::{CallData, refuse};
use crate::module::{FaultKind, Import};
use wasmi::{Caller, Error, Func, Store};

fn set(mut c: Caller<'_, CallData>, key: i32, value: i64) -> Result<(), Error> {
    let d = c.data_mut();
    if value == 0 {
        d.store.remove(&key);
    } else if d.store.contains_key(&key) || d.store.len() < d.store_keys as usize {
        d.store.insert(key, value);
    } else {
        let reason = format!("stores more than {} keys", d.store_keys);
        return Err(refuse(d, FaultKind::Limit, reason));
    }
    Ok(())
}

/// The host function an import is bound to for one call.
pub(crate) fn bind(store: &mut Store<CallData>, import: Import) -> Func {
    match import {
        Import::Tick => Func::wrap(store, |c: Caller<'_, CallData>| c.data().tick as i32),
        Import::Get => Func::wrap(store, |c: Caller<'_, CallData>, key: i32| {
            c.data().store.get(&key).copied().unwrap_or(0)
        }),
        Import::Set => Func::wrap(store, set),
        Import::Fact(i) => Func::wrap(store, move |c: Caller<'_, CallData>| c.data().view.fact(i)),
        Import::Len(t) => Func::wrap(store, move |c: Caller<'_, CallData>| {
            i32::try_from(c.data().view.rows(t)).unwrap_or(i32::MAX)
        }),
        other => Func::new(store, other.signature(), |mut c, _, _| {
            let reason = "uses a host function that is not available yet".to_string();
            Err(refuse(c.data_mut(), FaultKind::Trap, reason))
        }),
    }
}
