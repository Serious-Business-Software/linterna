//! The fire is tongues that fade in and out, with a few embers.

use fixed::{Fx, WorldPos3};
use game::d3::{DrawItem3d, DrawList3d, Emitter3d, Emitter3dConfig, ParticleLook3d};

fn after(config: &Emitter3dConfig, ticks: u32) -> Emitter3d {
    let mut emitter = Emitter3d::new(config, WorldPos3::ORIGIN).unwrap();
    for tick in 0..ticks {
        emitter.tick(3, tick, 0);
    }
    emitter
}

#[test]
fn flames_stretch_upward_and_end_clear() {
    let config = Emitter3dConfig::fire();
    assert_eq!(config.look, ParticleLook3d::Flame);
    let clear = |color: &game::Color| color.rgba().a == 0;
    assert!(clear(&config.colors[0]) && clear(config.colors.last().unwrap()));
    let mut list = DrawList3d::new();
    after(&config, 200).draw(&mut list, 1);
    let [(_, _, DrawItem3d::Particles { cloud })] = list.items() else {
        panic!("{:?}", list.items());
    };
    let (_, half) = cloud.bounds().unwrap();
    assert!(
        half.y > half.x && half.y > half.z,
        "taller than wide: {half:?}"
    );
    let dots = game::d3::ParticleCloud3d {
        look: ParticleLook3d::Soft,
        ..cloud.clone()
    };
    assert!(
        dots.bounds().unwrap().1.y < half.y,
        "the box holds the tongues"
    );
}

#[test]
fn embers_are_few_and_small() {
    let config = Emitter3dConfig::embers();
    for ticks in [100, 400, 900] {
        let embers = after(&config, ticks);
        assert!((3..config.cap as usize).contains(&embers.len()));
        let (mut list, small) = (DrawList3d::new(), Fx::ratio(1, 20));
        embers.draw(&mut list, 1);
        let [(_, _, DrawItem3d::Particles { cloud })] = list.items() else {
            panic!("{:?}", list.items());
        };
        assert!(cloud.particles.iter().all(|p| p.width < small));
    }
}
