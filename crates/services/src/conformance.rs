//! What every [`Service`] must keep to, so a host and a game can rely on it. A service's own test calls [`check`].

use crate::Service;
use game::signal::SignalBook;
use game::{Event, SignalKind};
use std::collections::BTreeSet;

/// How many answers in a row count as a service that never stops talking.
const ENDLESS: usize = 10_000;

/// Runs a fresh service from `make` through its rules and through each request in `asks` (kind, id, value), with
/// the clock moving a second between polls. Returns what the service has said about itself at the end, or the
/// first rule it broke.
pub fn check(
    make: impl FnOnce() -> Box<dyn Service>,
    asks: &[(&'static str, u32, i32)],
) -> Result<SignalBook, String> {
    let mut service = make();
    let name = service.name();
    let plain = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_';
    if name.is_empty() || !name.bytes().all(plain) {
        return Err(format!(
            "the name {name:?} must be lower-case letters, digits and `_`"
        ));
    }
    if service.text(&format!("{name}.no_such_text"), 0).is_some() {
        return Err("it has text for a key it does not know".into());
    }
    let (mut now_ms, mut book, mut met) = (0, SignalBook::default(), BTreeSet::new());
    settle(&mut *service, &mut now_ms, &mut book, &mut met)?;
    let unknown = Event {
        kind: "ask.no_such_service.no_such_request",
        id: u32::MAX,
        value: i32::MIN,
    };
    service.handle(&unknown, now_ms);
    if let Some(signal) = service.poll(now_ms) {
        return Err(format!(
            "it answered a request it does not know: {signal:?}"
        ));
    }
    for &(kind, id, value) in asks {
        service.handle(&Event { kind, id, value }, now_ms);
        settle(&mut *service, &mut now_ms, &mut book, &mut met)
            .map_err(|why| format!("after {kind}: {why}"))?;
    }
    Ok(book)
}

/// Takes answers until the service has had nothing to say for a minute.
fn settle(
    service: &mut dyn Service,
    now_ms: &mut u64,
    book: &mut SignalBook,
    met: &mut BTreeSet<SignalKind>,
) -> Result<(), String> {
    let (mut quiet, mut said) = (0, 0);
    while quiet < 60 {
        *now_ms += 1000;
        let Some(signal) = service.poll(*now_ms) else {
            quiet += 1;
            continue;
        };
        (quiet, said) = (0, said + 1);
        if met.insert(signal.kind) && signal.kind.is_status() && signal.value != 0 {
            return Err(format!("its status must start at 0, not {}", signal.value));
        }
        if said == ENDLESS {
            return Err(format!("it said {ENDLESS} things in a row"));
        }
        book.note(signal);
    }
    Ok(())
}
