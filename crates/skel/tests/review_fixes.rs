//! Review fixes for rules 2, 4, 5 and 6: atlas content in the fingerprint, strict colours, raw `Fx` key values,
//! capped lists, baking only validated curves, and the inherit modes under a parent that is not a reflection.

use fixed::{Affine, Fx, Sat};
use game::{Atlas, AtlasRect, AtlasSprite};
use skel::conformance::{chain, layered};
use skel::{Curve, EventData, Inherit, SkelError, SkeletonData, Timeline, compose};

static RECTS: [AtlasRect; 1] = [AtlasRect::new(0, 0, 0, 4, 4)];
static SPRITES: [AtlasSprite; 7] = [
    AtlasSprite::new("leg", 0, 1),
    AtlasSprite::new("body", 0, 1),
    AtlasSprite::new("head", 0, 1),
    AtlasSprite::new("arm", 0, 1),
    AtlasSprite::new("shadow", 0, 1),
    AtlasSprite::new("armor", 0, 1),
    AtlasSprite::new("patch", 0, 1),
];
static PLAIN: Atlas = Atlas {
    pages: &[&[1, 2, 3, 4, 5]],
    rects: &RECTS,
    sprites: &SPRITES,
};
static SWAPPED: Atlas = Atlas {
    pages: &[&[1, 2, 3, 4, 6]],
    rects: &RECTS,
    sprites: &SPRITES,
};

fn any(_: &str) -> bool {
    true
}

fn invalid(result: Result<SkeletonData, SkelError>, item: &str, reason: &str) {
    match result {
        Err(SkelError::Invalid { item: i, reason: r }) => {
            assert!(i.contains(item) && r.contains(reason), "{i}: {r}");
        }
        other => panic!("expected {item}: {reason}, got {other:?}"),
    }
}

#[test]
fn two_atlases_with_one_layout_have_two_fingerprints() {
    let mut a = layered();
    let mut b = layered();
    a.bind(&|n| PLAIN.sprite(n)).expect("binds");
    b.bind(&|n| SWAPPED.sprite(n)).expect("binds");
    assert_ne!(a.fingerprint, b.fingerprint);
    let mut again = layered();
    again.bind(&|n| PLAIN.sprite(n)).expect("binds");
    assert_eq!(again.fingerprint, a.fingerprint);
}

#[test]
fn colours_refuse_unknown_fields() {
    let text = layered().to_json();
    assert!(SkeletonData::from_json(&text, &any).is_ok());
    let at = text.find(r#""a":"#).expect("a colour");
    let junk = format!("{}\"junk\":5,{}", &text[..at], &text[at..]);
    assert!(matches!(
        SkeletonData::from_json(&junk, &any),
        Err(SkelError::Format { .. })
    ));
}

#[test]
fn bone_key_values_are_raw_fx() {
    let mut data = layered();
    let keys = data.animations.iter_mut().find_map(|a| {
        a.timelines.iter_mut().find_map(|t| match t {
            Timeline::Bone { keys, .. } => Some(keys),
            _ => None,
        })
    });
    keys.expect("a bone timeline")[0].value = i64::from(i32::MAX) + 1;
    invalid(
        SkeletonData::from_json(&data.to_json(), &any),
        "timeline",
        "raw Fx",
    );
}

#[test]
fn every_list_is_capped() {
    let mut data = chain();
    data.events = (0..1025)
        .map(|i| EventData {
            name: format!("e{i}"),
            int: 0,
            string: None,
        })
        .collect();
    invalid(SkeletonData::from_json(&data.to_json(), &any), "events", "");
}

#[test]
fn a_bezier_between_keys_out_of_order_is_refused_not_baked() {
    let mut data = layered();
    let keys = data.animations.iter_mut().find_map(|a| {
        a.timelines.iter_mut().find_map(|t| match t {
            Timeline::Bone { keys, .. } if matches!(keys[0].curve, Curve::Bezier(_)) => Some(keys),
            _ => None,
        })
    });
    let keys = keys.expect("a Bezier bone timeline");
    keys[0].time_us = keys[1].time_us + 1;
    invalid(
        SkeletonData::from_json(&data.to_json(), &any),
        "timeline",
        "strictly increasing",
    );
}

#[test]
fn inherit_modes_under_a_rotated_scaled_parent() {
    let f = Fx::from_int;
    // Rotated a quarter turn with scale (2, 3): determinant 6.
    let parent = Affine {
        a: f(0),
        b: f(-3),
        c: f(2),
        d: f(0),
        tx: f(10),
        ty: f(20),
    };
    let local = Affine {
        tx: f(1),
        ..Affine::IDENTITY
    };
    let mut sat = Sat::default();
    let world = |inherit, sat: &mut Sat| compose(parent, local, inherit, sat);
    let expect = |a, b, c, d| Affine {
        a: f(a),
        b: f(b),
        c: f(c),
        d: f(d),
        tx: f(10),
        ty: f(22),
    };
    assert_eq!(world(Inherit::Normal, &mut sat), expect(0, -3, 2, 0));
    assert_eq!(world(Inherit::NoRotation, &mut sat), expect(2, 0, 0, 3));
    assert_eq!(world(Inherit::NoScale, &mut sat), expect(0, -1, 1, 0));
    assert_eq!(
        world(Inherit::OnlyTranslation, &mut sat),
        expect(1, 0, 0, 1)
    );
    assert_eq!(sat, Sat(0));
}
