//! `ServiceHost` carries a tick's requests to the services they name and gives back at most one answer a tick,
//! repeating what a session that started later has missed.

use game::{Event, Signal, SignalKind};
use services::{Service, ServiceHost};
use std::collections::VecDeque;

const STATUS: SignalKind = SignalKind::status("echo.status");
const TOTAL: SignalKind = SignalKind::state("echo.total");
const HEARD: SignalKind = SignalKind::once("echo.heard");

/// Adds up the values it is asked with, and answers with the total and then the news of what it heard.
struct Echo {
    name: &'static str,
    total: i64,
    out: VecDeque<Signal>,
    problems: Vec<String>,
}

fn say(kind: SignalKind, value: i64) -> Signal {
    Signal { kind, id: 0, value }
}

fn echo(name: &'static str) -> Box<Echo> {
    Box::new(Echo {
        name,
        total: 0,
        out: [say(STATUS, 0), say(STATUS, 1)].into(),
        problems: vec!["too loud".into()],
    })
}

impl Service for Echo {
    fn name(&self) -> &'static str {
        self.name
    }

    fn handle(&mut self, event: &Event, now_ms: u64) {
        self.total += i64::from(event.value);
        self.out.push_back(say(TOTAL, self.total));
        self.out.push_back(say(HEARD, now_ms as i64));
    }

    fn poll(&mut self, _: u64) -> Option<Signal> {
        self.out.pop_front()
    }

    fn resumed(&mut self, now_ms: u64) {
        self.out.push_back(say(HEARD, -(now_ms as i64)));
    }

    fn problems(&mut self) -> Vec<String> {
        std::mem::take(&mut self.problems)
    }

    fn text(&self, key: &str, id: u32) -> Option<String> {
        (key == "echo.word").then(|| format!("{}{id}", self.name))
    }
}

fn ask(kind: &'static str, value: i32) -> Event {
    Event { kind, id: 0, value }
}

fn drain(host: &mut ServiceHost) -> Vec<Signal> {
    std::iter::from_fn(|| host.next(0)).collect()
}

fn with_echo() -> ServiceHost {
    let mut host = ServiceHost::new();
    host.add(echo("echo"));
    host
}

#[test]
fn requests_reach_the_service_they_name_and_no_other() {
    let mut host = with_echo();
    drain(&mut host);
    host.events(
        &[
            ask("ask.echo.add", 2),
            ask("ask.echo", 3),
            ask("ask.echoes.add", 100),
            ask("echo.add", 100),
            ask("ask.", 100),
            ask("achievement", 100),
        ],
        7,
    );
    assert_eq!(
        drain(&mut host),
        [say(TOTAL, 2), say(HEARD, 7), say(TOTAL, 5), say(HEARD, 7),]
    );
}

#[test]
fn a_session_that_starts_again_hears_the_state_and_not_the_news() {
    let mut host = with_echo();
    host.events(&[ask("ask.echo.add", 4)], 0);
    drain(&mut host);
    host.restarted();
    // Asked for while the state is repeated: it waits its turn.
    host.events(&[ask("ask.echo.add", 1)], 9);
    assert_eq!(
        drain(&mut host),
        [
            say(STATUS, 0),
            say(TOTAL, 4),
            say(STATUS, 1),
            say(TOTAL, 5),
            say(HEARD, 9),
        ]
    );
}

#[test]
fn restarting_halfway_through_repeating_starts_from_the_top() {
    let mut host = with_echo();
    drain(&mut host);
    host.restarted();
    assert_eq!(host.next(0), Some(say(STATUS, 0)));
    host.restarted();
    assert_eq!(drain(&mut host), [say(STATUS, 0), say(STATUS, 1)]);
}

#[test]
fn a_host_without_services_says_nothing() {
    let mut host = ServiceHost::new();
    assert!(host.is_empty());
    host.events(&[ask("ask.echo.add", 1)], 0);
    host.restarted();
    assert_eq!(host.next(0), None);
    assert_eq!(host.text("echo.word", 1), None);
}

#[test]
fn text_comes_from_the_service_the_key_names() {
    let mut host = with_echo();
    host.add(echo("other"));
    assert_eq!(host.text("echo.word", 3).as_deref(), Some("echo3"));
    assert_eq!(host.text("other.word", 3), None);
    assert_eq!(host.text("echo.nothing", 3), None);
    assert_eq!(host.text("nobody.word", 3), None);
}

#[test]
fn a_service_added_again_replaces_the_first() {
    let mut host = with_echo();
    host.events(&[ask("ask.echo.add", 4)], 0);
    host.add(echo("echo"));
    assert_eq!(drain(&mut host), [say(STATUS, 0), say(STATUS, 1)]);
}

#[test]
fn services_hear_that_the_app_is_back_and_their_clock_never_goes_back() {
    let mut host = with_echo();
    drain(&mut host);
    host.resumed(50);
    host.events(&[ask("ask.echo.add", 1)], 20);
    assert_eq!(
        drain(&mut host),
        [say(HEARD, -50), say(TOTAL, 1), say(HEARD, 50),]
    );
}

#[test]
fn problems_name_the_service_and_are_told_once() {
    let mut host = with_echo();
    host.add(echo("other"));
    assert_eq!(host.problems(), ["echo: too loud", "other: too loud"]);
    assert!(host.problems().is_empty());
}
