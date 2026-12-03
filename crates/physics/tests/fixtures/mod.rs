mod common;
mod discrete;
mod quality;
mod replay;
mod rollback;

pub use common::scripted;
pub use discrete::*;
pub use quality::{ccd, character, joints, stack};
pub use replay::verify_replay;
pub use rollback::{debug, invalid, scripted_rollback};

// Future backend profiles can call these same fixture functions from a new integration target.
#[allow(dead_code)]
pub fn verify_registered(registry: &physics::Registry<'_>) {
    assert!(
        registry.ids().next().is_some(),
        "no physics profiles registered"
    );
    for case in [
        body_commands,
        geometry,
        sensors,
        casts,
        tile_edits,
        stack,
        joints,
        ccd,
        character,
        invalid,
        debug,
    ] {
        case().verify(registry);
    }
    rollback::verify_rollback(
        registry,
        &physics::PhysicsConfig {
            gravity: physics::Vec2Fx::ZERO,
            ..physics::PhysicsConfig::default()
        },
    );
}
