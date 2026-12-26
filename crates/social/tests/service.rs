//! The service tells a game how things stand with its platform, answers every request once, and keeps text off the
//! simulation.

mod support;

use game::progress::ScoreTable;
use game::signal::SignalBook;
use game::social::{self as api, Asked, List, Screen, SocialOutcome, SocialResult};
use services::{Service, conformance};
use social::{Listing, NoSocial, Page, Player, Row, SocialAnswer, SocialRequest, SocialService};
use support::{Desk, Script};

static TABLES: [ScoreTable; 2] = [
    ScoreTable::new("points", "", 5),
    ScoreTable::new("laps", "", 5),
];

fn desk() -> Desk {
    let script = Script::default();
    Desk::new(script.clone(), SocialService::new(&TABLES, script))
}

/// A desk whose player is signed in.
fn signed_in() -> Desk {
    let mut desk = desk();
    desk.script.signs_in("ann");
    desk.run(7, 16);
    assert!(desk.game.signed_in());
    desk.script.asked();
    desk
}

fn ended(asked: Asked, outcome: SocialOutcome) -> SocialAnswer {
    SocialAnswer::Ended { asked, outcome }
}

fn result(asked: Asked, outcome: SocialOutcome) -> Option<SocialResult> {
    Some(SocialResult { asked, outcome })
}

fn row(name: &str, you: bool) -> Row {
    Row {
        rank: "1".into(),
        name: name.into(),
        score: "9".into(),
        you,
    }
}

fn listed(ticket: u32, name: &str) -> SocialAnswer {
    let rows = Ok(vec![row(name, false)]);
    SocialAnswer::Listed { ticket, rows }
}

#[test]
fn it_keeps_the_rules_of_every_service() {
    let asks = [
        (api::SIGN_IN, 0, 0),
        (api::SHOW, 0, 2),
        (api::LOAD, 9, 1),
        (api::LOAD, 0, 99),
    ];
    let status = |book: SignalBook| {
        let said = book.retell().filter(|s| s.kind == api::STATUS);
        said.last().map(|s| s.value)
    };
    let none = || Box::new(SocialService::new(&TABLES, NoSocial)) as Box<dyn Service>;
    assert_eq!(status(conformance::check(none, &asks).unwrap()), Some(3));
    let silent = || Box::new(SocialService::new(&TABLES, Script::default())) as Box<dyn Service>;
    assert_eq!(status(conformance::check(silent, &asks).unwrap()), Some(3));
    let script = Script::default();
    script.signs_in("ann");
    let one = || Box::new(SocialService::new(&TABLES, script)) as Box<dyn Service>;
    assert_eq!(status(conformance::check(one, &asks).unwrap()), Some(2));
}

#[test]
fn a_game_hears_who_is_there_and_can_sign_in() {
    let mut desk = desk();
    desk.script.say(SocialAnswer::Player(None));
    desk.run(7, 16);
    assert_eq!(desk.script.asked(), [SocialRequest::Start]);
    assert!(desk.game.available() && !desk.game.signed_in());

    desk.tick(16, |game, ctx| game.sign_in(ctx));
    assert_eq!(desk.script.asked(), [SocialRequest::SignIn]);
    desk.script.signs_in("ann");
    desk.script.say(ended(Asked::SignIn, SocialOutcome::Done));
    assert_eq!(desk.result(), result(Asked::SignIn, SocialOutcome::Done));
    assert!(desk.game.signed_in(), "the state comes before its result");
    let name = desk.service.text(api::PLAYER_NAME, 0);
    assert_eq!(name.as_deref(), Some("ann's name"));
}

#[test]
fn a_sign_in_or_a_list_without_an_answer_ends() {
    let mut desk = signed_in();
    desk.tick(16, |game, ctx| game.load(ctx, List::Top(0)));
    desk.run(3, 16);
    assert!(desk.game.busy());
    desk.run(1, 120_000);
    assert_eq!(desk.result(), result(Asked::Load, SocialOutcome::Failed));
    assert!(!desk.game.busy());
    desk.script.say(listed(1, "late"));
    desk.run(5, 16);
    assert_eq!(desk.game.rows(), 0, "nobody waits for it any more");

    desk.tick(16, |game, ctx| game.load(ctx, List::FriendList));
    desk.script.say(listed(1, "later still"));
    desk.run(5, 16);
    assert!(desk.game.busy() && desk.game.rows() == 0, "not this list");
}

#[test]
fn lists_are_rows_on_the_screen_and_a_count_in_the_game() {
    let mut desk = signed_in();
    desk.tick(16, |game, ctx| game.load(ctx, List::Around(1)));
    let around = Listing::Around("laps".into());
    let load = SocialRequest::Load {
        ticket: 1,
        listing: around,
    };
    assert_eq!(desk.script.asked(), [load]);
    let mut rows = vec![row("zed", false); 40];
    rows[3] = row("ann", true);
    desk.script.say(SocialAnswer::Listed {
        ticket: 1,
        rows: Ok(rows),
    });
    assert_eq!(desk.result(), result(Asked::Load, SocialOutcome::Done));
    assert_eq!((desk.game.rows(), desk.game.you()), (25, Some(3)));
    assert_eq!(desk.service.text(api::ROW_NAME, 3).as_deref(), Some("ann"));
    assert_eq!(desk.service.text(api::ROW_NAME, 25), None);

    desk.script.signs_in("bob");
    desk.run(4, 16);
    assert_eq!(desk.game.rows(), 0, "another player's list is gone");
    assert_eq!(desk.service.text(api::ROW_NAME, 3), None);
}

#[test]
fn a_list_that_comes_after_its_player_has_gone_is_shown_to_nobody() {
    let nobody = || SocialAnswer::Player(None);
    let bob = || {
        let (key, name) = ("bob".into(), "Bob".into());
        SocialAnswer::Player(Some(Player { key, name }))
    };
    for next in [bob(), nobody(), SocialAnswer::Guest] {
        let mut desk = signed_in();
        desk.tick(16, |game, ctx| game.load(ctx, List::FriendList));
        desk.script.signs_in("ann");
        desk.run(3, 16);
        assert!(desk.game.busy(), "the same player still waits for it");
        desk.script.say(next);
        assert_eq!(desk.result(), result(Asked::Load, SocialOutcome::Failed));
        desk.script.say(listed(1, "a friend of ann's"));
        desk.run(5, 16);
        assert!(!desk.game.busy());
        assert_eq!(desk.service.text(api::ROW_NAME, 0), None);

        desk.script.say(bob());
        desk.run(5, 16);
        desk.tick(16, |game, ctx| game.load(ctx, List::FriendList));
        desk.script.say(listed(1, "a friend of ann's"));
        desk.script.say(SocialAnswer::Listed {
            ticket: 1,
            rows: Err(SocialOutcome::Denied),
        });
        desk.run(5, 16);
        assert!(desk.game.busy(), "bob's own has not come");
        desk.script.say(listed(2, "a friend of bob's"));
        assert_eq!(desk.result(), result(Asked::Load, SocialOutcome::Done));
        let name = desk.service.text(api::ROW_NAME, 0);
        assert_eq!(name.as_deref(), Some("a friend of bob's"));
    }
}

#[test]
fn a_second_list_asked_for_too_early_fails_and_the_first_still_comes() {
    let mut desk = signed_in();
    for _ in 0..2 {
        desk.tick(16, |_, ctx| ctx.ask(api::LOAD, 0, 1));
    }
    assert_eq!(desk.result(), result(Asked::Load, SocialOutcome::Failed));
    assert_eq!(desk.script.asked().len(), 1);
    desk.script.say(listed(1, "zed"));
    desk.run(5, 16);
    assert_eq!(desk.game.rows(), 1);
}

#[test]
fn a_sign_in_goes_on_when_the_player_changes() {
    let mut desk = desk();
    desk.script.say(SocialAnswer::Player(None));
    desk.run(7, 16);
    desk.tick(16, |game, ctx| game.sign_in(ctx));
    desk.script.signs_in("ann");
    desk.run(5, 16);
    assert!(desk.game.busy() && desk.game.signed_in());
}

#[test]
fn a_screen_of_the_platform_covers_the_game_until_it_closes_or_the_platform_goes() {
    let mut desk = signed_in();
    desk.tick(16, |game, ctx| game.show(ctx, Screen::Board(0)));
    let page = Page::Board("points".into());
    assert_eq!(desk.script.asked(), [SocialRequest::Show(page)]);
    desk.script.say(SocialAnswer::Covered(true));
    desk.script.say(ended(Asked::Show, SocialOutcome::Done));
    assert_eq!(desk.result(), result(Asked::Show, SocialOutcome::Done));
    assert!(desk.game.covered());
    desk.script.say(SocialAnswer::Covered(false));
    desk.run(2, 16);
    assert!(!desk.game.covered());
    desk.script.say(SocialAnswer::Covered(true));
    desk.run(2, 16);
    desk.script.say(SocialAnswer::Unavailable("gone".into()));
    desk.run(3, 16);
    assert!(!desk.game.covered() && !desk.game.available());
}

#[test]
fn a_table_the_game_does_not_list_fails_without_asking() {
    let mut desk = signed_in();
    desk.tick(16, |game, ctx| game.show(ctx, Screen::Board(2)));
    assert_eq!(desk.result(), result(Asked::Show, SocialOutcome::Failed));
    desk.tick(16, |game, ctx| game.load(ctx, List::Friends(2)));
    assert_eq!(desk.result(), result(Asked::Load, SocialOutcome::Failed));
    assert!(!desk.game.busy());
    assert_eq!(desk.script.asked(), []);
}

#[test]
fn coming_back_asks_again_who_is_there() {
    let mut desk = signed_in();
    desk.service.resumed(desk.now_ms);
    assert_eq!(desk.script.asked(), [SocialRequest::Start]);
    desk.script.say(SocialAnswer::Player(None));
    desk.run(2, 16);
    assert!(!desk.game.signed_in());
}

#[test]
fn what_it_cannot_read_changes_nothing_and_is_logged_once() {
    let mut desk = signed_in();
    let before = desk.heard.len();
    for _ in 0..3 {
        desk.script.say(SocialAnswer::Unknown("activity".into()));
        desk.run(1, 16);
    }
    assert_eq!(desk.heard.len(), before);
    let problems = desk.service.problems();
    assert_eq!(problems, ["a message this engine can't read: activity"]);
}
