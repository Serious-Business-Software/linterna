//! The limits and springs of a pack come back as they were written, old packs have none, and damaged ones are refused.

use assets3d::{
    Asset3dError, AuthoredForward, ChunkCodec, JOINT_RULES_TAG, JointAsset3d, JointRules3d,
    L3d2ChunkSpec, L3d2CookedInput, L3d2Header, L3d2Meta, L3d2Profile, L3dSimBundle, L3dView,
    LimitKind3d, LimitRule3d, ModelAsset3d, ModelSimData, RuleFrom3d, SkinBindAsset3d,
    SpringRule3d, encode_l3d2, encode_l3d2_with_rules, write_l3d2_container,
};
use fixed::{Aabb3, Affine3, Angle, Fx, QuatFx, Vec3Fx};

const JOINTS: u32 = 4;

/// A pack of nothing but a skeleton.
fn input() -> L3d2CookedInput {
    let joint = |i: u16| JointAsset3d {
        name: format!("j{i}"),
        parent: i.checked_sub(1),
        rest_pos: Vec3Fx::X,
        rest_rot: QuatFx::IDENTITY,
        rest_scale: Vec3Fx::ONE,
        inverse_bind: Affine3::IDENTITY,
    };
    L3d2CookedInput {
        profile: L3d2Profile::Portable,
        render_fingerprint: [3; 32],
        sim: L3dSimBundle {
            sim_fingerprint: [4; 32],
            sim: ModelSimData {
                authored_forward: AuthoredForward::NegZ,
                bounds: Aabb3::from_center_half_extents(Vec3Fx::ZERO, Vec3Fx::ONE),
                sockets: Vec::new(),
                equipment_sets: Vec::new(),
                submesh_groups: Vec::new(),
                colliders: Vec::new(),
            },
            skins: vec![SkinBindAsset3d {
                name: "s".into(),
                joints: (0..JOINTS as u16).map(joint).collect(),
                root_transform: Affine3::IDENTITY,
            }],
            clips: Vec::new(),
            morph_count: 0,
            default_morph_weights: Vec::new(),
        },
        meta: L3d2Meta {
            submeshes: Vec::new(),
            materials: Vec::new(),
            textures: Vec::new(),
        },
        vertex_bytes: Vec::new(),
        index_bytes: Vec::new(),
        morphs: Vec::new(),
        tex_bytes: Vec::new(),
        debug_edges: None,
        geometry_codec: ChunkCodec::Raw,
        tex_codec: ChunkCodec::Raw,
    }
}

fn degrees(d: i32) -> Angle {
    Angle::from_degrees(d)
}

fn rules() -> JointRules3d {
    let cone = |side| LimitKind3d::Cone {
        axis: Vec3Fx::X,
        center: Vec3Fx::Y,
        swing: degrees(66),
        side,
        twist_min: degrees(-20),
        twist_max: Angle::HALF_TURN,
    };
    JointRules3d {
        joints: JOINTS,
        limits: vec![
            LimitRule3d {
                joint: 0,
                from: RuleFrom3d::Rest,
                kind: cone(None),
            },
            LimitRule3d {
                joint: 1,
                from: RuleFrom3d::Straight(Vec3Fx::ZERO),
                kind: LimitKind3d::Hinge {
                    axis: Vec3Fx::Z,
                    min: degrees(0),
                    max: degrees(150),
                },
            },
            LimitRule3d {
                joint: 3,
                from: RuleFrom3d::Rotation(QuatFx::from_axis_angle(Vec3Fx::Z, degrees(30))),
                kind: cone(Some((Vec3Fx::Z, degrees(30)))),
            },
        ],
        springs: vec![SpringRule3d {
            joint: 2,
            tail: Vec3Fx::X,
            hertz: Fx::from_int(8),
            damping: Fx::ratio(1, 2),
            gravity: Fx::from_int(-10),
            drag: Fx::ratio(1, 4),
            parent_drag: Fx::ONE,
            max_angle: degrees(25),
            max_twist: Angle::HALF_TURN,
        }],
    }
}

/// The chunk of [`rules`], written out from the format page.
fn chunk() -> Vec<u8> {
    let mut out = Vec::new();
    let mut words = |list: &[i32]| list.iter().for_each(|w| out.extend(w.to_le_bytes()));
    let turn = |d: i64| ((d << 32) + 180).div_euclid(360) as i32;
    let one = 1 << 16;
    // Version 1, 4 joints, 3 limits, 1 spring.
    words(&[1, 4, 3, 1]);
    // Joint, kind and where it counts from share a word.
    words(&[1 << 16, 0, 0, 0, 0, one, 0, 0, 0, one, 0, 0, 0, 0]);
    words(&[turn(-20), i32::MIN, turn(66), 0]);
    words(&[1 | 2 << 24, 0, 0, 0, 0, 0, 0, one, 0, 0, 0, 0, 0, 0]);
    words(&[0, turn(150), 0, 0]);
    let [_, _, z, w] = QuatFx::from_axis_angle(Vec3Fx::Z, degrees(30)).components_q30();
    words(&[
        3 | 2 << 16 | 1 << 24,
        0,
        0,
        z,
        w,
        one,
        0,
        0,
        0,
        one,
        0,
        0,
        0,
        one,
    ]);
    words(&[turn(-20), i32::MIN, turn(66), turn(30)]);
    words(&[
        2,
        one,
        0,
        0,
        8 * one,
        one / 2,
        -10 * one,
        one / 4,
        one,
        turn(25),
        i32::MIN,
    ]);
    out
}

/// A pack whose only chunk is one of rules.
fn pack(raw: &[u8]) -> Vec<u8> {
    let chunk = L3d2ChunkSpec {
        tag: JOINT_RULES_TAG,
        codec: ChunkCodec::Raw,
        align_log2: 4,
        flags: 0,
        raw,
    };
    write_l3d2_container(&L3d2Header::default(), &[chunk]).unwrap()
}

#[test]
fn rules_are_the_bytes_of_the_format_page_and_come_back() {
    assert_eq!(rules().encode().unwrap(), chunk());
    assert_eq!(JointRules3d::decode(&pack(&chunk())).unwrap(), rules());
    let bytes = encode_l3d2_with_rules(&input(), &[], None, &rules()).unwrap();
    assert_eq!(JointRules3d::decode(&bytes).unwrap(), rules());
    let view = L3dView::parse(&bytes).unwrap();
    assert_eq!(view.chunk_bytes(JOINT_RULES_TAG).unwrap(), chunk());
    view.verify_full_sha256().unwrap();
}

#[test]
fn a_pack_without_rules_is_as_it_was_and_the_rest_of_one_with_them_too() {
    let none = JointRules3d::default();
    assert!(none.is_empty() && !rules().is_empty());
    let plain = encode_l3d2(&input()).unwrap();
    assert_eq!(
        encode_l3d2_with_rules(&input(), &[], None, &none).unwrap(),
        plain
    );
    assert_eq!(JointRules3d::decode(&plain).unwrap(), none);
    // The older kind of file has no chunks at all.
    let old = ModelAsset3d::decode_l3d(&plain).unwrap().encode_l3d();
    assert_eq!(&old[..4], b"L3D1");
    assert_eq!(JointRules3d::decode(&old).unwrap(), none);

    let with = encode_l3d2_with_rules(&input(), &[], None, &rules()).unwrap();
    let [a, b] = [&with, &plain].map(|b| L3dSimBundle::decode(b).unwrap());
    assert_eq!(a, b);
    let [plain, with] = [&plain, &with].map(|b| L3dView::parse(b).unwrap());
    for tag in [*b"SIM0", *b"META", *b"VERT", *b"INDX", *b"TEXD"] {
        assert_eq!(
            plain.chunk_bytes(tag).unwrap(),
            with.chunk_bytes(tag).unwrap()
        );
    }
}

fn refused(raw: &[u8]) -> &'static str {
    match JointRules3d::decode(&pack(raw)) {
        Err(Asset3dError::InvalidL3d(why)) => why,
        other => panic!("{other:?}"),
    }
}

#[test]
fn damaged_rules_are_refused() {
    let good = chunk();
    for len in 0..good.len() {
        refused(&good[..len]);
    }
    refused(&[good.clone(), vec![0]].concat());
    let with = |changes: &[(usize, u32)]| {
        let mut bad = good.clone();
        for &(at, word) in changes {
            bad[at..at + 4].copy_from_slice(&word.to_le_bytes());
        }
        bad
    };
    let (cone, hinge, oval, spring) = (16, 16 + 72, 16 + 144, 16 + 216);
    let high = i32::MAX as u32;
    // As many as a file could never hold, which must not be reserved.
    for (at, word) in [
        (0, 2),
        (0, 1 << 16 | 1),
        (4, 0),
        (4, 3),
        (4, 65_537),
        (8, u32::MAX),
        (12, u32::MAX),
    ] {
        refused(&with(&[(at, word)]));
    }
    refused(&with(&[(8, 0x8000_0000), (12, 0x8000_0000)]));
    for (what, at, word) in [
        ("a joint that is not there", oval, 4 | 2 << 16 | 1 << 24),
        ("a joint twice", hinge, 2 << 24),
        ("a kind", cone, 3 << 16),
        ("a start", cone, 1 << 16 | 3 << 24),
        ("a start of nothing", cone + 4, 1),
        ("a fourth part of a direction", hinge + 16, 1),
        ("a rotation that is none", oval + 16, 0),
        ("an axis of no length", hinge + 28, 0),
        ("a center of no length", cone + 36, 0),
        ("a center of a hinge", hinge + 32, 1),
        ("a side of a round cone", cone + 44, 1),
        ("a side of no length", oval + 52, 0),
        ("ends the wrong way round", hinge + 60, u32::MAX),
        ("twists the wrong way round", cone + 60, 0x9000_0000),
        ("a swing of a hinge", hinge + 64, 1),
        ("a swing past half a turn", cone + 64, 0x8000_0001),
        ("a second swing of a round cone", cone + 68, 1),
        ("a second swing past half a turn", oval + 68, u32::MAX),
        ("something beside the joint", spring, 2 | 1 << 16),
        ("a spring without a joint", spring, 9),
        ("too few swings a second", spring + 16, 0),
        ("too many", spring + 16, high),
        ("too little damping", spring + 20, 0),
        ("too much", spring + 20, high),
        ("too much gravity", spring + 24, high),
        ("too much the other way", spring + 24, 0x8000_0000),
        ("a share below 0", spring + 28, u32::MAX),
        ("a share above 1", spring + 28, 65_537),
        ("a parent's share below 0", spring + 32, u32::MAX),
        ("a parent's share above 1", spring + 32, 65_537),
        ("an angle past half a turn", spring + 36, 0x8000_0001),
        ("a twist past half a turn", spring + 40, 0x8000_0001),
    ] {
        assert!(!refused(&with(&[(at, word)])).is_empty(), "{what}");
    }
    // The side along the middle, and against it.
    for y in [1, -65_536i32 as u32] {
        refused(&with(&[(oval + 48, y), (oval + 52, 0)]));
    }
}

#[test]
fn any_word_in_any_place_is_an_answer() {
    let good = chunk();
    for at in (0..good.len()).step_by(4) {
        for word in [0, 1, 0x7FFF_FFFF, 0x8000_0000, u32::MAX] {
            let mut bad = good.clone();
            bad[at..at + 4].copy_from_slice(&word.to_le_bytes());
            // What is accepted is written as it was read.
            if let Ok(read) = JointRules3d::decode(&pack(&bad)) {
                assert_eq!(read.encode().unwrap(), bad, "{at}: {word:x}");
            }
        }
    }
}

#[test]
fn rules_that_could_not_be_read_are_not_written() {
    let mut twice = rules();
    twice.limits[1].joint = 0;
    assert!(twice.encode().is_err());
    let mut far = rules();
    far.springs[0].joint = 4;
    assert!(far.encode().is_err());
    let mut other = rules();
    other.joints = 5;
    assert!(other.encode().is_ok());
    // But not beside a skeleton of four joints.
    assert!(encode_l3d2_with_rules(&input(), &[], None, &other).is_err());
}
