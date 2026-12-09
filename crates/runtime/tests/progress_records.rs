//! Achievements and high scores reported from a tick, recorded by the host's `Progress` (Q-8): unlocks are
//! idempotent and report only what is new, progress unlocks at its target, and score tables keep their best entries
//! with a stable tie rule.

use game::progress::{Achievement, ScoreTable};
use game::{Event, TickCtx};
use runtime::progress::Progress;

static ACHIEVEMENTS: [Achievement; 3] = [
    Achievement::new("first-win", "First win", "Win a match."),
    Achievement::new("secret", "Secret", "Find the secret room.").hidden(),
    Achievement::new("hundred", "Hundred", "Defeat 100 zombies.").target(100),
];

static TABLES: [ScoreTable; 2] = [
    ScoreTable::new("points", "Points", 3),
    ScoreTable::new("fastest", "Fastest run", 2).lower_is_better(),
];

fn events(report: impl FnOnce(&mut TickCtx)) -> Vec<Event> {
    let mut ctx = TickCtx::new(1, 0);
    report(&mut ctx);
    ctx.events().to_vec()
}

fn record(progress: &mut Progress, report: impl FnOnce(&mut TickCtx)) -> Vec<&'static str> {
    let changes = progress.record(&ACHIEVEMENTS, &TABLES, &events(report));
    changes.unlocked.iter().map(|a| a.id).collect()
}

#[test]
fn an_unlock_is_new_once_and_idempotent_after() {
    let mut progress = Progress::default();
    assert_eq!(record(&mut progress, |ctx| ctx.unlock(0)), ["first-win"]);
    assert!(progress.is_unlocked("first-win"));
    let before = progress.clone();
    assert!(record(&mut progress, |ctx| ctx.unlock(0)).is_empty());
    let changes = progress.record(&ACHIEVEMENTS, &TABLES, &events(|ctx| ctx.unlock(0)));
    assert!(!changes.changed);
    assert_eq!(progress, before);

    assert_eq!(
        record(&mut progress, |ctx| {
            ctx.unlock(1);
            ctx.unlock(1);
            ctx.unlock(9);
        }),
        ["secret"]
    );
    assert!(!progress.is_unlocked("hundred"));
}

#[test]
fn progress_keeps_its_best_and_unlocks_at_the_target() {
    let mut progress = Progress::default();
    assert!(record(&mut progress, |ctx| ctx.progress(2, 30)).is_empty());
    assert_eq!(progress.progress("hundred"), 30);
    record(&mut progress, |ctx| ctx.progress(2, 10));
    assert_eq!(progress.progress("hundred"), 30, "a lower value is ignored");
    record(&mut progress, |ctx| ctx.add_progress(2, 25));
    assert_eq!(progress.progress("hundred"), 55);
    assert_eq!(
        record(&mut progress, |ctx| ctx.add_progress(2, 60)),
        ["hundred"]
    );
    assert_eq!(
        progress.progress("hundred"),
        100,
        "progress stops at the target"
    );
    assert!(progress.is_unlocked("hundred"));
    assert!(record(&mut progress, |ctx| ctx.progress(2, 500)).is_empty());

    record(&mut progress, |ctx| ctx.progress(0, 5));
    assert_eq!(progress.progress("first-win"), 0, "no target, no progress");
    assert!(!progress.is_unlocked("first-win"));

    let mut direct = Progress::default();
    record(&mut direct, |ctx| ctx.unlock(2));
    assert_eq!(
        direct.progress("hundred"),
        100,
        "an unlock fills the target"
    );
}

#[test]
fn score_tables_keep_the_best_in_order_and_ties_go_below() {
    let mut progress = Progress::default();
    for score in [50, 80, 50, 20, 90, 50] {
        progress.record(
            &ACHIEVEMENTS,
            &TABLES,
            &events(|ctx| ctx.submit_score(0, score)),
        );
    }
    let points: Vec<_> = progress
        .scores("points")
        .iter()
        .map(|e| (e.score, e.entry))
        .collect();
    assert_eq!(
        points,
        [(90, 3), (80, 1), (50, 0)],
        "the first 50 keeps its place"
    );

    let changes = progress.record(
        &ACHIEVEMENTS,
        &TABLES,
        &events(|ctx| {
            ctx.submit_score(1, 300);
            ctx.submit_score(1, 200);
            ctx.submit_score(1, 300);
            ctx.submit_score(1, 100);
        }),
    );
    let fastest: Vec<_> = progress.scores("fastest").iter().map(|e| e.score).collect();
    assert_eq!(fastest, [100, 200]);
    let ranks: Vec<_> = changes
        .scores
        .iter()
        .map(|s| (s.table.id, s.score, s.rank))
        .collect();
    assert_eq!(
        ranks,
        [
            ("fastest", 300, 0),
            ("fastest", 200, 0),
            ("fastest", 100, 0)
        ],
        "only scores that made the table, at the place they took; the tying 300 would be third of two"
    );

    let before = progress.clone();
    let changes = progress.record(
        &ACHIEVEMENTS,
        &TABLES,
        &events(|ctx| {
            ctx.submit_score(0, 10);
            ctx.submit_score(0, 50);
            ctx.submit_score(7, 1000);
        }),
    );
    assert!(changes.scores.is_empty() && !changes.changed);
    assert_eq!(
        progress, before,
        "a score that ties the last place stays out"
    );
}
