//! A host tells every service about the achievements and scores a tick reported, beside the requests it carries to
//! the one service they name.

use game::progress::Report;
use game::{Event, Signal, TickCtx};
use services::{Service, ServiceHost};
use std::sync::{Arc, Mutex};

type Heard = Arc<Mutex<Vec<(&'static str, String, u64)>>>;

struct Listener(&'static str, Heard);

impl Service for Listener {
    fn name(&self) -> &'static str {
        self.0
    }

    fn handle(&mut self, event: &Event, now_ms: u64) {
        self.note(event.kind.into(), now_ms);
    }

    fn report(&mut self, report: Report, now_ms: u64) {
        self.note(format!("{report:?}"), now_ms);
    }

    fn poll(&mut self, _: u64) -> Option<Signal> {
        None
    }
}

impl Listener {
    fn note(&self, what: String, now_ms: u64) {
        self.1.lock().unwrap().push((self.0, what, now_ms));
    }
}

/// Listens to nothing but its own requests, as every service written before reports existed.
struct Deaf;

impl Service for Deaf {
    fn name(&self) -> &'static str {
        "deaf"
    }

    fn handle(&mut self, _: &Event, _: u64) {
        panic!("nothing was asked of it");
    }

    fn poll(&mut self, _: u64) -> Option<Signal> {
        None
    }
}

#[test]
fn every_service_hears_every_report_and_only_its_own_requests() {
    let heard = Heard::default();
    let mut host = ServiceHost::new();
    host.add(Box::new(Listener("one", heard.clone())));
    host.add(Box::new(Deaf));
    host.add(Box::new(Listener("two", heard.clone())));
    let mut ctx = TickCtx::new(1, 0);
    ctx.unlock(3);
    ctx.ask("ask.two.thing", 0, 0);
    ctx.submit_score(1, -5);
    ctx.emit("jump", 0, 0);
    ctx.add_progress(2, 7);
    host.events(ctx.events(), 40);

    let unlock = format!("{:?}", Report::Unlock { achievement: 3 });
    let score = format!(
        "{:?}",
        Report::Score {
            table: 1,
            score: -5
        }
    );
    let add = Report::AddProgress {
        achievement: 2,
        amount: 7,
    };
    let add = format!("{add:?}");
    let expected = [
        ("one", unlock.clone()),
        ("two", unlock),
        ("two", "ask.two.thing".into()),
        ("one", score.clone()),
        ("two", score),
        ("one", add.clone()),
        ("two", add),
    ];
    assert_eq!(
        *heard.lock().unwrap(),
        expected.map(|(who, what)| (who, what, 40))
    );
}
