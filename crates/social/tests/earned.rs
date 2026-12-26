//! The document of what was earned: nothing is lost before the platform has it, and no player gets another's.

use game::progress::{Achievement, Report, ScoreTable};
use social::{Earned, Unsent};

const GOALS: [Achievement; 3] = [
    Achievement::new("first_win", "", ""),
    Achievement::new("coins", "", "").target(10),
    Achievement::new("miles", "", "").target(100),
];
const TABLES: [ScoreTable; 2] = [
    ScoreTable::new("points", "", 5),
    ScoreTable::new("laps", "", 5).lower_is_better(),
];

fn record(earned: &mut Earned, report: Report) -> bool {
    earned.record(report, &GOALS, &TABLES)
}

fn unsent(earned: &Earned) -> Vec<Unsent> {
    earned.unsent(&GOALS, &TABLES)
}

fn goal(id: &str, progress: u32, target: u32, done: bool) -> Unsent {
    Unsent::Achievement {
        id: id.into(),
        progress,
        target,
        done,
    }
}

fn score(table: &str, score: i32) -> Unsent {
    Unsent::Score {
        table: table.into(),
        score,
    }
}

/// The document of a player who is signed in.
fn ann() -> Earned {
    let mut earned = Earned::default();
    earned.signed_in("ann");
    earned
}

fn add(amount: u32) -> Report {
    Report::AddProgress {
        achievement: 1,
        amount,
    }
}

fn unlock(achievement: u32) -> Report {
    Report::Unlock { achievement }
}

fn points(score: i32) -> Report {
    Report::Score { table: 0, score }
}

#[test]
fn what_was_taken_is_not_sent_again_and_what_came_since_is() {
    let mut earned = ann();
    assert!(record(&mut earned, unlock(0)));
    assert!(!record(&mut earned, unlock(0)));
    assert!(record(&mut earned, add(4)));
    let first = [goal("first_win", 1, 1, true), goal("coins", 4, 10, false)];
    assert_eq!(unsent(&earned), first);
    record(&mut earned, add(3));
    first.iter().for_each(|sent| earned.taken("ann", sent));
    assert_eq!(unsent(&earned), [goal("coins", 7, 10, false)]);
    record(&mut earned, add(30));
    assert_eq!(unsent(&earned), [goal("coins", 10, 10, true)]);
    earned.taken("ann", &goal("coins", 10, 10, true));
    record(&mut earned, add(1));
    assert_eq!(unsent(&earned), []);
}

#[test]
fn a_worse_score_is_sent_unless_a_better_one_still_waits() {
    let mut earned = ann();
    record(&mut earned, points(50));
    assert!(!record(&mut earned, points(20)), "50 is still to be sent");
    assert_eq!(unsent(&earned), [score("points", 50)]);
    earned.taken("ann", &score("points", 50));
    assert!(record(&mut earned, points(20)));
    assert_eq!(unsent(&earned), [score("points", 20)]);
    record(&mut earned, points(90));
    earned.taken("ann", &score("points", 20));
    assert_eq!(unsent(&earned), [score("points", 90)]);
    for lap in [70, 60, 65] {
        record(
            &mut earned,
            Report::Score {
                table: 1,
                score: lap,
            },
        );
    }
    assert_eq!(unsent(&earned)[1], score("laps", 60));
}

#[test]
fn reports_that_name_nothing_the_game_lists_change_nothing() {
    let mut earned = ann();
    let progress = Report::Progress {
        achievement: 0,
        value: 3,
    };
    assert!(!record(&mut earned, unlock(3)));
    assert!(!record(&mut earned, Report::Score { table: 2, score: 1 }));
    assert!(!record(&mut earned, progress), "it has no target");
    assert_eq!(unsent(&earned), []);
}

#[test]
fn each_player_has_their_own_and_what_is_earned_signed_out_is_the_last_ones() {
    let mut earned = ann();
    record(&mut earned, points(5));
    earned.signed_in("bob");
    assert_eq!(unsent(&earned), []);
    record(&mut earned, points(7));
    earned.signed_out();
    record(&mut earned, points(9));
    assert_eq!(unsent(&earned), [score("points", 9)]);
    earned.taken("ann", &score("points", 9));
    earned.signed_in("ann");
    assert_eq!(unsent(&earned), [score("points", 5)]);
    earned.taken("bob", &score("points", 9));
    earned.signed_in("bob");
    assert_eq!(unsent(&earned), [], "taken while ann was there");
}

#[test]
fn what_is_earned_before_it_is_known_who_is_there_waits_for_the_answer() {
    let mut earned = Earned::default();
    record(&mut earned, add(2));
    earned.signed_out();
    record(&mut earned, add(2));
    assert_eq!(unsent(&earned), [], "nobody ever signed in");
    earned.signed_in("ann");
    assert_eq!(unsent(&earned), [goal("coins", 4, 10, false)]);

    earned.ask_again();
    assert_eq!(unsent(&earned), [], "it may be somebody else");
    record(&mut earned, add(3));
    record(&mut earned, points(8));
    earned.signed_in("bob");
    let bobs = [goal("coins", 3, 10, false), score("points", 8)];
    assert_eq!(unsent(&earned), bobs);

    earned.ask_again();
    record(&mut earned, add(5));
    record(&mut earned, points(6));
    earned.signed_in("bob");
    let bobs = [goal("coins", 8, 10, false), score("points", 8)];
    assert_eq!(unsent(&earned), bobs, "added to what bob had");

    earned.ask_again();
    record(&mut earned, add(5));
    earned.signed_in("bob");
    assert_eq!(unsent(&earned)[0], goal("coins", 10, 10, true));
}

#[test]
fn a_guest_gets_nothing_and_leaves_nothing() {
    let mut earned = ann();
    record(&mut earned, points(5));
    earned.guest();
    assert!(!record(&mut earned, points(50)));
    earned.ask_again();
    record(&mut earned, points(60));
    earned.guest();
    assert_eq!(unsent(&earned), []);
    earned.signed_in("ann");
    assert_eq!(unsent(&earned), [score("points", 5)]);
}

#[test]
fn eight_players_are_kept_and_any_with_something_to_send_and_never_by_name() {
    let mut earned = Earned::default();
    for player in 0..12 {
        let key = format!("player-{player}");
        earned.signed_in(&key);
        record(&mut earned, unlock(0));
        if player != 1 {
            earned.taken(&key, &goal("first_win", 1, 1, true));
        }
    }
    let text = serde_json::to_string(&earned).unwrap();
    assert!(!text.contains("player-"), "{text}");
    assert_eq!(text.matches("\"player\"").count(), 9 + 1, "and what waits");
    earned.signed_in("player-1");
    assert_eq!(unsent(&earned), [goal("first_win", 1, 1, true)]);
}

#[test]
fn a_guest_leaves_what_waited_before_they_came() {
    let mut earned = Earned::default();
    record(&mut earned, points(5));
    earned.ask_again();
    record(&mut earned, points(60));
    earned.guest();
    earned.signed_in("ann");
    assert_eq!(unsent(&earned), [score("points", 5)]);
}

#[test]
fn what_a_player_took_is_gone_when_a_guest_and_then_another_player_come() {
    let mut earned = Earned::default();
    record(&mut earned, points(5));
    earned.ask_again();
    earned.signed_in("ann");
    earned.guest();
    earned.signed_in("bob");
    assert_eq!(unsent(&earned), []);
    earned.signed_in("ann");
    assert_eq!(unsent(&earned), [score("points", 5)]);
}

#[test]
fn what_waits_for_a_first_player_goes_on_waiting_through_a_sign_out_and_guests() {
    let mut earned = Earned::default();
    record(&mut earned, points(5));
    earned.ask_again();
    earned.signed_out();
    for _ in 0..2 {
        earned.guest();
    }
    earned.signed_in("ann");
    assert_eq!(unsent(&earned), [score("points", 5)]);
}

#[test]
fn asking_twice_without_an_answer_keeps_what_waited_before_the_first() {
    let mut earned = Earned::default();
    record(&mut earned, points(5));
    earned.ask_again();
    record(&mut earned, points(60));
    earned.ask_again();
    earned.guest();
    earned.signed_in("ann");
    assert_eq!(
        unsent(&earned),
        [score("points", 5)],
        "60 may be the guest's"
    );
}

#[test]
fn a_finished_achievement_is_sent_as_its_full_target() {
    let mut earned = ann();
    record(&mut earned, unlock(1));
    let raised = [GOALS[0], Achievement::new("coins", "", "").target(20)];
    let all = earned.unsent(&raised, &TABLES);
    assert_eq!(all, [goal("coins", 20, 20, true)]);
}
