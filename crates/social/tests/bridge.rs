//! The messages a platform's leaderboard code and the engine exchange: every request has one JSON form, recorded
//! answers parse to what they say, and one that can't be read changes nothing and names nobody.

use game::social::{Asked, SocialOutcome};
use services::Link;
use social::bridge::BridgeSocial;
use social::{
    Delivery, Listing, Page, Player, Row, SocialAnswer, SocialBackend, SocialRequest, Unsent,
};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
struct Wire {
    sent: Arc<Mutex<Vec<String>>>,
    coming: Arc<Mutex<VecDeque<String>>>,
}

impl Link for Wire {
    fn name(&self) -> &'static str {
        "game-center"
    }

    fn send(&mut self, message: String) {
        self.sent.lock().unwrap().push(message);
    }

    fn receive(&mut self) -> Option<String> {
        self.coming.lock().unwrap().pop_front()
    }
}

fn heard(message: &str) -> SocialAnswer {
    let wire = Wire::default();
    wire.coming.lock().unwrap().push_back(message.into());
    BridgeSocial::new(wire).poll().unwrap()
}

#[test]
fn every_request_has_one_json_form() {
    let wire = Wire::default();
    let mut platform = BridgeSocial::new(wire.clone());
    assert_eq!(platform.id(), "game-center");
    let points = || String::from("points");
    let send = |ticket, unsent| SocialRequest::Send {
        ticket,
        player: "G:1".into(),
        unsent,
    };
    let achievement = Unsent::Achievement {
        id: "coins".into(),
        progress: 3,
        target: 10,
        done: false,
    };
    let score = Unsent::Score {
        table: points(),
        score: -5,
    };
    let load = |listing| SocialRequest::Load { ticket: 3, listing };
    for request in [
        SocialRequest::Start,
        SocialRequest::SignIn,
        send(1, achievement),
        send(2, score),
        SocialRequest::Show(Page::Boards),
        SocialRequest::Show(Page::Board(points())),
        SocialRequest::Show(Page::Achievements),
        SocialRequest::Show(Page::Friends),
        load(Listing::Top(points())),
        load(Listing::Around(points())),
        load(Listing::Friends(points())),
        load(Listing::FriendList),
    ] {
        platform.begin(request);
    }
    let sent = wire.sent.lock().unwrap();
    let expected = [
        r#""start""#,
        r#""sign_in""#,
        r#"{"achievement":{"ticket":1,"player":"G:1","id":"coins","progress":3,"target":10,"done":false}}"#,
        r#"{"score":{"ticket":2,"player":"G:1","table":"points","score":-5}}"#,
        r#"{"show":{"screen":"boards"}}"#,
        r#"{"show":{"screen":"board","table":"points"}}"#,
        r#"{"show":{"screen":"achievements"}}"#,
        r#"{"show":{"screen":"friends"}}"#,
        r#"{"load":{"ticket":3,"list":"top","table":"points"}}"#,
        r#"{"load":{"ticket":3,"list":"around","table":"points"}}"#,
        r#"{"load":{"ticket":3,"list":"friends","table":"points"}}"#,
        r#"{"load":{"ticket":3,"list":"friend_list"}}"#,
    ];
    assert_eq!(*sent, expected);
}

#[test]
fn recorded_answers_say_what_they_say() {
    let player = Player {
        key: "G:1".into(),
        name: "Ann".into(),
    };
    let sent = |delivery| SocialAnswer::Sent {
        ticket: 4,
        delivery,
    };
    let row = |name: &str, you| Row {
        rank: "1".into(),
        name: name.into(),
        score: "1,200".into(),
        you,
    };
    let ended = |asked, outcome| SocialAnswer::Ended { asked, outcome };
    let listed = |rows| SocialAnswer::Listed { ticket: 3, rows };
    for (message, answer) in [
        (r#""signed_out""#, SocialAnswer::Player(None)),
        (r#""guest""#, SocialAnswer::Guest),
        (
            r#"{"player":{"key":"G:1","name":"Ann","later":[1]}}"#,
            SocialAnswer::Player(Some(player)),
        ),
        (r#"{"taken":4}"#, sent(Delivery::Taken)),
        (
            r#"{"later":{"ticket":4,"why":"GKError 3"}}"#,
            sent(Delivery::Later("GKError 3".into())),
        ),
        (
            r#"{"refused":{"ticket":4,"why":"no id"}}"#,
            sent(Delivery::Refused("no id".into())),
        ),
        (
            r#"{"rows":{"ticket":3,"rows":[{"rank":"1","name":"Ann","score":"1,200","you":true},{"rank":"1","name":"Bob","score":"1,200"}]}}"#,
            listed(Ok(vec![row("Ann", true), row("Bob", false)])),
        ),
        (r#"{"covered":true}"#, SocialAnswer::Covered(true)),
        (
            r#"{"ended":{"asked":"sign_in","outcome":"in_settings"}}"#,
            ended(Asked::SignIn, SocialOutcome::InSettings),
        ),
        (
            r#"{"no_rows":{"ticket":3,"outcome":"denied"}}"#,
            listed(Err(SocialOutcome::Denied)),
        ),
        (
            r#"{"unavailable":"no app id"}"#,
            SocialAnswer::Unavailable("no app id".into()),
        ),
    ] {
        assert_eq!(heard(message), answer, "{message}");
    }
}

#[test]
fn one_that_cannot_be_read_is_named_by_its_first_key_only() {
    for (message, what) in [
        (r#"{"activity":{"name":"Ann"}}"#, "activity"),
        (r#"{"player":{"key":["G:1"],"name":"Ann"}}"#, "player"),
        (r#""Ann""#, "not an object"),
        (r#"{"rows":[{"name":"Ann""#, "not an object"),
        (r#"{"rows":[{"name":"Ann"}]}"#, "rows"),
        ("", "not an object"),
    ] {
        assert_eq!(heard(message), SocialAnswer::Unknown(what.into()));
    }
}
