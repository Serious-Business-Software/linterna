//! ABI 1's host functions (the contract's table). Each checks its arguments and traps instead of panicking.

use crate::call::{CallData, memory, refuse};
use crate::module::{FaultKind, Import};
use crate::view::Command;
use wasmi::{Caller, Error, Func, Store, Val};

const MAX_EVENTS: usize = 64;
const MAX_LOGS: usize = 16;
const MAX_LOG_BYTES: usize = 256;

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

fn emit(mut c: Caller<'_, CallData>, id: i32, value: i32) -> Result<(), Error> {
    let d = c.data_mut();
    if d.events.len() >= MAX_EVENTS {
        let reason = format!("emits more than {MAX_EVENTS} events in one call");
        return Err(refuse(d, FaultKind::Limit, reason));
    }
    d.events.push((id as u32, value));
    Ok(())
}

fn log(mut c: Caller<'_, CallData>, ptr: i32, len: i32) -> Result<(), Error> {
    if c.data().logs.len() >= MAX_LOGS {
        let reason = format!("logs more than {MAX_LOGS} lines in one call");
        return Err(refuse(c.data_mut(), FaultKind::Limit, reason));
    }
    let mut bytes = vec![
        0;
        usize::try_from(len)
            .unwrap_or(usize::MAX)
            .min(MAX_LOG_BYTES)
    ];
    let read = match (memory(&c), u32::try_from(ptr)) {
        (Some(m), Ok(at)) if len >= 0 => m.read(&c, at as usize, &mut bytes).is_ok(),
        _ => false,
    };
    if !read {
        let reason = format!("logs {len} bytes at {ptr}, outside its exported memory");
        return Err(refuse(c.data_mut(), FaultKind::Trap, reason));
    }
    // Control characters (but tab) go, so no escape sequence reaches a console or an agent's tool output.
    let line = String::from_utf8_lossy(&bytes)
        .chars()
        .filter(|&ch| ch == '\t' || !ch.is_control())
        .collect();
    c.data_mut().logs.push(line);
    Ok(())
}

fn cell(
    mut c: Caller<'_, CallData>,
    (table, column): (usize, usize),
    row: i32,
) -> Result<i64, Error> {
    let found = usize::try_from(row)
        .ok()
        .and_then(|r| c.data().view.cell(table, r, column));
    found.ok_or_else(|| {
        let reason = format!(
            "reads row {row} of a table with {} rows",
            c.data().view.rows(table)
        );
        refuse(c.data_mut(), FaultKind::Trap, reason)
    })
}

fn command(mut c: Caller<'_, CallData>, kind: usize, params: &[Val]) -> Result<(), Error> {
    let d = c.data_mut();
    if d.commands.len() >= d.max_commands as usize {
        let reason = format!("issues more than {} commands in one call", d.max_commands);
        return Err(refuse(d, FaultKind::Limit, reason));
    }
    let mut args = [0; 4];
    for (arg, value) in args.iter_mut().zip(params) {
        *arg = value.i64().unwrap_or(0);
    }
    let slot = d.slot;
    d.commands.push(Command { slot, kind, args });
    Ok(())
}

/// The host function an import is bound to for one call.
pub(crate) fn bind(store: &mut Store<CallData>, import: Import) -> Func {
    match import {
        Import::Tick => Func::wrap(store, |c: Caller<'_, CallData>| c.data().tick as i32),
        Import::Rand => Func::wrap(store, |c: Caller<'_, CallData>, stream: i32, id: i32| {
            let d = c.data();
            let space = 0x8000_0000 | ((d.slot as u32 & 0x7fff) << 16) | (stream as u32 & 0xffff);
            d.rand.rand(space, id as u32) as i32
        }),
        Import::Get => Func::wrap(store, |c: Caller<'_, CallData>, key: i32| {
            c.data().store.get(&key).copied().unwrap_or(0)
        }),
        Import::Set => Func::wrap(store, set),
        Import::Emit => Func::wrap(store, emit),
        Import::Log => Func::wrap(store, log),
        Import::Fact(i) => Func::wrap(store, move |c: Caller<'_, CallData>| c.data().view.fact(i)),
        Import::Len(t) => Func::wrap(store, move |c: Caller<'_, CallData>| {
            i32::try_from(c.data().view.rows(t)).unwrap_or(i32::MAX)
        }),
        Import::Cell(t, col) => Func::wrap(store, move |c: Caller<'_, CallData>, row: i32| {
            cell(c, (t, col), row)
        }),
        Import::Command(kind, _) => {
            let ty = import.signature();
            Func::new(store, ty, move |c, params, _| command(c, kind, params))
        }
    }
}
