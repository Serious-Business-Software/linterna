//! The pretend platform is played through its own sheets, and the service with it keeps the rules of every service.

use game::progress::{Achievement, ScoreTable};
use game::social::{Asked, SocialOutcome};
use services::conformance;
use social::{
    Listing, NoSocial, Page, SocialAnswer, SocialBackend, SocialRequest, SocialService, TestSocial,
};

static GOALS: [Achievement; 1] = [Achievement::new("first_win", "First win", "")];
static TABLES: [ScoreTable; 2] = [
    ScoreTable::new("points", "Points", 5),
    ScoreTable::new("laps", "Laps", 5).lower_is_better(),
];

#[test]
fn the_service_with_it_keeps_the_rules_of_every_service() {
    let platform = TestSocial::new(&GOALS, &TABLES);
    platform.player_is(Some("Ann"));
    let make = || Box::new(SocialService::new(&TABLES, platform)) as Box<dyn services::Service>;
    conformance::check(make, &[(game::social::LOAD, 0, 1)]).unwrap();
}

/// Everything the platform says now.
fn answers(platform: &mut TestSocial) -> Vec<SocialAnswer> {
    std::iter::from_fn(|| platform.poll()).collect()
}

fn ended(asked: Asked, outcome: SocialOutcome) -> SocialAnswer {
    SocialAnswer::Ended { asked, outcome }
}

#[test]
fn its_sheets_ask_who_is_playing_and_show_a_board() {
    let mut platform = TestSocial::new(&GOALS, &TABLES);
    platform.begin(SocialRequest::SignIn);
    let sheet = platform.sheet().unwrap();
    assert_eq!(
        sheet.choices,
        ["Sign in as Ann", "Sign in as Bob", "Not now"]
    );
    platform.choose(2);
    let cancelled = ended(Asked::SignIn, SocialOutcome::Cancelled);
    assert!(answers(&mut platform).contains(&cancelled));
    platform.begin(SocialRequest::SignIn);
    platform.choose(1);
    assert!(answers(&mut platform).contains(&ended(Asked::SignIn, SocialOutcome::Done)));

    platform.enter("Ann", "laps", 40);
    platform.enter("Bob", "laps", 30);
    platform.enter("Bob", "laps", 90);
    platform.begin(SocialRequest::Show(Page::Board("laps".into())));
    let lines = platform.sheet().unwrap().lines;
    assert_eq!(lines[..2], ["1. Bob: 30", "2. Ann: 40"]);
    platform.choose(0);
    assert_eq!(platform.sheet().map(|s| s.title), None);
    assert_eq!(
        answers(&mut platform).last(),
        Some(&SocialAnswer::Covered(false))
    );
}

#[test]
fn friends_can_be_kept_private_and_a_platform_can_be_away() {
    let mut platform = TestSocial::new(&GOALS, &TABLES);
    platform.player_is(Some("Ann"));
    platform.private(true);
    let load = |ticket, listing| SocialRequest::Load { ticket, listing };
    let none = |ticket, why| SocialAnswer::Listed {
        ticket,
        rows: Err(why),
    };
    answers(&mut platform);
    platform.begin(load(1, Listing::FriendList));
    let denied = none(1, SocialOutcome::Denied);
    assert_eq!(answers(&mut platform), [denied]);
    platform.offline(true);
    platform.begin(load(2, Listing::Top("points".into())));
    let failed = none(2, SocialOutcome::Failed);
    assert_eq!(answers(&mut platform), [failed]);
    let mut none = NoSocial;
    assert!(matches!(none.poll(), Some(SocialAnswer::Unavailable(_))));
}
