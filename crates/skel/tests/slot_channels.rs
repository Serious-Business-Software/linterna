//! Skeletal animation contract test 8, the parts after bones (rules 8, 9, 10): colour multiplies the setup colour
//! and rounds to nearest, deform offsets apply per vertex, attachment, draw-order and IK bend keys step, IK mix
//! interpolates, channels keyed at different times stay apart, and skins resolve from the last named skin back to
//! `default`.

use fixed::{Fx, Sat, Vec2Fx};
use skel::conformance::{ik_arm, layered, weighted};
use skel::{Animation, Attachment, ColorChannel, Curve, DeformKey, Key, Skin, Timeline};

fn key(time_us: u32, value: i64) -> Key {
    Key {
        time_us,
        value,
        curve: Curve::Linear,
    }
}

fn anim(timelines: Vec<Timeline>) -> Animation {
    Animation {
        name: "test".to_string(),
        duration_us: 1_000_000,
        timelines,
    }
}

#[test]
fn colour_multiplies_setup_and_rounds_to_nearest() {
    let mut data = weighted();
    let hat = data.slot("hat").expect("hat").index() as u16;
    data.slots[usize::from(hat)].color = game::Rgba::new(200, 10, 255, 255);
    let a = anim(vec![
        Timeline::Color {
            slot: hat,
            channel: ColorChannel::R,
            keys: vec![key(0, 0), key(1_000_000, 255)],
        },
        Timeline::Color {
            slot: hat,
            channel: ColorChannel::B,
            keys: vec![key(0, 1), key(1_000_000, 2)],
        },
        Timeline::Color {
            slot: hat,
            channel: ColorChannel::A,
            keys: vec![key(500_000, 128), key(1_000_000, 0)],
        },
    ]);
    let at = |t| {
        let mut ch = data.setup_channels();
        a.apply(&data, t, &mut ch, &mut Sat::default());
        ch.slots[usize::from(hat)].color
    };
    // Halfway, R interpolates to 127.5 -> 128 (ties to even), then 200 * 128 / 255 = 100.4 -> 100.
    // B interpolates 1 to 2: 1.5 -> 2 (a floor would give 1), then 255 * 2 / 255 = 2.
    // A's first key is at 500 ms: before it, the first key's value; at it, 255 * 128 / 255.
    let c = at(500_000);
    assert_eq!((c.r, c.g, c.b, c.a), (100, 10, 2, 128));
    let c = at(0);
    assert_eq!((c.r, c.g, c.b, c.a), (0, 10, 1, 128));
    let c = at(1_000_000);
    assert_eq!((c.r, c.g, c.b, c.a), (200, 10, 2, 0));
}

#[test]
fn deform_offsets_apply_per_vertex() {
    let data = weighted();
    let patch = data.slot("patch").expect("patch").index() as u16;
    let n = match &data.skins[0].attachments[&(patch, "patch".to_string())] {
        Attachment::Mesh { vertices, .. } => vertices.len(),
        other => panic!("not a mesh: {other:?}"),
    };
    let offsets = |s: i32| -> Vec<Vec2Fx> {
        (0..n as i32)
            .map(|i| Vec2Fx::new(Fx(s * i * 65536), Fx(-s * i * 65536)))
            .collect()
    };
    let a = anim(vec![Timeline::Deform {
        slot: patch,
        skin: 0,
        attachment: "patch".to_string(),
        keys: vec![
            DeformKey {
                time_us: 0,
                offsets: offsets(0),
                curve: Curve::Linear,
            },
            DeformKey {
                time_us: 1_000_000,
                offsets: offsets(4),
                curve: Curve::Linear,
            },
        ],
    }]);
    let mut ch = data.setup_channels();
    assert!(ch.deforms.iter().all(Option::is_none));
    a.apply(&data, 250_000, &mut ch, &mut Sat::default());
    let deform = ch.deforms[usize::from(patch)].as_ref().expect("keyed");
    assert_eq!((deform.skin, deform.attachment.as_str()), (0, "patch"));
    assert_eq!(deform.offsets, offsets(1));
}

#[test]
fn stepped_channels_and_split_keys() {
    let mut data = layered();
    let head = data.slot("head").expect("head").index() as u16;
    let body = data.slot("body").expect("body").index() as u16;
    data.slots[usize::from(body)].color.g = 255;
    let setup_order: Vec<u16> = (0..data.slots.len() as u16).collect();
    let reversed: Vec<u16> = setup_order.iter().rev().copied().collect();
    let a = anim(vec![
        Timeline::Attachment {
            slot: head,
            keys: vec![(200_000, Some("head_hurt".to_string())), (500_000, None)],
        },
        Timeline::DrawOrder {
            keys: vec![(300_000, Some(reversed.clone())), (600_000, None)],
        },
        Timeline::Color {
            slot: body,
            channel: ColorChannel::G,
            keys: vec![key(400_000, 0), key(800_000, 255)],
        },
    ]);
    let at = |t| {
        let mut ch = data.setup_channels();
        a.apply(&data, t, &mut ch, &mut Sat::default());
        let s = &ch.slots;
        (
            s[usize::from(head)].attachment.clone(),
            ch.draw_order.clone(),
            s[usize::from(body)].color.g,
        )
    };
    let hurt = Some("head_hurt".to_string());
    assert_eq!(at(0), (hurt.clone(), reversed.clone(), 0));
    // G runs 0 to 255 from 400 ms to 800 ms: 63.7 and 63.75 both round to 64.
    assert_eq!(at(499_999), (hurt, reversed.clone(), 64));
    assert_eq!(at(500_000), (None, reversed, 64));
    assert_eq!(at(600_000), (None, setup_order.clone(), 128));
    assert_eq!(at(800_000), (None, setup_order, 255));
}

#[test]
fn ik_mix_interpolates_and_bend_steps() {
    let data = ik_arm();
    let a = anim(vec![
        Timeline::IkMix {
            constraint: 0,
            keys: vec![key(0, 0), key(1_000_000, 65536)],
        },
        Timeline::IkBend {
            constraint: 0,
            keys: vec![(0, false), (500_000, true)],
        },
    ]);
    let setup = data.setup_channels();
    assert_eq!(setup.ik[0].mix, data.ik[0].mix);
    assert_eq!(setup.ik[0].bend_positive, data.ik[0].bend_positive);
    let mut ch = setup.clone();
    a.apply(&data, 499_999, &mut ch, &mut Sat::default());
    assert_eq!((ch.ik[0].mix, ch.ik[0].bend_positive), (Fx(32767), false));
    a.apply(&data, 500_000, &mut ch, &mut Sat::default());
    assert_eq!((ch.ik[0].mix, ch.ik[0].bend_positive), (Fx(32768), true));
    assert_eq!(ch.ik[1], setup.ik[1]);
}

#[test]
fn skins_resolve_from_the_last_named_skin_back_to_default() {
    let mut data = layered();
    let body = data.slot("body").expect("body").index() as u16;
    let head = data.slot("head").expect("head").index() as u16;
    let key = (body, "body".to_string());
    let mut extra = data.skins[1].attachments[&key].clone();
    if let Attachment::Region { frame, .. } = &mut extra {
        *frame = 7;
    }
    data.skins.push(Skin {
        name: "extra".to_string(),
        attachments: [(key.clone(), extra.clone())].into_iter().collect(),
    });
    let armor = &data.skins[1].attachments[&key];
    let default = &data.skins[0].attachments[&key];
    assert_eq!(data.resolve(&[], body, "body"), Some((0, default)));
    assert_eq!(data.resolve(&[1], body, "body"), Some((1, armor)));
    assert_eq!(data.resolve(&[1, 2], body, "body"), Some((2, &extra)));
    assert_eq!(data.resolve(&[2, 1], body, "body"), Some((1, armor)));
    let head_region = &data.skins[0].attachments[&(head, "head".to_string())];
    assert_eq!(data.resolve(&[2, 1], head, "head"), Some((0, head_region)));
    assert_eq!(data.resolve(&[1], head, "missing"), None);
    assert_eq!(data.resolve(&[9], body, "body"), Some((0, default)));
}
