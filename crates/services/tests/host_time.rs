//! The host's clock goes on when the device's is set back, and no service keeps another from being heard.

use game::{Event, Signal, SignalKind};
use services::{Service, ServiceHost};
use std::sync::{Arc, Mutex};

const HEARD: SignalKind = SignalKind::once("talker.heard");

/// Always has something to say, and notes what time it is told.
struct Talker {
    name: &'static str,
    id: u32,
    times: Arc<Mutex<Vec<u64>>>,
}

impl Service for Talker {
    fn name(&self) -> &'static str {
        self.name
    }

    fn handle(&mut self, _: &Event, _: u64) {}

    fn poll(&mut self, now_ms: u64) -> Option<Signal> {
        self.times.lock().unwrap().push(now_ms);
        Some(Signal {
            kind: HEARD,
            id: self.id,
            value: 0,
        })
    }
}

#[test]
fn a_clock_set_back_does_not_stop_time() {
    let times = Arc::default();
    let mut host = ServiceHost::new();
    host.add(Box::new(Talker {
        name: "talker",
        id: 0,
        times: Arc::clone(&times),
    }));
    for now_ms in [10_000, 10_500, 2_000, 2_700, 2_900] {
        host.next(now_ms);
    }
    let times = times.lock().unwrap();
    assert_eq!(*times, [10_000, 10_500, 10_500, 11_200, 11_400]);
}

#[test]
fn services_take_turns() {
    let mut host = ServiceHost::new();
    for (id, name) in [(1, "first"), (2, "second")] {
        host.add(Box::new(Talker {
            name,
            id,
            times: Arc::default(),
        }));
    }
    let said: Vec<u32> = (0..4).map(|_| host.next(0).unwrap().id).collect();
    assert_eq!(said, [1, 2, 1, 2]);
}
