//! `services::conformance::check` passes a service that keeps the rules and names the rule one breaks.

use game::{Event, Signal, SignalKind};
use services::{Service, conformance};
use std::collections::VecDeque;

const STATUS: SignalKind = SignalKind::status("demo.status");
const COUNT: SignalKind = SignalKind::state("demo.count");

struct Demo {
    name: &'static str,
    /// Answers requests it does not know.
    nosy: bool,
    /// Repeats its last answer forever.
    endless: bool,
    /// Has text for every key.
    chatty: bool,
    count: i64,
    out: VecDeque<Signal>,
}

fn demo(name: &'static str, first_status: i64) -> Demo {
    let status = |value| Signal {
        kind: STATUS,
        id: 0,
        value,
    };
    Demo {
        name,
        nosy: false,
        endless: false,
        chatty: false,
        count: 0,
        out: [status(first_status), status(1)].into(),
    }
}

impl Service for Demo {
    fn name(&self) -> &'static str {
        self.name
    }

    fn handle(&mut self, event: &Event, _: u64) {
        if event.kind == "ask.demo.count" || self.nosy {
            self.count += 1;
            self.out.push_back(Signal {
                kind: COUNT,
                id: 0,
                value: self.count,
            });
        }
    }

    fn poll(&mut self, _: u64) -> Option<Signal> {
        let signal = self.out.pop_front()?;
        if self.endless {
            self.out.push_back(signal);
        }
        Some(signal)
    }

    fn text(&self, _: &str, _: u32) -> Option<String> {
        self.chatty.then(String::new)
    }
}

const ASKS: [(&str, u32, i32); 2] = [("ask.demo.count", 0, 0); 2];

fn broken(demo: Demo) -> String {
    conformance::check(|| Box::new(demo), &ASKS).unwrap_err()
}

#[test]
fn a_good_service_passes_and_its_state_comes_back() {
    let book = conformance::check(|| Box::new(demo("demo", 0)), &ASKS).unwrap();
    assert_eq!(book.get(STATUS, 0), Some(1));
    assert_eq!(book.get(COUNT, 0), Some(2));
}

#[test]
fn a_bad_name_is_refused() {
    assert!(broken(demo("De.mo", 0)).contains("name"));
    assert!(broken(demo("", 0)).contains("name"));
}

#[test]
fn a_status_must_start_at_zero() {
    assert!(broken(demo("demo", 1)).contains("start at 0"));
}

#[test]
fn a_service_must_ignore_what_it_does_not_know() {
    let nosy = Demo {
        nosy: true,
        ..demo("demo", 0)
    };
    assert!(broken(nosy).contains("does not know"));
    let chatty = Demo {
        chatty: true,
        ..demo("demo", 0)
    };
    assert!(broken(chatty).contains("does not know"));
}

#[test]
fn a_service_must_come_to_rest() {
    let endless = Demo {
        endless: true,
        ..demo("demo", 0)
    };
    assert!(broken(endless).contains("in a row"));
}
