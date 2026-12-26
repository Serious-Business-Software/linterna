//! What a player earns reaches their platform, however long that takes, and nobody else's.

mod support;

use game::TickCtx;
use game::progress::{Achievement, ScoreTable};
use game::save::{MemoryStore, SaveStore};
use game::social::Social;
use services::Service;
use social::{Delivery, Earned, Player, SocialAnswer, SocialRequest, SocialService, Unsent};
use std::sync::{Arc, Mutex};
use support::{Desk, Script};

static GOALS: [Achievement; 2] = [
    Achievement::new("first_win", "", ""),
    Achievement::new("coins", "", "").target(10),
];
static TABLES: [ScoreTable; 1] = [ScoreTable::new("points", "", 5)];

/// Slots that outlive the service, as a folder does, and that can fail.
#[derive(Clone, Default)]
struct Folder {
    slots: Arc<Mutex<MemoryStore>>,
    broken: Arc<Mutex<bool>>,
}

impl Folder {
    fn check(&self) -> Result<(), String> {
        if *self.broken.lock().unwrap() {
            return Err("the disk is full".into());
        }
        Ok(())
    }
}

impl SaveStore for Folder {
    fn read(&self, slot: &str) -> Result<Option<String>, String> {
        self.check()?;
        self.slots.lock().unwrap().read(slot)
    }

    fn write(&mut self, slot: &str, text: &str) -> Result<(), String> {
        self.check()?;
        self.slots.lock().unwrap().write(slot, text)
    }

    fn remove(&mut self, slot: &str) -> Result<bool, String> {
        self.slots.lock().unwrap().remove(slot)
    }

    fn slots(&self) -> Result<Vec<String>, String> {
        self.slots.lock().unwrap().slots()
    }
}

/// The game started again with what is in `folder`.
fn start(folder: &Folder) -> Desk {
    let script = Script::default();
    let service = SocialService::new(&TABLES, script.clone());
    Desk::new(script, service.sending("g", &GOALS, folder.clone()))
}

fn signed_in(folder: &Folder, key: &str) -> Desk {
    let desk = start(folder);
    desk.script.signs_in(key);
    desk
}

/// Runs a few ticks and returns what was sent, as (ticket, player, thing).
fn sent(desk: &mut Desk) -> Vec<(u32, String, Unsent)> {
    desk.run(3, 16);
    let asked = desk.script.asked().into_iter();
    let only_sends = asked.filter_map(|request| match request {
        SocialRequest::Send {
            ticket,
            player,
            unsent,
        } => Some((ticket, player, unsent)),
        _ => None,
    });
    only_sends.collect()
}

fn answer(desk: &Desk, ticket: u32, delivery: Delivery) {
    desk.script.say(SocialAnswer::Sent { ticket, delivery });
}

/// Takes everything that is sent, for as long as something is, and returns it.
fn take_all(desk: &mut Desk) -> Vec<Unsent> {
    let mut all = Vec::new();
    while let [(ticket, _, thing)] = &sent(desk)[..] {
        answer(desk, *ticket, Delivery::Taken);
        all.push(thing.clone());
    }
    all
}

fn score(score: i32) -> Unsent {
    let table = "points".into();
    Unsent::Score { table, score }
}

fn first_win() -> Unsent {
    Unsent::Achievement {
        id: "first_win".into(),
        progress: 1,
        target: 1,
        done: true,
    }
}

fn earn(desk: &mut Desk, act: impl Fn(&mut TickCtx)) {
    desk.tick(16, |_: &mut Social, ctx| act(ctx));
}

#[test]
fn what_was_earned_signed_out_is_sent_after_a_restart_and_once() {
    let folder = Folder::default();
    let mut desk = start(&folder);
    desk.script.say(SocialAnswer::Player(None));
    earn(&mut desk, |ctx| ctx.unlock(0));
    earn(&mut desk, |ctx| ctx.submit_score(0, 40));
    earn(&mut desk, |ctx| ctx.submit_score(0, 70));
    assert_eq!(sent(&mut desk), []);

    let mut desk = signed_in(&folder, "ann");
    assert_eq!(take_all(&mut desk), [first_win(), score(70)]);
    let mut desk = signed_in(&folder, "ann");
    assert_eq!(take_all(&mut desk), []);
}

#[test]
fn one_that_is_not_answered_or_not_confirmed_is_sent_again() {
    let folder = Folder::default();
    let mut desk = signed_in(&folder, "ann");
    earn(&mut desk, |ctx| ctx.submit_score(0, 5));
    let first = sent(&mut desk);
    assert_eq!(first[0].2, score(5));
    assert_eq!(sent(&mut desk), [], "one at a time");
    desk.run(1, 30_000);
    assert_eq!(sent(&mut desk), [], "it waits first");
    desk.run(1, 5_000);
    let second = sent(&mut desk);
    assert_eq!(second[0].2, score(5));
    assert_ne!(second[0].0, first[0].0);
    answer(&desk, first[0].0, Delivery::Taken);
    desk.run(1, 30_000);
    desk.run(1, 60_000);
    assert_eq!(sent(&mut desk), [], "the late answer counted");

    // The game stopped before the platform answered.
    earn(&mut desk, |ctx| ctx.submit_score(0, 6));
    assert_eq!(sent(&mut desk).len(), 1);
    assert_eq!(take_all(&mut signed_in(&folder, "ann")), [score(6)]);
}

#[test]
fn it_waits_longer_each_time_and_starts_over_when_the_player_is_back() {
    let mut desk = signed_in(&Folder::default(), "ann");
    earn(&mut desk, |ctx| ctx.submit_score(0, 5));
    let mut waits = Vec::new();
    for _ in 0..4 {
        let ticket = sent(&mut desk)[0].0;
        answer(&desk, ticket, Delivery::Later("offline".into()));
        let mut seconds = 0;
        desk.run(1, 16);
        while desk.script.asked().is_empty() {
            desk.run(1, 1_000);
            seconds += 1;
        }
        waits.push(seconds);
        answer(&desk, ticket + 1, Delivery::Later("offline".into()));
        desk.run(1, 16);
        desk.service.resumed(desk.now_ms);
        desk.script.signs_in("ann");
        desk.script.asked();
    }
    assert_eq!(waits, [5; 4], "a return to the foreground starts over");
    let ticket = sent(&mut desk)[0].0;
    answer(&desk, ticket, Delivery::Later("offline".into()));
    let mut seconds = Vec::new();
    for n in 1..=3 {
        let since = desk.now_ms;
        desk.run(1, 16);
        while desk.script.asked().is_empty() {
            desk.run(1, 1_000);
        }
        seconds.push((desk.now_ms - since) / 1_000);
        answer(&desk, ticket + n, Delivery::Later("offline".into()));
    }
    assert!(
        seconds[0] < seconds[1] && seconds[1] < seconds[2],
        "{seconds:?}"
    );
    let problems = desk.service.problems();
    assert_eq!(problems, ["not sent yet: offline"], "logged once");
}

#[test]
fn a_refusal_is_logged_and_does_not_hold_up_the_rest() {
    let folder = Folder::default();
    let mut desk = signed_in(&folder, "ann");
    earn(&mut desk, |ctx| {
        ctx.unlock(0);
        ctx.submit_score(0, 5);
    });
    let ticket = sent(&mut desk)[0].0;
    answer(&desk, ticket, Delivery::Refused("no id is listed".into()));
    assert_eq!(take_all(&mut desk), [score(5)]);
    desk.run(5, 60_000);
    assert_eq!(sent(&mut desk), []);
    let problems = desk.service.problems();
    assert_eq!(
        problems,
        ["achievement first_win is not sent: no id is listed"]
    );
    let again = take_all(&mut signed_in(&folder, "ann"));
    assert_eq!(again, [first_win()], "the next start may have an id for it");
}

#[test]
fn one_players_score_never_goes_to_another() {
    let folder = Folder::default();
    let mut desk = signed_in(&folder, "ann");
    earn(&mut desk, |ctx| ctx.submit_score(0, 5));
    let anns = sent(&mut desk);
    assert_eq!(anns[0].1, "ann");
    desk.script.signs_in("bob");
    assert_eq!(sent(&mut desk), []);
    answer(&desk, anns[0].0, Delivery::Later("another player".into()));
    desk.run(1, 60_000);
    assert_eq!(sent(&mut desk), [], "bob earned nothing");
    earn(&mut desk, |ctx| ctx.submit_score(0, 9));
    let bobs = sent(&mut desk);
    assert_eq!((bobs[0].1.as_str(), &bobs[0].2), ("bob", &score(9)));
    answer(&desk, bobs[0].0, Delivery::Taken);

    desk.script.signs_in("ann");
    let again = sent(&mut desk);
    assert_eq!((again[0].1.as_str(), &again[0].2), ("ann", &score(5)));
}

#[test]
fn a_document_that_cannot_be_written_is_written_later_and_one_that_cannot_be_read_is_left() {
    let folder = Folder::default();
    let mut desk = start(&folder);
    desk.run(1, 16);
    *folder.broken.lock().unwrap() = true;
    earn(&mut desk, |ctx| ctx.submit_score(0, 5));
    desk.run(3, 16);
    assert!(desk.service.problems()[0].contains("the disk is full"));

    let mut other = start(&folder);
    earn(&mut other, |ctx| ctx.submit_score(0, 1));
    *folder.broken.lock().unwrap() = false;
    let slot = Earned::slot("g");
    other.run(3, 60_000);
    assert_eq!(folder.read(&slot).unwrap(), None, "it could not be read");
    desk.run(3, 60_000);
    assert!(folder.read(&slot).unwrap().is_some());
}

#[test]
fn nothing_written_or_logged_names_the_player() {
    let folder = Folder::default();
    let mut desk = start(&folder);
    let player = Player {
        key: "G:12345".into(),
        name: "Ann Smith".into(),
    };
    desk.script.say(SocialAnswer::Player(Some(player)));
    earn(&mut desk, |ctx| ctx.unlock(0));
    desk.run(3, 16);
    let text = folder.read(&Earned::slot("g")).unwrap().unwrap();
    let log = desk.service.problems().concat();
    for secret in ["12345", "Ann", "Smith"] {
        assert!(!text.contains(secret) && !log.contains(secret));
    }
}

#[test]
fn after_a_return_nothing_is_sent_until_the_platform_says_who_is_there() {
    let folder = Folder::default();
    let mut desk = signed_in(&folder, "ann");
    desk.run(7, 16);
    desk.service.resumed(desk.now_ms);
    earn(&mut desk, |ctx| ctx.submit_score(0, 5));
    assert_eq!(sent(&mut desk), []);
    desk.script.signs_in("bob");
    let bobs = sent(&mut desk);
    assert_eq!((bobs[0].1.as_str(), &bobs[0].2), ("bob", &score(5)));
}

#[test]
fn when_nobody_can_say_who_is_there_what_is_earned_waits_for_the_next_answer() {
    let mut desk = signed_in(&Folder::default(), "ann");
    desk.run(7, 16);
    // A sign-in that worked, after which the platform could not say whose it was.
    let gone = || SocialAnswer::Unavailable("status 8".into());
    desk.script.say(gone());
    earn(&mut desk, |ctx| ctx.submit_score(0, 5));
    desk.script.say(gone());
    earn(&mut desk, |ctx| ctx.submit_score(0, 7));
    assert_eq!(sent(&mut desk), []);
    desk.script.signs_in("bob");
    let bobs = sent(&mut desk);
    assert_eq!((bobs[0].1.as_str(), &bobs[0].2), ("bob", &score(7)));

    desk.script.say(gone());
    earn(&mut desk, |ctx| ctx.submit_score(0, 90));
    desk.script.say(gone());
    desk.script.say(SocialAnswer::Guest);
    desk.run(3, 16);
    desk.script.signs_in("ann");
    assert_eq!(sent(&mut desk), [], "it was the guest's");
}

#[test]
fn what_a_guest_earns_is_not_sent() {
    let mut desk = start(&Folder::default());
    desk.script.say(SocialAnswer::Guest);
    desk.run(7, 16);
    assert!(desk.game.available() && !desk.game.signed_in());
    earn(&mut desk, |ctx| ctx.submit_score(0, 5));
    desk.script.signs_in("ann");
    assert_eq!(sent(&mut desk), []);
}

#[test]
fn progress_is_sent_now_and_then_and_an_unlock_at_once() {
    let mut desk = signed_in(&Folder::default(), "ann");
    let coins = |progress, done| Unsent::Achievement {
        id: "coins".into(),
        progress,
        target: 10,
        done,
    };
    earn(&mut desk, |ctx| ctx.add_progress(1, 1));
    assert_eq!(take_all(&mut desk), [coins(1, false)]);
    earn(&mut desk, |ctx| ctx.add_progress(1, 1));
    earn(&mut desk, |ctx| ctx.add_progress(1, 1));
    assert_eq!(take_all(&mut desk), []);
    desk.run(1, 10_000);
    assert_eq!(take_all(&mut desk), [coins(3, false)]);
    earn(&mut desk, |ctx| ctx.add_progress(1, 7));
    assert_eq!(take_all(&mut desk), [coins(10, true)]);
}
