//! The fixture game owns a physics world, saves it in its state, and replays, seeks and forks through
//! the production session and replay paths.

use game::Inputs;
use game::replay::verify;
use game::session::Session;
use physics::fixture::*;
use physics::*;
use std::sync::Arc;

fn session(scene: SceneName, every: u32) -> Session<PhysicsFixture> {
    Session::new(FixtureConfig::for_scene(scene), 7, every).unwrap()
}

fn right() -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0].axis[0] = 1;
    inputs
}

#[test]
fn the_fixture_game_replays_and_seeks_each_scene() {
    for scene in [
        SceneName::Stack,
        SceneName::Joints,
        SceneName::Bullets,
        SceneName::Character,
    ] {
        let mut session = session(scene, 5);
        let mut hashes = Vec::new();
        for tick in 0..40 {
            let input = if tick % 2 == 0 {
                Inputs::default()
            } else {
                right()
            };
            hashes.push(session.step(&input));
        }
        let record = session.record();
        assert_eq!(
            verify::<PhysicsFixture>(&record).unwrap(),
            None,
            "{scene:?}"
        );
        assert_eq!(session.seek(23).unwrap(), hashes[22]);
        assert_eq!(session.seek(0).unwrap(), session.hash());
        for (tick, hash) in hashes.iter().enumerate() {
            assert_eq!(
                session.seek(tick as u32 + 1).unwrap(),
                *hash,
                "{scene:?} tick {tick}"
            );
        }
    }
}

#[test]
fn a_seek_and_fork_matches_a_fresh_run_of_the_same_branch() {
    let mut forked = session(SceneName::Character, 5);
    let mut inputs = Vec::new();
    for tick in 0..30 {
        let input = if tick < 10 {
            Inputs::default()
        } else {
            right()
        };
        inputs.push(input);
        forked.step(&input);
    }
    forked.seek(23).unwrap();
    let mut fresh = session(SceneName::Character, 5);
    for input in &inputs[..23] {
        fresh.step(input);
    }
    let corrected = Inputs::default();
    for _ in 0..5 {
        assert_eq!(forked.step(&corrected), fresh.step(&corrected));
        assert_eq!(forked.events(), fresh.events());
    }
    assert_eq!(forked.record().hashes, fresh.record().hashes);
}

#[test]
fn the_game_state_saves_the_pinned_scene_and_checkpoint() {
    let mut session = session(SceneName::Bullets, 5);
    for _ in 0..6 {
        session.step(&Inputs::default());
    }
    let json = session.state_json().unwrap();
    assert_eq!(json["config"]["scene"], "bullets");
    assert_eq!(json["config"]["backend_name"], "scripted-bullets");
    assert_eq!(json["tick"], 6);
    let checkpoint: PhysicsCheckpoint =
        serde_json::from_value(json["world"].clone()).expect("the saved world is a checkpoint");
    assert_eq!(checkpoint.id, SceneName::Bullets.backend_id());
}

#[test]
fn restoring_a_saved_world_matches_the_original_continuation() {
    let spec = scene(SceneName::Stack);
    let factory: Arc<dyn PhysicsFactory> = Arc::new(scripted_factory(spec).unwrap());
    let mut world = PhysicsWorld::new(
        Arc::clone(&factory),
        spec.scene.backend_id(),
        PhysicsConfig::default(),
    )
    .unwrap();
    for tick in 0..20 {
        world.step(&commands(spec, tick)).unwrap();
    }
    let checkpoint = world.checkpoint();
    let mut restored = PhysicsWorld::from_checkpoint(factory, &checkpoint).unwrap();
    for tick in 20..STACK_TICKS {
        let batch = commands(spec, tick);
        assert_eq!(world.step(&batch).unwrap(), restored.step(&batch).unwrap());
        assert_eq!(world.state_hash(), restored.state_hash());
        assert_eq!(world.body(BodyId(2)), restored.body(BodyId(2)));
    }
    assert_eq!(world.snapshot(), restored.snapshot());
}

#[test]
fn an_unavailable_backend_fails_with_a_clear_error() {
    let mut config = FixtureConfig::for_scene(SceneName::Joints);
    config.backend_name = "scripted-missing".into();
    let error = Session::<PhysicsFixture>::new(config, 1, 1)
        .err()
        .expect("an unavailable backend must fail initialization");
    assert!(error.to_string().contains("backend unavailable"), "{error}");
}
