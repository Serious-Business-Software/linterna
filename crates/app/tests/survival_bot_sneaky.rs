//! Tests for the sneaky bot policy driving a live survival session through `agent::Engine`.

use agent::{Command, Engine, NoProgress, Response};
use app::registry;
use app::survival_bots::grid::{NavGrid, Obs};
use app::survival_bots::sneaky::{SneakyMem, decide};

#[test]
fn sneaky_policy_walks_loots_barricades_and_never_runs_or_shoots() {
    let mut engine = Engine::new(registry::agent_registry_with_previews());
    let session = match engine
        .execute(
            Command::Open {
                game: "survival".into(),
                seed: 1,
                config: None,
                sets: vec!["/day_ticks=3600".into(), "/zombie_cap=0".into()],
            },
            &NoProgress,
        )
        .unwrap()
    {
        Response::Opened { session, .. } => session,
        other => panic!("unexpected open: {other:?}"),
    };
    let mut grid = NavGrid::from_seed(1);
    let mut mem = SneakyMem::default();
    let (mut gunshots, mut run_steps, mut barricades, mut loots) = (0u32, 0u32, 0u32, 0u32);

    loop {
        let state = match engine
            .execute(
                Command::State {
                    session: session.clone(),
                    pointer: None,
                },
                &NoProgress,
            )
            .unwrap()
        {
            Response::State { value, .. } => value,
            other => panic!("unexpected state: {other:?}"),
        };
        let obs = Obs::from_json(&state).unwrap();
        if obs.dead || obs.clock >= 3600 {
            assert!(!obs.dead, "sneaky should survive a zombie-free night");
            break;
        }
        grid.sync_doors(&obs.doors);
        let act = decide(&grid, &obs, &mut mem, false);
        if let Response::Stepped { events, .. } = engine
            .execute(
                Command::Step {
                    session: session.clone(),
                    ticks: act.ticks.min(3600 - obs.clock),
                    inputs: act.inputs,
                },
                &NoProgress,
            )
            .unwrap()
        {
            for ev in events {
                match ev.kind.as_str() {
                    "gunshot" => gunshots += 1,
                    "footstep" if ev.value >= 100 => run_steps += 1,
                    "barricade_finish" => barricades += 1,
                    "loot" => loots += 1,
                    _ => {}
                }
            }
        }
    }
    assert_eq!(gunshots, 0, "sneaky must never fire the gun");
    assert_eq!(run_steps, 0, "sneaky must never run");
    assert!(loots >= 1, "sneaky should loot containers");
    assert!(barricades >= 1, "sneaky should barricade its shelter door");
}
