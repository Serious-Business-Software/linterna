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

/// Runs every fixture against each registered production profile. A shipping profile passes the capabilities
/// it must support, so a backend that forgets to declare one fails here instead of skipping its quality scene.
/// The first solver lane adds the integration target that calls this; the scripted profile cannot, because each
/// scripted factory replays one case.
#[allow(dead_code)]
pub fn verify_registered(registry: &physics::Registry<'_>, required: &[physics::Capability]) {
    assert!(
        registry.ids().next().is_some(),
        "no physics profiles registered"
    );
    for id in registry.ids() {
        for &capability in required {
            assert!(
                registry.find(id).unwrap().supports(capability),
                "{id:?} must support {capability:?}"
            );
        }
    }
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
    rollback::verify_rollback_under_load(registry);
}
