//! Test 40, part a (shapes and maps contract, fixed rules 13 and 14): the streaming adapter's
//! `REACH`, `min_load`, chunk envelope and config checks, and the save and hash of its parks.

use game::{HashState, StateHasher};
use physics::keyed::KEYED;
use physics::stream::*;
use physics::*;
use world::ChunkCoord;
use world::shapes::ChunkBounds;

fn c(x: i32, y: i32) -> ChunkCoord {
    ChunkCoord { x, y }
}

fn with(edit: impl FnOnce(&mut PhysicsConfig)) -> PhysicsConfig {
    let mut config = PhysicsConfig::default();
    edit(&mut config);
    config
}

#[test]
fn stream_config_checks_reach_and_limits() {
    let defaults = PhysicsConfig::default();
    // A 128-unit box at local offset (128, 128) reaches (256, 256), 362.04 units away: 363.
    assert_eq!(reach(&defaults), 363);
    assert_eq!(min_load(&defaults), 28);
    let half = with(|c| c.limits.max_shape_extent = Fx::from_int(64));
    assert_eq!(reach(&half), 182);
    let odd = with(|c| c.limits.max_motion = Fx::from_int(64).add(Fx(1)));
    assert_eq!(min_load(&odd), 28);
    let edge = with(|c| c.limits.max_motion = Fx::from_int(69));
    assert_eq!(min_load(&edge), 28);
    assert_eq!(
        min_load(&with(|c| c.limits.max_motion = Fx::from_int(70))),
        29
    );

    // The envelope is the scene in whole chunks, inset by MAX_SEGMENT, around the origin.
    let all = ChunkBounds {
        min: c(-1016, -1016),
        end: c(1016, 1016),
    };
    assert_eq!(stream_bounds(&defaults), all);
    let moved =
        with(|c| c.origin = WorldPos::from_units(Fx::from_int(100), Fx::from_int(-40)).rebase());
    let shifted = ChunkBounds {
        min: c(-1009, -1018),
        end: c(1022, 1013),
    };
    assert_eq!(stream_bounds(&moved), shifted);
    let small = with(|c| c.limits.scene_extent = Fx::from_int(1168));
    assert_eq!(
        stream_bounds(&small),
        ChunkBounds {
            min: c(-65, -65),
            end: c(65, 65)
        }
    );

    let config = stream_config(&defaults, 2, 8191).unwrap();
    assert_eq!(
        (config.max_focuses, config.max_resident, config.min_load),
        (2, 8191, 28)
    );
    assert_eq!(config.bounds, Some(all));
    assert_eq!(stream_config(&moved, 1, 100).unwrap().bounds, Some(shifted));

    // Every refusal is InvalidValue("stream config").
    let invalid = Err(PhysicsError::InvalidValue("stream config"));
    assert_eq!(stream_config(&defaults, 2, 8192), invalid);
    let commands = with(|c| c.limits.max_commands = 2 * 4000);
    assert!(stream_config(&commands, 2, 3999).is_ok());
    assert_eq!(stream_config(&commands, 2, 4000), invalid);
    let colliders = with(|c| c.limits.max_colliders = 101);
    assert!(stream_config(&colliders, 1, 100).is_ok());
    assert_eq!(stream_config(&colliders, 1, 101), invalid);
    let exact = 57 * 57 * CHUNK_CHECKPOINT_BYTES as u32;
    let budget = with(|c| c.limits.max_checkpoint_bytes = exact);
    assert!(stream_config(&budget, 1, 100).is_ok());
    let tight = with(|c| c.limits.max_checkpoint_bytes = exact - 1);
    assert_eq!(stream_config(&tight, 1, 100), invalid);
    let far = with(|c| c.limits.max_motion = Fx::from_int(133));
    assert_eq!(min_load(&far), 32);
    assert!(stream_config(&far, 1, 100).is_ok());
    let too_far = with(|c| c.limits.max_motion = Fx::from_int(134));
    assert_eq!(min_load(&too_far), 33);
    assert_eq!(stream_config(&too_far, 1, 100), invalid);
    let unaligned = with(|c| c.origin = WorldPos::from_units(Fx(1), Fx::ZERO));
    assert_eq!(stream_config(&unaligned, 1, 100), invalid);
    let short = with(|c| c.limits.max_shape_extent = Fx::from_int(127));
    assert_eq!(stream_config(&short, 1, 100), invalid);
    assert_eq!(stream_config(&defaults, 0, 100), invalid);
    assert_eq!(stream_config(&defaults, 1, 0), invalid);

    // The adapter's parks save as ascending unkeyed IDs and hash under STP1.
    let state = StreamState {
        parked: [BodyId(9), BodyId(3)].into(),
    };
    let json = serde_json::to_string(&state).unwrap();
    assert_eq!(json, "[3,9]");
    assert_eq!(serde_json::from_str::<StreamState>(&json).unwrap(), state);
    for bad in ["[9,3]".to_string(), "[3,3]".into(), format!("[{KEYED}]")] {
        assert!(serde_json::from_str::<StreamState>(&bad).is_err(), "{bad}");
    }
    let hash = |state: &StreamState| {
        let mut h = StateHasher::new();
        state.hash(&mut h);
        h.finish()
    };
    let mut expected = StateHasher::new();
    expected.write_u32(u32::from_le_bytes(*b"STP1"));
    expected.write(&2usize);
    expected.write(&3u64);
    expected.write(&9u64);
    assert_eq!(hash(&state), expected.finish());
    assert_ne!(hash(&StreamState::default()), hash(&state));
}
