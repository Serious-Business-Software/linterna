//! Tests for the survival bot runner and the sneaky bot policy through `agent::Engine`.

use app::survival_bots::{BotKind, BotRunConfig, format_table, run_bot};

#[test]
fn sneaky_bot_is_byte_identical_across_runs_and_stays_quiet() {
    let cfg = BotRunConfig {
        seeds: 2,
        days: 1,
        sets: vec!["/day_ticks=600".to_string()],
    };
    let first = run_bot(BotKind::Sneaky, &cfg).expect("first sneaky run");
    let second = run_bot(BotKind::Sneaky, &cfg).expect("second sneaky run");

    assert_eq!(first.bot, "sneaky");
    assert_eq!(first.seeds, 2);
    assert_eq!(first.runs.len(), 2);
    assert_eq!(format_table(&first), format_table(&second));
    assert_eq!(
        serde_json::to_string(&first).unwrap(),
        serde_json::to_string(&second).unwrap()
    );

    for run in &first.runs {
        assert_eq!(run.gunshots, 0, "sneaky must never fire the gun");
        assert_eq!(run.run_steps, 0, "sneaky must never run");
    }
}

#[test]
fn sneaky_bot_loots_barricades_and_survives_a_quiet_night() {
    let cfg = BotRunConfig {
        seeds: 1,
        days: 1,
        sets: vec!["/day_ticks=3600".to_string(), "/zombie_cap=0".to_string()],
    };
    let report = run_bot(BotKind::Sneaky, &cfg).expect("quiet sneaky run");
    assert_eq!(report.survived_night_1, 1);
    assert_eq!(report.died_before_day_3, 0);
    assert!(report.causes_of_death.is_empty());
    let run = &report.runs[0];
    assert!(!run.dead);
    assert!(
        run.barricades >= 1,
        "sneaky should barricade its shelter door"
    );
}
