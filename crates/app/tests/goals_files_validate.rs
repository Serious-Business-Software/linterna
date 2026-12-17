//! DG-14: the committed goals files of Pong and Lantern resolve against the registered games and evaluate.

use app::registry::Catalog;
use goals::evaluate::evaluate;
use goals::exec::LocalPool;
use goals::{Candidate, GoalsFile};
use serde_json::Value;

/// Reads `<crate>/<crate>.goals.json` beside this crate, resolves it through the built-in catalog and evaluates
/// runs 0..32 of its base config; returns the records' count and how many profiles the goals name.
fn evaluate_file(name: &str) -> (usize, usize) {
    let path = format!("{}/../{name}/{name}.goals.json", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let file: GoalsFile = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{path}: {e}"));
    let catalog = Catalog::builtin();
    let bot = file.players[0].bot.clone();
    let runner = catalog
        .goal_runner(&file.game, &bot)
        .expect("the file's bot is registered");
    let config: Value = match &file.config {
        Some(config) => config.clone(),
        None => serde_json::from_str(catalog.default_config(&file.game).unwrap()).unwrap(),
    };
    let resolved = runner
        .load(&file, &config)
        .unwrap_or_else(|e| panic!("{path}: {e:?}"));
    let candidate = Candidate::base(resolved.file.params.len());
    let e = evaluate(
        &resolved,
        &runner,
        &mut LocalPool::new(None),
        &candidate,
        0..32,
    )
    .unwrap();
    assert_eq!(e.goals.len(), file.goals.len(), "{path}");
    (e.records.len(), resolved.run_profiles.len())
}

#[test]
fn pong_goals_file_resolves_and_evaluates() {
    let (records, profiles) = evaluate_file("pong");
    assert!(profiles >= 2, "Pong's goals name several skill levels");
    assert_eq!(records, 32 * profiles);
}

#[test]
fn lantern_goals_file_resolves_and_evaluates() {
    let (records, profiles) = evaluate_file("lantern");
    assert_eq!(records, 32 * profiles);
}
