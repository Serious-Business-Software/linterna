//! Tests for the survival bot navigation grid, BFS pathing, LOS, and agent JSON parsing.

use agent::{Command, Engine, NoProgress, Response};
use app::registry;
use app::survival_bots::grid::{NavGrid, Obs};
use survival::{DoorState, layout};

#[test]
fn nav_grid_bfs_blocks_closed_doors_and_routes_when_opened() {
    let town = layout(1);
    let house = &town.houses[0];
    let door = house.doors[0];
    let outside = [door.at.x, door.at.y + 1];
    let container = [house.containers[0].x, house.containers[0].y];

    let mut grid = NavGrid::from_seed(1);
    assert!(
        grid.bfs_next(outside, container, &[]).is_none(),
        "closed door must block BFS into the house"
    );

    grid.set_opening(door.id, DoorState::Open);
    let (next, dist) = grid
        .bfs_next(outside, container, &[])
        .expect("opening the door allows BFS into the house");
    assert_eq!(next, [door.at.x, door.at.y]);
    assert!(dist >= 2);
}

#[test]
fn obs_parses_live_agent_engine_survival_state_json() {
    let mut engine = Engine::new(registry::agent_registry_with_previews());
    let session = match engine
        .execute(
            Command::Open {
                game: "survival".into(),
                seed: 1,
                config: None,
                sets: vec!["/day_ticks=600".into()],
            },
            &NoProgress,
        )
        .unwrap()
    {
        Response::Opened { session, .. } => session,
        other => panic!("unexpected open response: {other:?}"),
    };
    let state = match engine
        .execute(
            Command::State {
                session,
                pointer: None,
            },
            &NoProgress,
        )
        .unwrap()
    {
        Response::State { value, .. } => value,
        other => panic!("unexpected state response: {other:?}"),
    };
    let obs = Obs::from_json(&state).expect("parse survival JSON");
    assert_eq!(obs.clock, 0);
    assert_eq!(obs.day_ticks, 600);
    assert!(!obs.dead);
    assert_eq!(obs.tile, [15, 18]);
    assert!(!obs.doors.is_empty());
    assert!(!obs.containers.is_empty());
}
