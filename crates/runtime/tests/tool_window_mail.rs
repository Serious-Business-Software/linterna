//! The thread between a window's frames and the tool files (contract rule 20): turned by hand, with the time passed in, and
//! once for real.

mod tool_panel_rig;

use runtime::tool_window::mail::{Letter, Mail, Mailman, Post, start};
use std::time::{Duration, Instant};
use tool_panel_rig::{Files, tool};
use tools::{Caller, Report, Shelf, Status, Want};

fn at(ms: u64) -> Duration {
    Duration::from_millis(1_000_000 + ms)
}

fn rig(files: &Files) -> (Mail, Mailman, Caller) {
    let (mail, mut man) = Mailman::new(&files.0, "bench");
    assert!(man.turn(at(0)));
    (mail, man, Caller::new(&files.0))
}

#[test]
fn a_request_comes_as_one_letter_and_its_answer_goes_back() {
    let files = Files::new();
    let (mail, mut man, caller) = rig(&files);
    assert_eq!(mail.take(), None);
    caller.open("jump", Some(&tool()), None, at(10)).unwrap();
    caller.close("jump", None, at(10)).unwrap_err();
    (0..5).for_each(|i| assert!(man.turn(at(20 + i))));
    let Some(Letter::Asked(asked)) = mail.take() else {
        panic!("no request came");
    };
    assert_eq!(
        (asked.tool.as_str(), asked.want),
        ("jump", Want::Open(tool()))
    );
    assert_eq!(mail.take(), None, "one until it is answered");
    mail.post(Post::Answer(Some(Report::refused("jump", "no"))));
    man.turn(at(30));
    let answer = caller.result("jump", None, at(30)).unwrap();
    assert_eq!(answer.status, Status::Refused);
}

#[test]
fn saved_tools_are_read_off_the_frame() {
    let files = Files::new();
    let (mail, mut man, _) = rig(&files);
    Shelf::new(&files.0).save("jump", &tool()).unwrap();
    mail.post(Post::List(1));
    mail.post(Post::Load(2, "jump".into()));
    mail.post(Post::Load(3, "gone".into()));
    assert_eq!(mail.take(), None);
    man.turn(at(10));
    let Some(Letter::Listed(1, Ok(list))) = mail.take() else {
        panic!("no list came");
    };
    assert_eq!(
        (list[0].name.as_str(), list[0].title.as_str()),
        ("jump", "Jump")
    );
    let jump = Letter::Loaded(2, "jump".into(), Ok(tool()));
    assert_eq!(mail.take(), Some(jump));
    assert!(matches!(mail.take(), Some(Letter::Loaded(3, _, Err(_)))));
}

#[test]
fn the_window_goes_when_its_frames_do() {
    let files = Files::new();
    let (mail, mut man, caller) = rig(&files);
    let report = Report {
        status: Status::Open,
        reason: None,
        ..Report::refused("jump", "")
    };
    mail.post(Post::Tell(report.clone()));
    mail.post(Post::Tell(Report {
        status: Status::Closed,
        ..report
    }));
    mail.post(Post::End);
    assert!(!man.turn(at(10)));
    let answer = caller.result("jump", None, at(20)).unwrap();
    assert_eq!((answer.status, answer.reason), (Status::Closed, None));
    // As when the frames ended without a word.
    let (mail, mut man, _) = rig(&files);
    drop(mail);
    assert!(!man.turn(at(30)));
}

#[test]
fn a_mailbox_that_cannot_be_made_leaves_the_saved_tools() {
    let files = Files::new();
    files.write(".linterna", "a file where the folder goes");
    Shelf::new(&files.0).save("jump", &tool()).unwrap();
    let (mail, mut man) = Mailman::new(&files.0, "bench");
    mail.post(Post::Answer(None));
    mail.post(Post::Load(1, "jump".into()));
    assert!(man.turn(at(0)));
    assert!(matches!(mail.take(), Some(Letter::Loaded(1, _, Ok(_)))));
    // It is there from the turn it can be.
    std::fs::remove_file(files.0.join(".linterna")).unwrap();
    man.turn(at(10));
    let asked = Caller::new(&files.0).open("jump", None, None, at(20));
    assert_eq!(asked.unwrap().status, Status::Requested);
}

#[test]
fn the_real_thread_answers_and_ends() {
    let files = Files::new();
    let mail = start(&files.0, "bench");
    mail.post(Post::List(7));
    let began = Instant::now();
    let letter = loop {
        if let Some(letter) = mail.take() {
            break letter;
        }
        assert!(began.elapsed() < Duration::from_secs(20), "no answer");
        std::thread::sleep(Duration::from_millis(1));
    };
    assert_eq!(letter, Letter::Listed(7, Ok(Vec::new())));
    mail.end();
    let live = std::fs::read_dir(files.0.join(".linterna/live")).unwrap();
    assert_eq!(live.count(), 0);
}
