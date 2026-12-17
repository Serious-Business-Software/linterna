//! SK-3a1 (rules 2, 4, 29): `.skel.json` reads, writes canonically, fingerprints and binds.

use fixed::{Fx, Vec2Fx};
use game::{Atlas, AtlasRect, AtlasSprite, Rgba};
use skel::conformance::chain;
use skel::{
    Animation, Attachment, BoneChannel, Curve, DeformKey, EventData, EventValues, IkData, Key,
    Local, MeshVertices, SkelError, SkeletonData, Skin, SlotData, SpriteRef, Timeline,
};
use std::collections::BTreeMap;

static RECTS: [AtlasRect; 2] = [
    AtlasRect {
        page: 0,
        x: 0,
        y: 0,
        w: 8,
        h: 8,
    },
    AtlasRect {
        page: 1,
        x: 8,
        y: 0,
        w: 4,
        h: 4,
    },
];
static ATLAS: Atlas = Atlas {
    pages: &[],
    rects: &RECTS,
    sprites: &[
        AtlasSprite::new("hat", 0, 1),
        AtlasSprite::new("cape", 1, 1),
    ],
};
static OTHER: Atlas = Atlas {
    pages: &[],
    rects: &RECTS,
    sprites: &[
        AtlasSprite::new("cape", 0, 1),
        AtlasSprite::new("hat", 1, 1),
    ],
};

fn any(_: &str) -> bool {
    true
}

fn kinds() -> SkeletonData {
    let mut data = chain();
    data.name = "kinds".into();
    data.source = Some("test 1".into());
    let white = Rgba::rgb(255, 255, 255);
    let mut attachments = BTreeMap::new();
    let half = Vec2Fx::new(Fx::ONE, Fx(-3));
    let region = Attachment::Region {
        sprite: SpriteRef::unbound("hat"),
        frame: 0,
        local: Local::IDENTITY,
        half,
        color: white,
    };
    attachments.insert((0, "hat".to_string()), region);
    let weights = MeshVertices::Weighted(vec![
        vec![
            (0, half, Fx(40_000)),
            (1, Vec2Fx::ZERO, Fx(25_536))
        ];
        3
    ]);
    let mesh = Attachment::Mesh {
        sprite: SpriteRef::unbound("cape"),
        frame: 0,
        uvs: vec![[0, 0], [65535, 0], [0, 65535]],
        triangles: vec![[0, 1, 2]],
        vertices: weights,
        hull: 3,
        color: Rgba::new(1, 2, 3, 4),
    };
    attachments.insert((0, "cape".to_string()), mesh);
    attachments.insert(
        (1, "muzzle".to_string()),
        Attachment::Point {
            x: Fx::ONE,
            y: Fx(-1),
            rotation: Fx(7),
        },
    );
    let plain = MeshVertices::Plain(vec![half; 4]);
    attachments.insert(
        (1, "box".to_string()),
        Attachment::BoundingBox { vertices: plain },
    );
    data.skins = vec![Skin {
        name: "default".into(),
        attachments,
    }];
    data.ik = vec![IkData {
        name: "reach".into(),
        bones: vec![2],
        target: 6,
        mix: Fx::ONE,
        bend_positive: false,
    }];
    data.events = vec![EventData {
        name: "step".into(),
        int: 0,
        string: None,
    }];
    data.slots = vec![
        SlotData {
            name: "body".into(),
            bone: 1,
            color: white,
            attachment: Some("hat".into()),
        },
        SlotData {
            name: "hand".into(),
            bone: 2,
            color: white,
            attachment: None,
        },
    ];
    let key = |time_us, value, curve| Key {
        time_us,
        value,
        curve,
    };
    let deform = DeformKey {
        time_us: 0,
        offsets: vec![half; 3],
        curve: Curve::Stepped,
    };
    let timelines = vec![
        Timeline::Bone {
            bone: 1,
            channel: BoneChannel::ScaleY,
            keys: vec![key(0, -5, Curve::Stepped), key(9, 6, Curve::Linear)],
        },
        Timeline::Attachment {
            slot: 0,
            keys: vec![(0, Some("cape".into())), (10, None)],
        },
        Timeline::Deform {
            slot: 0,
            skin: 0,
            attachment: "cape".into(),
            keys: vec![deform],
        },
        Timeline::DrawOrder {
            keys: vec![(0, Some(vec![1, 0])), (5, None)],
        },
        Timeline::IkBend {
            constraint: 0,
            keys: vec![(0, false)],
        },
        Timeline::Event {
            keys: vec![(
                3,
                0,
                EventValues {
                    int: -2,
                    string: Some("x".into()),
                },
            )],
        },
    ];
    data.animations = vec![
        Animation {
            name: "idle".into(),
            duration_us: 0,
            timelines: vec![],
        },
        Animation {
            name: "walk".into(),
            duration_us: 10,
            timelines,
        },
    ];
    data
}

#[test]
fn round_trips_canonically() {
    for data in [chain(), kinds()] {
        let text = data.to_json();
        assert!(
            !text.contains('\n') && !text.contains("\": ") && !text.contains(", "),
            "no optional whitespace"
        );
        let back = SkeletonData::from_json(&text, &any).expect("reads back");
        assert_eq!(back.to_json(), text, "byte-identical");
        let mut same = data.clone();
        same.fingerprint = back.fingerprint;
        assert_eq!(back, same);
        assert_ne!(back.fingerprint, 0);
    }
    let walk = SkeletonData::from_json(&kinds().to_json(), &any).expect("reads");
    assert_eq!(
        walk.animation("idle").map(|a| a.index()),
        Some(0),
        "sorted by name"
    );
}

#[test]
fn fingerprint_follows_values_not_whitespace() {
    let text = kinds().to_json();
    let a = SkeletonData::from_json(&text, &any).expect("reads");
    let spaced = text.replace(",\"", ", \"").replace(':', " : ");
    let b = SkeletonData::from_json(&format!(" \n{spaced}\n"), &any).expect("reads spaced");
    assert_eq!(a.fingerprint, b.fingerprint);
    let mut changed = kinds();
    changed.bones[1].setup.x = Fx(changed.bones[1].setup.x.raw() + 1);
    let c = SkeletonData::from_json(&changed.to_json(), &any).expect("reads");
    assert_ne!(a.fingerprint, c.fingerprint);
}

#[test]
fn bind_resolves_sprites_and_changes_the_fingerprint() {
    let mut data = SkeletonData::from_json(&kinds().to_json(), &any).expect("reads");
    let unbound = data.fingerprint;
    data.bind(&|name| ATLAS.sprite(name)).expect("binds");
    let hat = &data.skins[0].attachments[&(0, "hat".to_string())];
    let Attachment::Region { sprite, .. } = hat else {
        panic!("region")
    };
    assert_eq!(sprite.id, ATLAS.sprite("hat"));
    assert_ne!(data.fingerprint, unbound);
    let mut other = SkeletonData::from_json(&kinds().to_json(), &any).expect("reads");
    other.bind(&|name| OTHER.sprite(name)).expect("binds");
    assert_ne!(
        other.fingerprint, data.fingerprint,
        "another atlas, another fingerprint"
    );
    let mut missing = SkeletonData::from_json(&kinds().to_json(), &any).expect("reads");
    let err = missing.bind(&|name| {
        if name == "hat" {
            ATLAS.sprite(name)
        } else {
            None
        }
    });
    assert!(
        matches!(err, Err(SkelError::Sprite { ref name, .. }) if name == "cape"),
        "{err:?}"
    );
}

#[test]
fn refuses_what_is_not_the_format() {
    let text = chain().to_json();
    let bad = [
        text.replacen("\"version\":1", "\"version\":2", 1),
        text.replacen("\"name\":\"chain\"", "\"name\":\"chain\",\"extra\":1", 1),
        text.replacen("\"length\":131072", "\"length\":2.5", 1),
        text.replacen(
            "\"inherit\":\"no_scale\"",
            "\"inherit\":\"no_scale_or_reflection\"",
            1,
        ),
        text.replacen("\"x\":65536", "\"x\":65536,\"skew\":1", 1),
        "{".to_string(),
    ];
    for t in bad {
        let err = SkeletonData::from_json(&t, &any);
        assert!(matches!(err, Err(SkelError::Format { .. })), "{t}: {err:?}");
    }
    let dup = kinds()
        .to_json()
        .replacen("\"name\":\"hat\"", "\"name\":\"cape\"", 1);
    assert!(matches!(
        SkeletonData::from_json(&dup, &any),
        Err(SkelError::Format { .. })
    ));
}
