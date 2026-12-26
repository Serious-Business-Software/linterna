//! The document lives in a slot of its own, starts once from the device's own record, and a damaged one is set aside.

use game::progress::{Achievement, Report, ScoreTable};
use game::save::{MemoryStore, SaveStore};
use social::{Earned, Unsent};

const GOALS: [Achievement; 2] = [
    Achievement::new("first_win", "", ""),
    Achievement::new("coins", "", "").target(10),
];
const TABLES: [ScoreTable; 2] = [
    ScoreTable::new("points", "", 5),
    ScoreTable::new("laps", "", 5).lower_is_better(),
];
const DEVICE: &str = r#"{"achievements":{"first_win":{"unlocked":true,"progress":0},"coins":{"unlocked":false,"progress":4}},
    "scores":{"points":[{"score":80,"entry":1},{"score":70,"entry":0}],"laps":[{"score":30,"entry":2}]},"next_entry":3}"#;

fn unsent(earned: &Earned) -> Vec<Unsent> {
    earned.unsent(&GOALS, &TABLES)
}

#[test]
fn it_starts_once_from_the_devices_own_record() {
    let mut slots = MemoryStore::default();
    slots.write("linterna-progress", DEVICE).unwrap();
    let (mut earned, problem) = Earned::load(&mut slots, "Coin Rush", &TABLES).unwrap();
    assert_eq!(problem, None);
    earned.record(
        Report::Score {
            table: 1,
            score: 40,
        },
        &GOALS,
        &TABLES,
    );
    let more = Report::AddProgress {
        achievement: 1,
        amount: 1,
    };
    earned.record(more, &GOALS, &TABLES);
    earned.signed_in("ann");
    let goal = |id: &str, progress, target, done| Unsent::Achievement {
        id: id.into(),
        progress,
        target,
        done,
    };
    let score = |table: &str, score| Unsent::Score {
        table: table.into(),
        score,
    };
    let before = [
        goal("first_win", 1, 1, true),
        goal("coins", 5, 10, false),
        score("points", 80),
        score("laps", 30),
    ];
    assert_eq!(unsent(&earned), before);
    before.iter().for_each(|sent| earned.taken("ann", sent));
    earned.save(&mut slots, "Coin Rush").unwrap();
    assert_eq!(Earned::slot("Coin Rush"), "linterna-social-Coin_Rush");

    let (mut again, _) = Earned::load(&mut slots, "Coin Rush", &TABLES).unwrap();
    again.signed_in("ann");
    assert_eq!(unsent(&again), []);
    again.signed_in("bob");
    assert_eq!(unsent(&again), [], "nor by anybody else");
}

#[test]
fn the_devices_record_goes_to_one_player_only_and_waits_through_a_guest() {
    let mut slots = MemoryStore::default();
    slots.write("linterna-progress", DEVICE).unwrap();
    let load = |slots: &mut MemoryStore| Earned::load(slots, "g", &TABLES).unwrap().0;
    let mut earned = load(&mut slots);
    earned.guest();
    earned.signed_in("ann");
    assert_eq!(
        unsent(&earned).len(),
        4,
        "a guest leaves it for the first player"
    );
    earned.guest();
    earned.signed_in("bob");
    assert_eq!(unsent(&earned), []);

    let mut earned = load(&mut slots);
    earned.ask_again();
    earned.signed_in("ann");
    earned.guest();
    earned.save(&mut slots, "g").unwrap();
    let mut again = load(&mut slots);
    again.signed_in("bob");
    assert_eq!(unsent(&again), [], "nor after a restart");
}

#[test]
fn a_damaged_document_is_set_aside_and_gives_nobody_the_devices_record() {
    let mut slots = MemoryStore::default();
    slots.write("linterna-progress", DEVICE).unwrap();
    let slot = Earned::slot("g");
    slots.write(&slot, "{\"players\":[").unwrap();
    let (mut earned, problem) = Earned::load(&mut slots, "g", &TABLES).unwrap();
    earned.signed_in("ann");
    assert_eq!(unsent(&earned), []);
    assert!(problem.unwrap().contains("set aside"));
    let aside = slots.read(&format!("{slot}-unreadable")).unwrap();
    assert_eq!(aside.as_deref(), Some("{\"players\":["));
}
