//! Rules 11, 14 (Replace at an entry's weight) and 15 without IK: the pose is the setup pose with each track's
//! entry applied over the tracks below it, then world transforms in bone order.

use fixed::{Fx, Sat};
use skel::conformance::{chain, layered};
use skel::{
    Animation, BoneChannel, ColorChannel, Curve, Key, Skeleton, SkeletonData, SkeletonId, Timeline,
    TrackPlay,
};

fn key(time_us: u32, value: i64) -> Key {
    Key {
        time_us,
        value,
        curve: Curve::Linear,
    }
}

fn with(mut data: SkeletonData, name: &str, timelines: Vec<Timeline>) -> SkeletonId {
    data.animations.push(Animation {
        name: name.to_string(),
        duration_us: 1_000_000,
        timelines,
    });
    data.animations.sort_by(|a, b| a.name.cmp(&b.name));
    SkeletonId::leak(data)
}

fn weighted(weight: Fx) -> TrackPlay {
    TrackPlay {
        weight,
        looping: true,
        ..TrackPlay::default()
    }
}

#[test]
fn a_new_skeleton_is_in_its_setup_pose() {
    let id = SkeletonId::leak(chain());
    let pose = Skeleton::new(id, 0, 60, 0).pose();
    assert_eq!(pose.bones, id.data().setup_world().0);
    assert_eq!(pose.saturations, 0);
    assert_eq!(
        pose.draw_order,
        (0..id.data().slots.len() as u16).collect::<Vec<_>>()
    );
}

#[test]
fn tracks_apply_in_order_over_the_lower_ones() {
    let id = SkeletonId::leak(layered());
    let data = id.data();
    let (walk, aim) = (
        data.animation("walk").expect("walk"),
        data.animation("aim").expect("aim"),
    );
    let mut sk = Skeleton::new(id, 0, 60, 0);
    sk.set(0, walk, weighted(Fx::ONE));
    sk.advance(37, &mut Vec::new());
    // 37 ticks at 60 per second: 616,666 microseconds into the one-second walk.
    let mut expect = data.setup_channels();
    data.animations[walk.index()].apply(data, 616_666, &mut expect, &mut Sat::default());
    assert_eq!(sk.channels(&mut Sat::default()), expect);
    // aim starts at tick 37, so at 40 it is three ticks (50,000 microseconds) in.
    sk.set(1, aim, weighted(Fx::ONE));
    sk.advance(40, &mut Vec::new());
    let mut expect = data.setup_channels();
    data.animations[walk.index()].apply(data, 666_666, &mut expect, &mut Sat::default());
    data.animations[aim.index()].apply(data, 50_000, &mut expect, &mut Sat::default());
    let pose = sk.pose();
    assert_eq!(pose.bones, data.world(&expect.locals, &mut Sat::default()));
    assert_eq!(pose.slots, expect.slots);
    assert_eq!(pose.saturations, 0);
}

#[test]
fn a_weight_moves_rotation_the_short_way_and_steps_at_one_half() {
    let base = chain();
    let bone = base.bone("torso_normal").expect("bone").index() as u16;
    let setup = base.bones[usize::from(bone)].setup;
    assert_eq!(setup.rotation, Fx::from_int(90));
    let id = with(
        base,
        "turn",
        vec![
            Timeline::Bone {
                bone,
                channel: BoneChannel::Rotate,
                keys: vec![key(0, 350 << 16)],
            },
            Timeline::Bone {
                bone,
                channel: BoneChannel::X,
                keys: vec![key(0, 2 << 16)],
            },
        ],
    );
    let turn = id.data().animation("turn").expect("turn");
    let mut sk = Skeleton::new(id, 0, 60, 0);
    sk.set(0, turn, weighted(Fx(32768)));
    let local = sk.channels(&mut Sat::default()).locals[usize::from(bone)];
    // Setup 90 degrees, keyed 90 + 350: the short way is 10 degrees back, half of it 5.
    assert_eq!(local.rotation, Fx::from_int(85));
    assert_eq!(local.x, setup.x.add_sat(Fx::ONE));
    sk.set(0, turn, weighted(Fx::ONE));
    let local = sk.channels(&mut Sat::default()).locals[usize::from(bone)];
    assert_eq!(local.rotation, Fx::from_int(440));
}

#[test]
fn attachments_swap_from_half_weight_and_colours_round() {
    let mut base = layered();
    let head = base.slot("head").expect("head").index() as u16;
    base.slots[usize::from(head)].color = game::Rgba::new(255, 255, 255, 255);
    let id = with(
        base,
        "swap",
        vec![
            Timeline::Attachment {
                slot: head,
                keys: vec![(0, Some("head_hurt".to_string()))],
            },
            Timeline::Color {
                slot: head,
                channel: ColorChannel::R,
                keys: vec![key(0, 0)],
            },
        ],
    );
    let swap = id.data().animation("swap").expect("swap");
    let mut sk = Skeleton::new(id, 0, 60, 0);
    let at = |sk: &mut Skeleton, w: i32| {
        sk.set(0, swap, weighted(Fx(w)));
        let slot = sk.pose().slots[usize::from(head)].clone();
        (slot.attachment, slot.color.r)
    };
    let hurt = Some("head_hurt".to_string());
    // 255 toward 0 at 32767/65536 is 127.50195 -> 128; at one half exactly 127.5 -> 128 (ties to even).
    assert_eq!(at(&mut sk, 32767), (Some("head".to_string()), 128));
    assert_eq!(at(&mut sk, 32768), (hurt.clone(), 128));
    assert_eq!(at(&mut sk, 49152), (hurt, 64));
}
