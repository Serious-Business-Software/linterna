//! Skeletal animation contract test 8, bone parts (rule 10): rotation interpolates numerically the long way, scale
//! multiplies setup, translation and shear add, and split channels keep their own key times.

use fixed::{Fx, Sat};
use skel::conformance::layered;
use skel::{Animation, BoneChannel, Curve, Key, Local, Timeline};

fn keys(pairs: &[(u32, i64)]) -> Vec<Key> {
    pairs
        .iter()
        .map(|&(time_us, value)| Key {
            time_us,
            value,
            curve: Curve::Linear,
        })
        .collect()
}

fn deg(d: i64) -> i64 {
    d * 65_536
}

#[test]
fn timeline_values_follow_rule_10() {
    let data = layered();
    let anim = Animation {
        name: "test".into(),
        duration_us: 1000,
        timelines: vec![
            Timeline::Bone {
                bone: 2,
                channel: BoneChannel::Rotate,
                keys: keys(&[(0, 0), (1000, deg(350))]),
            },
            Timeline::Bone {
                bone: 2,
                channel: BoneChannel::ScaleY,
                keys: keys(&[(0, 65_536), (1000, 196_608)]),
            },
            Timeline::Bone {
                bone: 2,
                channel: BoneChannel::X,
                keys: keys(&[(0, 0), (200, 65_536)]),
            },
            Timeline::Bone {
                bone: 2,
                channel: BoneChannel::Y,
                keys: keys(&[(600, -65_536), (800, 0)]),
            },
            Timeline::Bone {
                bone: 3,
                channel: BoneChannel::ShearX,
                keys: keys(&[(0, deg(10))]),
            },
            Timeline::Bone {
                bone: 3,
                channel: BoneChannel::ScaleX,
                keys: keys(&[(0, 32_768)]),
            },
        ],
    };
    let setup: Vec<Local> = data.bones.iter().map(|b| b.setup).collect();
    let mut sat = Sat::default();
    let at = |t: u32, sat: &mut Sat| {
        let mut locals = setup.clone();
        anim.apply_bones(&data.bones, t, &mut locals, sat);
        locals
    };
    let mid = at(500, &mut sat);
    // Torso's setup rotation is 90; 0 to 350 interpolates numerically, so half way adds 175, not -5.
    assert_eq!(mid[2].rotation, Fx((90 + 175) * 65_536));
    assert_eq!(mid[2].scale_y, Fx(131_072), "setup 1 times key 2");
    assert_eq!(mid[2].x, Fx(65_536), "past its last key at 200");
    assert_eq!(mid[2].y, Fx(-65_536), "before its first key at 600");
    assert_eq!(mid[3].shear_x, Fx(deg(10) as i32), "added to setup 0");
    assert_eq!(mid[3].x, setup[3].x, "the head's x is not keyed");
    assert_eq!(mid[3].scale_x, Fx(32_768), "setup 1 times key 0.5");
    let later = at(700, &mut sat);
    assert_eq!(later[2].y, Fx(-32_768));
    assert_eq!(later[2].x, Fx(65_536));
    assert_eq!(at(100, &mut sat)[2].x, Fx(32_768));
    assert_eq!(mid[0], setup[0], "unkeyed bones keep their setup");
    assert_eq!(sat, Sat(0));
}

#[test]
fn scale_saturates() {
    let data = layered();
    let anim = Animation {
        name: "big".into(),
        duration_us: 0,
        timelines: vec![Timeline::Bone {
            bone: 2,
            channel: BoneChannel::ScaleX,
            keys: keys(&[(0, i64::MAX)]),
        }],
    };
    let mut locals: Vec<Local> = data.bones.iter().map(|b| b.setup).collect();
    let mut sat = Sat::default();
    anim.apply_bones(&data.bones, 0, &mut locals, &mut sat);
    assert_eq!(locals[2].scale_x, Fx(i32::MAX));
    assert!(sat.0 >= 1);
}
