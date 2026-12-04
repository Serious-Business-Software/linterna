//! Tests for survival bot spatial helpers, line of sight, and door-aware movement actions.

use agent::{Command, Engine, NoProgress, Response};
use app::registry;
use app::survival_bots::actions::{door_of, house_of, los, move_to};
use app::survival_bots::grid::{NavGrid, Obs};

#[test]
fn los_is_blocked_by_house_wall_and_move_to_opens_door_to_enter() {
    let mut engine = Engine::new(registry::agent_registry_with_previews());
    let session = match engine
        .execute(
            Command::Open {
                game: "survival".into(),
                seed: 1,
                config: None,
                sets: vec!["/day_ticks=600".into(), "/zombie_cap=0".into()],
            },
            &NoProgress,
        )
        .unwrap()
    {
        Response::Opened { session, .. } => session,
        other => panic!("unexpected open: {other:?}"),
    };
    let mut grid = NavGrid::from_seed(1);
    let (_, door_tile) = door_of(&grid, 0);
    let outside = [door_tile[0], door_tile[1] + 1];
    let inside = [door_tile[0], door_tile[1] - 1];
    assert!(
        !los(&grid, outside, inside, 14, false),
        "closed door must block line of sight"
    );
    assert_eq!(house_of(&grid, inside), Some(0));
    assert_eq!(house_of(&grid, outside), None);

    // Drive the player into house 0 using move_to through agent::Engine.
    let mut entered = false;
    for _ in 0..80 {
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
        grid.sync_doors(&obs.doors);
        if house_of(&grid, obs.tile) == Some(0) {
            entered = true;
            break;
        }
        let act = move_to(&grid, &obs, inside, false, &[]);
        engine
            .execute(
                Command::Step {
                    session: session.clone(),
                    ticks: act.ticks,
                    inputs: act.inputs,
                },
                &NoProgress,
            )
            .unwrap();
    }
    assert!(
        entered,
        "move_to should open the closed door and walk inside house 0"
    );
}
