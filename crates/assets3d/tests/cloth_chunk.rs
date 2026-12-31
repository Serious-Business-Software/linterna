//! The cloth of a pack is the bytes of the cloth contract and comes back, packs without it and readers that do not know it are
//! as before, and damaged ones are refused (CLO-30).

use assets3d::{
    Asset3dError, AuthoredForward, BodyRules3d, CLOTH_TAG, ChunkCodec, ClothFeelRule3d,
    ClothRowRule3d, ClothRules3d, ClothSheetRule3d, ColliderRule3d, JOINT_RULES_TAG, JointAsset3d,
    JointRules3d, L3d2ChunkSpec, L3d2CookedInput, L3d2Header, L3d2Meta, L3d2Profile, L3dSimBundle,
    L3dView, ModelAsset3d, ModelSimData, SkinBindAsset3d, encode_l3d2_with_cloth,
    encode_l3d2_with_rules, write_l3d2_container,
};
use fixed::{Aabb3, Affine3, Angle, Fx, QuatFx, Vec3Fx};

const ONE: i32 = 1 << 16;
const JOINTS: u16 = 9;
const SHEET: usize = 16;
const ROWS: usize = SHEET + 2 * 68;

fn whole(v: i32) -> Fx {
    Fx::from_int(v)
}

fn feel() -> ClothFeelRule3d {
    ClothFeelRule3d {
        hertz: [whole(3), whole(2)],
        damping: whole(4),
        gravity: whole(-5),
        drag: Fx::ratio(1, 2),
        wind: whole(6),
        radius: Fx::ratio(1, 4),
        groups: 0x8000_0001,
        back: [whole(7), whole(8)],
        bend: Angle::from_degrees(45),
        swing: Angle::from_degrees(90),
        fold: Fx::ratio(1, 8),
        give: whole(2),
        shear: whole(3),
    }
}

fn row(first: u16, last: u16) -> ClothRowRule3d {
    ClothRowRule3d {
        first,
        last,
        tail: Vec3Fx::Y,
        out: Vec3Fx::Z,
    }
}

/// A ring of three rows and a strip.
fn cloth() -> ClothRules3d {
    let ring = ClothSheetRule3d {
        rows: vec![row(1, 2), row(3, 4), row(5, 6)],
        closed: true,
        feel: feel(),
    };
    let strip = ClothSheetRule3d {
        rows: vec![ClothRowRule3d {
            tail: Vec3Fx::ZERO,
            ..row(8, 8)
        }],
        closed: false,
        feel: feel(),
    };
    ClothRules3d {
        joints: JOINTS.into(),
        sheets: vec![ring, strip],
    }
}

/// The chunk of [`cloth`], written out from the tables of the contract.
fn chunk() -> Vec<u8> {
    let mut words = vec![1, i32::from(JOINTS), 2, 4];
    for (closed, rows) in [(1, 3), (0, 1)] {
        words.extend([closed, rows, 3 * ONE, 2 * ONE]);
        words.extend([4 * ONE, -5 * ONE, ONE / 2, 6 * ONE, ONE / 4]);
        words.extend([i32::MIN + 1, 7 * ONE, 8 * ONE, 1 << 29, 1 << 30]);
        words.extend([ONE / 8, 2 * ONE, 3 * ONE]);
    }
    // The sheet and the first joint share a word, and so do the last joint and the 0.
    for (sheet, first, last) in [(0, 1, 2), (0, 3, 4), (0, 5, 6), (1, 8, 8)] {
        words.extend([sheet | first << 16, last]);
        words.extend([0, ONE * (1 - sheet), 0, 0, 0, ONE]);
    }
    words.iter().flat_map(|w: &i32| w.to_le_bytes()).collect()
}

fn spec(tag: [u8; 4], raw: &[u8]) -> L3d2ChunkSpec<'_> {
    L3d2ChunkSpec {
        tag,
        codec: ChunkCodec::Raw,
        align_log2: 4,
        flags: 0,
        raw,
    }
}

/// A pack whose only chunk is one of cloth.
fn pack(raw: &[u8]) -> Vec<u8> {
    write_l3d2_container(&L3d2Header::default(), &[spec(CLOTH_TAG, raw)]).unwrap()
}

fn refused(raw: &[u8]) -> &'static str {
    match ClothRules3d::decode(&pack(raw)) {
        Err(Asset3dError::InvalidL3d(why)) => why,
        other => panic!("{other:?}"),
    }
}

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
                joints: (0..JOINTS).map(joint).collect(),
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

fn body() -> BodyRules3d {
    BodyRules3d {
        joints: JointRules3d {
            joints: JOINTS.into(),
            ..JointRules3d::default()
        },
        colliders: vec![ColliderRule3d {
            joint: 0,
            from: Vec3Fx::ZERO,
            to: Vec3Fx::Y,
            radius: Fx::ONE,
            groups: 1,
        }],
        feels: Vec::new(),
    }
}

#[test]
fn cloth_is_the_bytes_of_the_contract_and_comes_back() {
    assert_eq!(chunk().len(), 16 + 68 * 2 + 32 * 4);
    assert_eq!(cloth().encode().unwrap(), chunk());
    assert_eq!(ClothRules3d::decode(&pack(&chunk())).unwrap(), cloth());
    let bytes = encode_l3d2_with_cloth(&input(), &[], None, &body(), &cloth()).unwrap();
    let view = L3dView::parse(&bytes).unwrap();
    assert_eq!(view.chunk_bytes(CLOTH_TAG).unwrap(), chunk());
    assert_eq!(view.cloth_rules().unwrap(), cloth());
    view.verify_full_sha256().unwrap();
}

#[test]
fn a_pack_without_cloth_has_the_bytes_of_before() {
    let none = ClothRules3d::default();
    assert!(none.is_empty() && !cloth().is_empty());
    let plain = encode_l3d2_with_rules(&input(), &[], None, &body()).unwrap();
    let with_none = encode_l3d2_with_cloth(&input(), &[], None, &body(), &none).unwrap();
    assert_eq!(with_none, plain);
    assert_eq!(ClothRules3d::decode(&plain).unwrap(), none);
    // The older kind of file has no chunks at all.
    let old = ModelAsset3d::decode_l3d(&plain).unwrap().encode_l3d();
    assert_eq!(&old[..4], b"L3D1");
    assert_eq!(ClothRules3d::decode(&old).unwrap(), none);
}

#[test]
fn what_does_not_know_cloth_reads_the_rest_as_before() {
    let plain = encode_l3d2_with_rules(&input(), &[], None, &body()).unwrap();
    let with = encode_l3d2_with_cloth(&input(), &[], None, &body(), &cloth()).unwrap();
    // The version of the file and that of `JNTR`, by which an older reader goes, are the same.
    assert_eq!(with[..6], plain[..6]);
    let [a, b] = [&plain, &with].map(|bytes| {
        let view = L3dView::parse(bytes).unwrap();
        let rules = view.chunk_bytes(JOINT_RULES_TAG).unwrap().into_owned();
        assert_eq!(BodyRules3d::decode(bytes).unwrap(), body());
        (
            rules,
            L3dSimBundle::decode(bytes).unwrap(),
            ModelAsset3d::decode_l3d(bytes).unwrap().encode_l3d(),
        )
    });
    assert_eq!(a, b);
    // The same with a name in the place of `CLTH` that nobody knows, even around a chunk that is broken.
    let sim = assets3d::encode_sim0(&input().sim);
    let chunks = [spec(*b"SIM0", &sim), spec(*b"ZZZZ", &[1, 2, 3])];
    let head = L3d2Header {
        sim_fingerprint: input().sim.sim_fingerprint,
        ..L3d2Header::default()
    };
    let strange = write_l3d2_container(&head, &chunks).unwrap();
    assert!(ClothRules3d::decode(&strange).unwrap().is_empty());
    assert_eq!(L3dSimBundle::decode(&strange).unwrap().skins, a.1.skins);
}

#[test]
fn damaged_lengths_are_refused_before_room_is_made_for_them() {
    let good = chunk();
    for len in 0..good.len() {
        assert!(!refused(&good[..len]).is_empty());
    }
    assert_eq!(refused(&[good.clone(), vec![0]].concat()), "cloth length");
    let with = |changes: &[(usize, u32)]| {
        let mut bad = good.clone();
        for &(at, word) in changes {
            bad[at..at + 4].copy_from_slice(&word.to_le_bytes());
        }
        bad
    };
    // As many as a file could never hold.
    for at in [8, 12] {
        assert_eq!(refused(&with(&[(at, u32::MAX)])), "cloth length");
    }
    assert_eq!(
        refused(&with(&[(8, 1 << 31), (12, 1 << 31)])),
        "cloth length"
    );
    // A sheet that claims more rows than there are, alone and with another that seems to make up for it.
    assert_eq!(refused(&with(&[(SHEET + 4, u32::MAX)])), "cloth row count");
    let two = [(SHEET + 4, u32::MAX), (SHEET + 68 + 4, 5)];
    assert_eq!(refused(&with(&two)), "cloth row count");
    let mut empty = good[..16].to_vec();
    empty[8..].fill(0);
    assert_eq!(refused(&empty), "cloth without a sheet");
    // Lists that are there, but longer than a rig may have.
    let long = |sheets: usize, rows: usize| {
        let mut raw = good[..16].to_vec();
        raw[8..12].copy_from_slice(&(sheets as u32).to_le_bytes());
        raw[12..].copy_from_slice(&(rows as u32).to_le_bytes());
        raw.resize(16 + 68 * sheets + 32 * rows, 0);
        raw
    };
    assert_eq!(refused(&long(129, 129)), "more than 128 sheets of cloth");
    assert_eq!(refused(&long(1, 513)), "more than 1024 points of cloth");
}

#[test]
fn a_damaged_number_is_refused_by_its_name() {
    let good = chunk();
    let strip = SHEET + 68;
    let high = i32::MAX as u32;
    let low = u32::MAX;
    for (at, word, why) in [
        (0, 0, "cloth version"),
        (0, 2, "cloth version"),
        (0, 1 << 16 | 1, "cloth reserved"),
        (4, 0, "cloth joint count"),
        (4, 65_537, "cloth joint count"),
        (4, 8, "a row of cloth on no joint"),
        (strip, 2, "cloth closed is not 0 or 1"),
        (
            strip,
            1,
            "a closed sheet of cloth with fewer than three rows",
        ),
        (strip + 8, low, "hertz is not from 0 to 20"),
        (strip + 12, high, "hertz is not from 0 to 20"),
        (strip + 16, low, "damping is not from 0 to 60"),
        (strip + 20, high, "gravity is not from -200 to 200"),
        (strip + 24, 65_537, "drag is not from 0 to 1"),
        (strip + 28, high, "wind is not from 0 to 10"),
        (strip + 32, low, "radius is not from 0 to 4"),
        (strip + 40, low, "back is not from 0 to 32"),
        (strip + 44, high, "back is not from 0 to 32"),
        (strip + 48, 0x8000_0001, "bend is above 180 degrees"),
        (strip + 52, 0x8000_0001, "swing is above 180 degrees"),
        (strip + 56, 65_537, "fold is not from 0 to 1"),
        (strip + 60, 65_535, "give is not from 1 to 4"),
        (strip + 64, high, "shear is not from 1 to 4"),
        (ROWS, 1 | 1 << 16, "cloth row order"),
        (ROWS, 9 << 16, "a row of cloth on no joint"),
        (ROWS, 3 << 16, "a joint that is in a cloth twice"),
        (ROWS + 4, 2 | 1 << 16, "cloth reserved"),
        (ROWS + 28, 0, "a row of cloth whose out has no length"),
    ] {
        let mut bad = good.clone();
        bad[at..at + 4].copy_from_slice(&word.to_le_bytes());
        assert_eq!(refused(&bad), why, "byte {at}");
    }
}

/// What can be read is written with the same bytes again, and the rest is an error and not a panic.
fn answered(raw: &[u8]) {
    if let Ok(read) = ClothRules3d::decode(&pack(raw)) {
        assert_eq!(read.encode().unwrap(), raw);
    }
}

#[test]
fn any_bytes_are_an_answer() {
    let good = chunk();
    for at in 0..good.len() {
        for bit in 0..8 {
            let mut raw = good.clone();
            raw[at] ^= 1 << bit;
            answered(&raw);
        }
    }
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for _ in 0..4000 {
        // Noise alone, noise under a head that fits it, and a good chunk with a few words of noise, cut somewhere or not.
        let noise: Vec<u8> = (0..next() % 400).map(|_| next() as u8).collect();
        answered(&noise);
        let (sheets, rows) = (next() % 4, next() % 6);
        let mut fits = good[..16].to_vec();
        fits[8] = sheets as u8;
        fits[12] = rows as u8;
        fits.extend((0..68 * sheets + 32 * rows).map(|_| next() as u8));
        answered(&fits);
        let mut some = good.clone();
        for _ in 0..1 + next() % 3 {
            let at = 4 * (next() as usize % (some.len() / 4));
            some[at..at + 4].copy_from_slice(&(next() as u32).to_le_bytes());
        }
        answered(&some);
        some.truncate(next() as usize % some.len());
        answered(&some);
    }
}

#[test]
fn cloth_that_could_not_be_read_is_not_written() {
    let why = |change: &dyn Fn(&mut ClothRules3d)| {
        let mut bad = cloth();
        change(&mut bad);
        match bad.encode() {
            Err(Asset3dError::InvalidL3d(why)) => why,
            other => panic!("{other:?}"),
        }
    };
    let none = why(&|c| c.sheets.clear());
    assert_eq!(none, "cloth without a sheet");
    let no_rows = why(&|c| c.sheets[1].rows.clear());
    assert_eq!(no_rows, "a sheet of cloth without rows");
    let two = why(&|c| c.sheets[0].rows.truncate(2));
    assert_eq!(two, "a closed sheet of cloth with fewer than three rows");
    let twice = why(&|c| c.sheets[1].rows[0] = row(6, 8));
    assert_eq!(twice, "a joint that is in a cloth twice");
    let thick = why(&|c| c.sheets[1].feel.radius = whole(4) + Fx(1));
    assert_eq!(thick, "radius is not from 0 to 4");
    let sheets = why(&|c| c.sheets = vec![c.sheets[1].clone(); 129]);
    assert_eq!(sheets, "more than 128 sheets of cloth");
    let rows = why(&|c| c.sheets[0].rows = vec![row(1, 2); 512]);
    assert_eq!(rows, "more than 1024 points of cloth");
    // And not beside a skeleton with another number of joints.
    let mut other = cloth();
    other.joints += 1;
    let none = JointRules3d::default();
    let made = encode_l3d2_with_cloth(&input(), &[], None, &none, &other);
    assert!(matches!(made, Err(Asset3dError::InvalidL3d("cloth skin"))));
}
