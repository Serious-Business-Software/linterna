//! The colliders of a pack and what its springs feel come back as they were written, packs without them keep their bytes, and
//! damaged ones are refused.

use assets3d::{
    Asset3dError, BodyRules3d, ChunkCodec, ColliderRule3d, FeelRule3d, JOINT_RULES_TAG,
    JointRules3d, L3d2ChunkSpec, L3d2Header, L3dView, SpringRule3d, write_l3d2_container,
};
use fixed::{Angle, Fx, Vec3Fx};

fn spring(joint: u16) -> SpringRule3d {
    SpringRule3d {
        joint,
        tail: Vec3Fx::X,
        hertz: Fx::from_int(8),
        damping: Fx::ratio(1, 2),
        gravity: Fx::from_int(-10),
        drag: Fx::ratio(1, 4),
        parent_drag: Fx::ONE,
        max_angle: Angle::from_degrees(90),
        max_twist: Angle::ZERO,
    }
}

fn joints() -> JointRules3d {
    JointRules3d {
        joints: 4,
        limits: Vec::new(),
        springs: vec![spring(2), spring(3)],
    }
}

fn rules() -> BodyRules3d {
    let thigh = ColliderRule3d {
        joint: 1,
        from: Vec3Fx::ZERO,
        to: Vec3Fx::Y,
        radius: Fx::ratio(1, 4),
        groups: 0b10,
    };
    let ball = ColliderRule3d {
        from: Vec3Fx::X,
        to: Vec3Fx::X,
        radius: Fx(1),
        groups: u32::MAX,
        ..thigh
    };
    BodyRules3d {
        joints: joints(),
        colliders: vec![thigh, ball],
        feels: vec![FeelRule3d {
            joint: 3,
            radius: Fx::ratio(1, 8),
            groups: 0b11,
            wind: Fx::from_int(10),
        }],
    }
}

/// The chunk of [`rules`], written out from the format page.
fn chunk() -> Vec<u8> {
    let one = 1 << 16;
    let spring = |j| {
        [
            j,
            one,
            0,
            0,
            8 * one,
            one / 2,
            -10 * one,
            one / 4,
            one,
            1 << 30,
            0,
        ]
    };
    let mut words = vec![2, 4, 0, 2, 2, 1];
    words.extend(spring(2));
    words.extend(spring(3));
    words.extend([1, 0, 0, 0, 0, one, 0, one / 4, 0b10]);
    words.extend([1, one, 0, 0, one, 0, 0, 1, -1]);
    words.extend([3, one / 8, 0b11, 10 * one]);
    words.iter().flat_map(|w: &i32| w.to_le_bytes()).collect()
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

fn refused(raw: &[u8]) -> &'static str {
    match BodyRules3d::decode(&pack(raw)) {
        Err(Asset3dError::InvalidL3d(why)) => why,
        other => panic!("{other:?}"),
    }
}

#[test]
fn colliders_and_feels_are_the_bytes_of_the_format_page_and_come_back() {
    assert_eq!(rules().encode().unwrap(), chunk());
    let packed = pack(&chunk());
    assert_eq!(BodyRules3d::decode(&packed).unwrap(), rules());
    let view = L3dView::parse(&packed).unwrap();
    assert_eq!(view.body_rules().unwrap(), rules());
    // Who asks for no more than limits and springs gets those.
    assert_eq!(JointRules3d::decode(&packed).unwrap(), joints());
    // Either list alone, and colliders on a skeleton without springs.
    let mut colliders = rules();
    colliders.feels.clear();
    colliders.joints.springs.clear();
    let mut feels = rules();
    feels.colliders.clear();
    for some in [colliders, feels] {
        assert!(!some.is_empty());
        let raw = some.encode().unwrap();
        assert_eq!(raw[0], 2);
        assert_eq!(BodyRules3d::decode(&pack(&raw)).unwrap(), some);
    }
}

#[test]
fn a_pack_without_them_has_the_bytes_and_the_version_of_before() {
    let plain = BodyRules3d {
        joints: joints(),
        ..BodyRules3d::default()
    };
    let raw = plain.encode().unwrap();
    assert_eq!(raw, joints().encode().unwrap());
    assert_eq!((raw[0], raw.len()), (1, 16 + 2 * 44));
    assert_eq!(BodyRules3d::decode(&pack(&raw)).unwrap(), plain);
    assert!(BodyRules3d::default().is_empty());
    // The second version is not for them.
    let mut second = raw.clone();
    second[0] = 2;
    second.splice(16..16, [0; 8]);
    assert_eq!(refused(&second), "joint rule version without need");
    second[0] = 3;
    assert_eq!(refused(&second), "joint rule version");
}

#[test]
fn damaged_chunks_are_refused_before_room_is_made_for_them() {
    // Lists that would be 200 GB long.
    for at in [8, 12, 16, 20] {
        let mut raw = chunk();
        raw[at..at + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(refused(&raw), "joint rule length");
    }
    for len in 0..chunk().len() {
        assert!(BodyRules3d::decode(&pack(&chunk()[..len])).is_err());
    }
    let mut long = chunk();
    long.push(0);
    assert_eq!(refused(&long), "joint rule length");
    // What can be read with one byte changed is written with the same bytes again.
    for at in 0..chunk().len() {
        for bit in 0..8 {
            let mut raw = chunk();
            raw[at] ^= 1 << bit;
            if let Ok(read) = BodyRules3d::decode(&pack(&raw)) {
                assert_eq!(read.encode().unwrap(), raw, "byte {at}");
            }
        }
    }
}

#[test]
fn rules_that_make_no_sense_are_neither_written_nor_read() {
    let why = |change: &dyn Fn(&mut BodyRules3d)| {
        let mut bad = rules();
        change(&mut bad);
        match bad.encode() {
            Err(Asset3dError::InvalidL3d(why)) => why,
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(
        why(&|r| r.colliders[1].radius = Fx::ZERO),
        "radius is not above 0"
    );
    assert_eq!(
        why(&|r| r.colliders[1].radius = Fx(-1)),
        "radius is not above 0"
    );
    assert_eq!(why(&|r| r.colliders[1].joint = 0), "joint rule order");
    assert_eq!(why(&|r| r.colliders[1].joint = 4), "joint rule of no joint");
    assert_eq!(why(&|r| r.feels[0].radius = Fx(-1)), "radius is below 0");
    assert_eq!(
        why(&|r| r.feels[0].wind = Fx(-1)),
        "wind is not from 0 to 10"
    );
    let more = Fx::from_int(10) + Fx(1);
    assert_eq!(why(&|r| r.feels[0].wind = more), "wind is not from 0 to 10");
    let twice = |r: &mut BodyRules3d| r.feels.push(r.feels[0]);
    assert_eq!(why(&twice), "joint rule order");
    let no_spring = "a joint that feels without a spring";
    assert_eq!(why(&|r| r.feels[0].joint = 1), no_spring);
    // And the same in a file: the radius of the first collider, and the joint of the feel.
    let colliders = 24 + 2 * 44;
    let mut raw = chunk();
    raw[colliders + 28..colliders + 32].fill(0);
    assert_eq!(refused(&raw), "radius is not above 0");
    let mut raw = chunk();
    raw[colliders + 2 * 36] = 1;
    assert_eq!(refused(&raw), no_spring);
}
