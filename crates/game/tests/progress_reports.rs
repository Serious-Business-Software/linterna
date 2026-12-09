//! Achievements and high scores a game declares and reports from a tick (Q-8): the reports travel as events and
//! read back, and the declarations keep what the builders set.

use game::progress::{Achievement, Better, Report, ScoreTable};
use game::{Event, TickCtx};

static ACHIEVEMENTS: [Achievement; 3] = [
    Achievement::new("first-win", "First win", "Win a match."),
    Achievement::new("secret", "Secret", "Find the secret room.").hidden(),
    Achievement::new("hundred", "Hundred", "Defeat 100 zombies.").target(100),
];

fn events(report: impl FnOnce(&mut TickCtx)) -> Vec<Event> {
    let mut ctx = TickCtx::new(1, 0);
    report(&mut ctx);
    ctx.events().to_vec()
}

#[test]
fn reports_travel_as_events_and_read_back() {
    let sent = events(|ctx| {
        ctx.unlock(1);
        ctx.progress(2, 40);
        ctx.add_progress(2, 5);
        ctx.submit_score(0, -7);
        ctx.emit("jump", 0, 1);
    });
    let read: Vec<_> = sent.iter().filter_map(Report::from_event).collect();
    assert_eq!(
        read,
        [
            Report::Unlock { achievement: 1 },
            Report::Progress {
                achievement: 2,
                value: 40
            },
            Report::AddProgress {
                achievement: 2,
                amount: 5
            },
            Report::Score {
                table: 0,
                score: -7
            },
        ]
    );
    assert!(ACHIEVEMENTS[1].hidden && !ACHIEVEMENTS[0].hidden);
    assert_eq!(ACHIEVEMENTS[2].target, Some(100));
}

#[test]
fn tables_rank_by_their_order_and_reports_stay_in_range() {
    let points = ScoreTable::new("points", "Points", 10);
    let fastest = ScoreTable::new("fastest", "Fastest", 3).lower_is_better();
    assert_eq!(
        (points.better, fastest.better),
        (Better::Higher, Better::Lower)
    );
    assert!(points.beats(5, 4) && !points.beats(4, 4) && !points.beats(3, 4));
    assert!(fastest.beats(3, 4) && !fastest.beats(4, 4) && !fastest.beats(5, 4));
    assert_eq!(fastest.size, 3);

    let big = events(|ctx| ctx.progress(0, u32::MAX));
    assert_eq!(
        Report::from_event(&big[0]),
        Some(Report::Progress {
            achievement: 0,
            value: i32::MAX as u32
        })
    );
    let negative = Event {
        kind: game::progress::PROGRESS,
        id: 0,
        value: -1,
    };
    assert_eq!(Report::from_event(&negative), None);
}
