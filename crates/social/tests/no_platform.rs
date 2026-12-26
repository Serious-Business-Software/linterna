//! A build without a platform says so, and never pretends that something was sent.

use game::progress::{Achievement, Report};
use social::{Earned, NoSocial, SocialAnswer, SocialBackend, SocialRequest};

#[test]
fn everything_is_unavailable() {
    let mut earned = Earned::default();
    earned.signed_in("ann");
    let goals = [Achievement::new("first_win", "", "")];
    earned.record(Report::Unlock { achievement: 0 }, &goals, &[]);
    let unsent = earned.unsent(&goals, &[]).remove(0);
    let mut platform: Box<dyn SocialBackend> = Box::new(NoSocial);
    assert_eq!(platform.id(), "none");
    assert_eq!(platform.sheet(), None);
    platform.choose(0);
    let send = SocialRequest::Send {
        ticket: 1,
        player: "ann".into(),
        unsent,
    };
    for request in [SocialRequest::Start, SocialRequest::SignIn, send] {
        platform.begin(request);
        let answer = platform.poll();
        assert!(
            matches!(answer, Some(SocialAnswer::Unavailable(_))),
            "{answer:?}"
        );
    }
}
