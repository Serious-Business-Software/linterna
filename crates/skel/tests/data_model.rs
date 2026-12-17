//! SK-2a: the seam's data types hold a skeleton with every attachment and timeline kind.

use fixed::{Fx, Vec2Fx};
use game::Rgba;
use skel::{
    Animation, Attachment, BoneChannel, BoneData, ColorChannel, Curve, DeformKey, EventData,
    EventValues, IkData, Inherit, Key, Local, MeshVertices, SkeletonData, Skin, SlotData,
    SpriteRef, Timeline,
};
use std::collections::BTreeMap;

fn bone(name: &str, parent: Option<u16>) -> BoneData {
    BoneData {
        name: name.into(),
        parent,
        length: Fx::ONE,
        setup: Local::IDENTITY,
        inherit: Inherit::default(),
    }
}

#[test]
fn data_holds_every_kind() {
    let white = Rgba::rgb(255, 255, 255);
    let mut attachments = BTreeMap::new();
    let quad = Attachment::Region {
        sprite: SpriteRef::unbound("hat"),
        frame: 0,
        local: Local::IDENTITY,
        half: Vec2Fx::new(Fx::ONE, Fx::ONE),
        color: white,
    };
    attachments.insert((0, "hat".to_string()), quad);
    let weighted = MeshVertices::Weighted(vec![vec![(0, Vec2Fx::ZERO, Fx::ONE)]; 3]);
    let mesh = Attachment::Mesh {
        sprite: SpriteRef::unbound("cape"),
        frame: 0,
        uvs: vec![[0, 0], [65535, 0], [0, 65535]],
        triangles: vec![[0, 1, 2]],
        vertices: weighted,
        hull: 3,
        color: white,
    };
    attachments.insert((0, "cape".to_string()), mesh);
    attachments.insert(
        (0, "muzzle".to_string()),
        Attachment::Point {
            x: Fx::ONE,
            y: Fx::ZERO,
            rotation: Fx::ZERO,
        },
    );
    let plain = MeshVertices::Plain(vec![Vec2Fx::ZERO; 4]);
    attachments.insert(
        (0, "box".to_string()),
        Attachment::BoundingBox { vertices: plain },
    );
    let key = |time_us, value| Key {
        time_us,
        value,
        curve: Curve::Linear,
    };
    let walk = Animation {
        name: "walk".into(),
        duration_us: 1_000_000,
        timelines: vec![
            Timeline::Bone {
                bone: 1,
                channel: BoneChannel::Rotate,
                keys: vec![key(0, 0), key(500_000, 655_360)],
            },
            Timeline::Color {
                slot: 0,
                channel: ColorChannel::A,
                keys: vec![key(0, 255)],
            },
            Timeline::Attachment {
                slot: 0,
                keys: vec![(0, Some("hat".into())), (10, None)],
            },
            Timeline::Deform {
                slot: 0,
                skin: 0,
                attachment: "cape".into(),
                keys: vec![DeformKey {
                    time_us: 0,
                    offsets: vec![Vec2Fx::ZERO; 3],
                    curve: Curve::Stepped,
                }],
            },
            Timeline::DrawOrder {
                keys: vec![(0, Some(vec![0])), (5, None)],
            },
            Timeline::IkMix {
                constraint: 0,
                keys: vec![key(0, 65_536)],
            },
            Timeline::IkBend {
                constraint: 0,
                keys: vec![(0, true)],
            },
            Timeline::Event {
                keys: vec![(
                    0,
                    0,
                    EventValues {
                        int: 1,
                        string: None,
                    },
                )],
            },
        ],
    };
    let data = SkeletonData {
        name: "kinds".into(),
        bones: vec![
            bone("root", None),
            bone("arm", Some(0)),
            bone("target", Some(0)),
        ],
        slots: vec![SlotData {
            name: "body".into(),
            bone: 1,
            color: white,
            attachment: Some("hat".into()),
        }],
        skins: vec![Skin {
            name: "default".into(),
            attachments,
        }],
        animations: vec![walk],
        ik: vec![IkData {
            name: "reach".into(),
            bones: vec![1],
            target: 2,
            mix: Fx::ONE,
            bend_positive: true,
        }],
        events: vec![EventData {
            name: "step".into(),
            int: 0,
            string: Some("left".into()),
        }],
        source: None,
        fingerprint: 0,
    };
    let copy = data.clone();
    assert_eq!(copy, data);
    let cape = &data.skins[0].attachments[&(0, "cape".to_string())];
    let Attachment::Mesh { vertices, .. } = cape else {
        panic!("a mesh")
    };
    assert_eq!(vertices.len(), 3);
    assert!(!vertices.is_empty());
    assert_eq!(Local::IDENTITY.scale_x, Fx::ONE);
    assert_eq!(Inherit::default(), Inherit::Normal);
    assert_eq!(SpriteRef::unbound("hat").id, None);
}
