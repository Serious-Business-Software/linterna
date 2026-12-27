//! A game makes, plays, hashes and draws 3D particles with the prelude alone.

use linterna::prelude::*;

#[test]
fn the_prelude_is_enough_for_an_effect() {
    let mut fire = Emitter3d::new(Emitter3dConfig::fire(), WorldPos3::ORIGIN).unwrap();
    for tick in 0..30 {
        fire.tick(1, tick, 0);
    }
    let mut h = StateHasher::new();
    fire.hash(&mut h);
    let mut out = DrawList3d::new();
    fire.draw(&mut out, 100);
    let [(100, _, DrawItem3d::Particles { cloud })] = out.items() else {
        panic!("one item for the whole effect: {:?}", out.items());
    };
    assert_eq!(cloud.particles.len(), fire.len());
}
