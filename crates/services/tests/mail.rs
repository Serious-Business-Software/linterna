//! Messages from platform code wait for the engine, each service's apart from the others' (GS-18).

use services::Mail;
use std::sync::Arc;

#[test]
fn each_service_gets_its_own_messages_in_order() {
    let mail = Mail::new();
    mail.open("google-play");
    mail.open("play-games");
    mail.put("google-play", "1".into());
    mail.put("play-games", "2".into());
    mail.put("google-play", "3".into());
    assert_eq!(mail.take("google-play").as_deref(), Some("1"));
    assert_eq!(mail.take("google-play").as_deref(), Some("3"));
    assert_eq!(mail.take("google-play"), None);
    assert_eq!(mail.take("play-games").as_deref(), Some("2"));
}

#[test]
fn a_game_started_again_does_not_hear_the_last_ones_answers() {
    let mail = Mail::new();
    mail.put("google-play", "before anyone asked".into());
    mail.open("google-play");
    assert_eq!(mail.take("google-play"), None);
    mail.put("google-play", "for the last game".into());
    mail.open("google-play");
    assert_eq!(mail.take("google-play"), None);
}

#[test]
fn messages_come_from_any_thread() {
    let mail = Arc::new(Mail::new());
    mail.open("google-play");
    let from: Vec<_> = (0..4)
        .map(|_| {
            let mail = Arc::clone(&mail);
            std::thread::spawn(move || (0..100).for_each(|_| mail.put("google-play", "x".into())))
        })
        .collect();
    from.into_iter().for_each(|thread| thread.join().unwrap());
    assert_eq!(std::iter::from_fn(|| mail.take("google-play")).count(), 400);
}
