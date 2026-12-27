//! An emitter aimed along something that has almost stopped still has a direction of length 1, so its save loads.

use fixed::{Fx, Vec3Fx, WorldPos3};
use game::d3::{Emitter3d, Emitter3dConfig};

/// Vectors only a few raw units long, where a length in whole raw units is far off.
const SHORT: [[i32; 3]; 5] = [[1, 1, 1], [1, 0, 0], [3, 3, 0], [-2, 1, -1], [7, -7, 7]];

fn assert_aimed_and_saves(emitter: &Emitter3d, from: [i32; 3]) {
    let off = emitter.direction().length().raw() - Fx::ONE.raw();
    assert!(off.abs() <= 4, "{from:?}: length is off by {off}");
    let text = serde_json::to_string(emitter).unwrap();
    let restored = serde_json::from_str::<Emitter3d>(&text);
    let restored = restored.unwrap_or_else(|error| panic!("{from:?}: {error}"));
    assert_eq!(restored.direction(), emitter.direction());
}

#[test]
fn an_emitter_turned_along_a_tiny_vector_saves_and_loads() {
    let mut emitter = Emitter3d::new(Emitter3dConfig::default(), WorldPos3::ORIGIN).unwrap();
    for from in SHORT {
        let [x, y, z] = from.map(Fx);
        emitter.set_direction(Vec3Fx::new(x, y, z));
        assert_aimed_and_saves(&emitter, from);
    }
    let before = emitter.direction();
    emitter.set_direction(Vec3Fx::ZERO);
    assert_eq!(emitter.direction(), before);
}

#[test]
fn a_config_with_a_tiny_direction_saves_and_loads() {
    // The smallest number above zero is one raw unit, 1/65536.
    let config = Emitter3dConfig {
        direction: ["0.00002"; 3].map(str::to_string),
        ..Emitter3dConfig::default()
    };
    let emitter = Emitter3d::new(config, WorldPos3::ORIGIN).unwrap();
    assert_aimed_and_saves(&emitter, [1, 1, 1]);
}
