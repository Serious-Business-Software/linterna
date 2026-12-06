//! The four quality-bar scenes are complete configs with explicit solver TODOs, and each pins the
//! backend identity its replay records.

use physics::fixture::*;
use physics::*;

#[test]
fn the_four_quality_scenes_are_complete_configs() {
    assert_eq!(SCENES.len(), 4);
    let mut names: Vec<SceneName> = SCENES.iter().map(|spec| spec.scene).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), 4);
    for spec in &SCENES {
        assert!(!spec.title.is_empty());
        assert!(spec.ticks > 0);
        assert!(spec.solver_todo.starts_with("TODO(solver):"));
        assert_eq!(spec.scene.spec().scene, spec.scene);
        assert_eq!(
            spec.scene.backend_id(),
            BackendId::new(
                spec.backend_name,
                spec.backend_revision,
                spec.numeric_profile
            )
        );
        assert!(commands(spec, spec.ticks).is_empty());
    }
}

#[test]
fn each_scene_names_the_capability_the_solver_must_ship() {
    assert_eq!(
        scene(SceneName::Stack).capability,
        Capability::StackStability
    );
    assert_eq!(scene(SceneName::Joints).capability, Capability::JointLoad);
    assert_eq!(scene(SceneName::Bullets).capability, Capability::CcdMotion);
    assert_eq!(
        scene(SceneName::Character).capability,
        Capability::CharacterTraversal
    );
}

#[test]
fn each_scene_builds_a_distinct_pinned_scripted_tape() {
    let mut identities = Vec::new();
    for spec in &SCENES {
        let factory = scripted_factory(spec).unwrap();
        identities.push(spec.scene.backend_id());
        assert_eq!(factory.frames().len(), spec.ticks as usize + 1);
    }
    identities.sort();
    identities.dedup();
    assert_eq!(identities.len(), SCENES.len());
}

#[test]
fn the_quality_bar_numbers_are_the_contract_numbers() {
    assert_eq!(STACK_BOXES, 20);
    assert_eq!(STACK_TICKS, 3 * 60);
    assert_eq!(CHAIN_LINKS, 10);
    assert_eq!(BULLET_UNITS_PER_TICK, 2);
    assert_eq!(SLOPE_DEGREES, 45);
    assert_eq!(STEP_HEIGHT, Fx(32_768));
}
