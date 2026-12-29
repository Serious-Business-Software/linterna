use fixed::{Fx, Vec2Fx};
use nav::{SteeringAgent, avoid, separation};
#[test]
fn zero_weight_neighbors_do_not_change_either_force() {
    let p = Vec2Fx::ZERO;
    let agent = |x, y| SteeringAgent {
        position: Vec2Fx::new(Fx(x), Fx(y)),
        velocity: Vec2Fx::ZERO,
        radius: Fx::ZERO,
    };
    let v = Vec2Fx::new(Fx::ONE, Fx::ZERO);
    for limit in [0, 1, 5, 65536, i32::MAX] {
        for x in [0, 3, 4, 5, 65535, 65536, i32::MIN, i32::MAX] {
            for y in [0, 1, 4, i32::MIN] {
                let a = agent(x, y);
                let d = p.sub(a.position).length_raw();
                if d >= limit as u32 {
                    assert_eq!(separation(p, &[a], Fx(limit), Fx::ONE), p);
                    assert_eq!(avoid(p, v, &[a], Fx::ZERO, Fx(limit), Fx::ONE), p);
                }
            }
        }
    }
    // Pinned at one raw unit below, on and above the cutoff.
    for (x, sep, correction) in [(65535, -1, -1), (65536, 0, 0), (65537, 0, 0)] {
        let a = agent(x, 0);
        assert_eq!(
            separation(p, &[a], Fx::ONE, Fx::ONE),
            Vec2Fx::new(Fx(sep), Fx::ZERO)
        );
        assert_eq!(
            avoid(p, v, &[a], Fx::ZERO, Fx::ONE, Fx::ONE),
            Vec2Fx::new(Fx::ZERO, Fx(correction))
        );
    }
}
