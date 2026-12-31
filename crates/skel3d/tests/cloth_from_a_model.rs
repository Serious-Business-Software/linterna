//! The cloth of a model's file is what the calls make, with the colliders of the file, and `assets3d` takes the settings that
//! `skel3d` takes (cloth contract, CLO-29 and CLO-33).

mod cloth_kit;

use assets3d::{
    BodyRules3d, ClothFeelRule3d, ClothRowRule3d, ClothRules3d, ClothSheetRule3d, ModelAsset3d,
};
use cloth_kit::{ring, still, vec};
use fixed::{Angle, Fx, Vec3Fx};
use serde_json::{Value, json};
use skel3d::{
    Bone3dId, ClothFeel3d, ClothRig3d, ClothRow3d, ClothSheet3d, ClothState3d, ClothWorld3d,
    Skel3dError, SkeletonData3d, SpringCollider3d,
};

fn glb(root: &Value) -> Vec<u8> {
    let mut text = root.to_string().into_bytes();
    text.resize(text.len().next_multiple_of(4), b' ');
    let mut out = b"glTF".to_vec();
    for word in [2, 20 + text.len() as u32, text.len() as u32, 0x4E4F_534A] {
        out.extend(word.to_le_bytes());
    }
    out.extend(text);
    out
}

const ROWS: usize = 3;

/// A curtain of three rows of three bones on a hip, and beside it a post with a ball on its end that is `radius` thick. The
/// joints of the skin are listed from the last node to the first.
fn file(settings: &Value, radius: f64) -> Vec<u8> {
    let mut nodes = vec![
        json!({"name": "hip", "children": [1, 2, 5, 8]}),
        json!({"name": "post", "translation": [0.2, 0.7, 0], "extras": {"linterna": {
            "collider": {"radius": radius, "from": [0, 0, -0.1], "groups": [3]}
        }}}),
    ];
    for r in 0..ROWS {
        let at = nodes.len();
        for k in 0..3 {
            let mut cloth = json!({"sheet": "curtain", "row": r});
            let place = if k == 0 {
                cloth["out"] = json!([0, 0, 1]);
                json!([0.2 * r as f64, 1, 0])
            } else {
                json!([0, -0.25, 0])
            };
            if (r, k) == (0, 0) {
                cloth["settings"] = settings.clone();
            }
            // The last row says where it ends. The others end as far again as their last bone is from the one before.
            if (r, k) == (2, 2) {
                cloth["tail"] = json!([0, -0.5, 0]);
            }
            let below = if k < 2 { vec![at + k + 1] } else { vec![] };
            nodes.push(json!({
                "name": format!("c{r}{k}"), "translation": place, "children": below, "extras": {"linterna": {"cloth": cloth}},
            }));
        }
    }
    let joints: Vec<usize> = (0..nodes.len()).rev().collect();
    glb(&json!({
        "asset": {"version": "2.0", "extras": {"renderForward": "-Z"}},
        "scenes": [{"nodes": [0]}], "nodes": nodes, "skins": [{"joints": joints}],
    }))
}

fn load(bytes: &[u8]) -> (SkeletonData3d, ClothRules3d, BodyRules3d) {
    let model = ModelAsset3d::from_glb_bytes(bytes).unwrap().0;
    let rig = SkeletonData3d::from_model(&model).unwrap();
    let cloth = ClothRules3d::from_glb(bytes).unwrap();
    (rig, cloth, BodyRules3d::from_glb(bytes).unwrap())
}

fn settings() -> Value {
    json!({"radius": 0.0625, "back": [0.125, 0.25], "groups": [3]})
}

#[test]
fn a_file_gives_what_the_calls_give() {
    let (rig, cloth, body) = load(&file(&settings(), 0.125));
    let id = |name: &str| rig.bone_id(name).unwrap();
    let short = Vec3Fx::Y.scale(Fx::ratio(-1, 4));
    let rows = (0..ROWS).map(|r| ClothRow3d {
        bones: (0..3).map(|k| id(&format!("c{r}{k}"))).collect(),
        tail: if r == 2 { short.add(short) } else { short },
        out: Vec3Fx::Z,
    });
    // What the file leaves out is that of a cloak to the bit.
    let feel = ClothFeel3d {
        radius: Fx::ratio(1, 16),
        back: [Fx::ratio(1, 8), Fx::ratio(1, 4)],
        groups: 0b1000,
        ..ClothFeel3d::cloak()
    };
    let sheet = ClothSheet3d {
        rows: rows.collect(),
        closed: false,
        feel,
    };
    let at = Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_decimal("-0.1").unwrap());
    let ball = SpringCollider3d::sphere(id("post"), at, Fx::ratio(1, 8)).in_groups(0b1000);
    let made = ClothRig3d::new(&rig, 60, vec![sheet.clone()]).unwrap();
    let made = made.with_colliders(&rig, vec![ball]).unwrap();
    let read = ClothRig3d::from_rules(&rig, 60, &cloth, &body).unwrap();
    assert_eq!(read, made);
    // The colliders come from the body and from nowhere else, and so does the tick rate from the game.
    let none = BodyRules3d::default();
    let bare = ClothRig3d::from_rules(&rig, 120, &cloth, &none).unwrap();
    assert_eq!(bare, ClothRig3d::new(&rig, 120, vec![sheet]).unwrap());
}

/// Where the ends of the middle row are along Z after three seconds.
fn hangs(radius: f64) -> Vec<Fx> {
    let (rig, cloth, body) = load(&file(&settings(), radius));
    let cloth = ClothRig3d::from_rules(&rig, 60, &cloth, &body).unwrap();
    let mut state = ClothState3d::new();
    let mut pose = rig.setup_pose_eval();
    for _ in 0..180 {
        pose = rig.setup_pose_eval();
        cloth.step(&mut state, still(), &mut pose, ClothWorld3d::default());
    }
    let place = |name: &str| pose.world_pos(rig.bone_id(name).unwrap()).z;
    vec![place("c11"), place("c12")]
}

#[test]
fn a_collider_from_the_file_pushes_the_cloth() {
    // The ball is right behind the curtain: a small one does not reach it, and a large one bulges it out by 0.15.
    let (small, large) = (hangs(0.01), hangs(0.25));
    assert!(
        small.iter().all(|z| z.abs() < Fx::ratio(1, 50)),
        "{small:?}"
    );
    assert!(large.iter().any(|&z| z > Fx::ratio(1, 10)), "{large:?}");
}

#[test]
fn a_model_without_cloth_gives_a_rig_that_does_nothing() {
    let (rig, _, body) = load(&file(&settings(), 0.25));
    let none = ClothRules3d::default();
    let cloth = ClothRig3d::from_rules(&rig, 60, &none, &body).unwrap();
    let (mut state, mut pose) = (ClothState3d::new(), rig.setup_pose_eval());
    cloth.step(&mut state, still(), &mut pose, ClothWorld3d::default());
    assert_eq!(pose.local, rig.setup_pose_eval().local);
}

#[test]
fn rules_of_another_skeleton_are_refused() {
    let (rig, cloth, body) = load(&file(&settings(), 0.25));
    let other = Err(Skel3dError::RulesOfAnother {
        joints: 12,
        bones: 11,
    });
    let from = |cloth: &ClothRules3d, body: &BodyRules3d| {
        ClothRig3d::from_rules(&rig, 60, cloth, body).map(|_| ())
    };
    let mut more = cloth.clone();
    more.joints = 12;
    assert_eq!(from(&more, &body), other);
    let mut more = body.clone();
    more.joints.joints = 12;
    assert_eq!(from(&cloth, &more), other);
    // Rows that no packer writes: joints that are not there, that do not hang on each other, and the wrong way round.
    let row = cloth.sheets[0].rows[1];
    for (first, last) in [
        (row.first, 99),
        (99, row.last),
        (0, row.last),
        (row.last, row.first),
    ] {
        let mut bad = cloth.clone();
        bad.sheets[0].rows[1] = ClothRowRule3d { first, last, ..row };
        let is = from(&bad, &body);
        assert!(matches!(is, Err(Skel3dError::BadJoint { .. })), "{is:?}");
    }
    // And a collider on the cloth itself.
    let mut on_cloth = body.clone();
    on_cloth.colliders[0].joint = row.last;
    let is = from(&cloth, &on_cloth);
    assert!(matches!(is, Err(Skel3dError::BadJoint { .. })), "{is:?}");
}

/// The cloth of one row on the first bones of a skeleton with these settings, by the rules of a file.
fn rules(rig: &SkeletonData3d, feel: ClothFeelRule3d) -> ClothRules3d {
    let row = ClothRowRule3d {
        first: 2,
        last: 3,
        tail: Vec3Fx::X,
        out: Vec3Fx::Z,
    };
    let sheet = ClothSheetRule3d {
        rows: vec![row],
        closed: false,
        feel,
    };
    ClothRules3d {
        joints: rig.bones().len() as u32,
        sheets: vec![sheet],
    }
}

#[test]
fn the_ranges_of_a_file_are_those_of_a_rig() {
    let (rig, _) = ring(3, 2, ClothFeel3d::cloak());
    let none = BodyRules3d::default();
    let make = |feel| ClothRig3d::from_rules(&rig, 60, &rules(&rig, feel), &none).unwrap();
    let writes = |feel| rules(&rig, feel).encode().is_ok();
    let mid = ClothFeelRule3d {
        hertz: [Fx::ONE; 2],
        damping: Fx::ONE,
        gravity: Fx::ONE,
        drag: Fx::ratio(1, 2),
        wind: Fx::ONE,
        radius: Fx::ONE,
        groups: 5,
        back: [Fx::ONE; 2],
        bend: Angle::from_degrees(9),
        swing: Angle::from_degrees(8),
        fold: Fx::ratio(1, 2),
        give: Fx::from_int(2),
        shear: Fx::from_int(3),
    };
    type Set = fn(&mut ClothFeelRule3d, Fx);
    let numbers: [(Set, i32, i32); 12] = [
        (|f, v| f.hertz[0] = v, 0, 20),
        (|f, v| f.hertz[1] = v, 0, 20),
        (|f, v| f.damping = v, 0, 60),
        (|f, v| f.gravity = v, -200, 200),
        (|f, v| f.drag = v, 0, 1),
        (|f, v| f.wind = v, 0, 10),
        (|f, v| f.radius = v, 0, 4),
        (|f, v| f.back[0] = v, 0, 32),
        (|f, v| f.back[1] = v, 0, 32),
        (|f, v| f.fold = v, 0, 1),
        (|f, v| f.give = v, 1, 4),
        (|f, v| f.shear = v, 1, 4),
    ];
    let with = |set: Set, v: Fx| {
        let mut feel = mid;
        set(&mut feel, v);
        feel
    };
    for (i, (set, low, high)) in numbers.into_iter().enumerate() {
        let [low, high] = [low, high].map(Fx::from_int);
        for (end, past, inside) in [
            (low, low - Fx(1), low + Fx(1)),
            (high, high + Fx(1), high - Fx(1)),
        ] {
            assert!(writes(with(set, end)) && !writes(with(set, past)), "{i}");
            // A rig takes the end as it is and brings what is past it there.
            assert_eq!(make(with(set, end)), make(with(set, past)), "{i}");
            assert_ne!(make(with(set, end)), make(with(set, inside)), "{i}");
        }
    }
    let half = Angle::HALF_TURN;
    for set in [
        (|f, a| f.bend = a) as fn(&mut ClothFeelRule3d, Angle),
        |f, a| f.swing = a,
    ] {
        let with = |a: u32| {
            let mut feel = mid;
            set(&mut feel, Angle(a));
            feel
        };
        assert!(writes(with(half.0)) && !writes(with(half.0 + 1)));
        assert_eq!(make(with(half.0)), make(with(half.0 + 1)));
        assert_ne!(make(with(half.0)), make(with(half.0 - 1)));
    }
}

#[test]
fn a_row_that_is_too_long_for_a_rig_is_refused() {
    let tops = [vec(0, 100, 0)];
    let rig = cloth_kit::rows_from(&tops, 17);
    let mut cloth = ClothRules3d {
        joints: rig.bones().len() as u32,
        sheets: Vec::new(),
    };
    let feel = {
        let (rig, cloth, _) = load(&file(&settings(), 0.25));
        assert_eq!(rig.bones().len(), 11);
        cloth.sheets[0].feel
    };
    let row = |last| ClothRowRule3d {
        first: 2,
        last,
        tail: Vec3Fx::X,
        out: Vec3Fx::Z,
    };
    let sheet = |last| ClothSheetRule3d {
        rows: vec![row(last)],
        closed: false,
        feel,
    };
    let none = BodyRules3d::default();
    cloth.sheets = vec![sheet(17)];
    assert!(ClothRig3d::from_rules(&rig, 60, &cloth, &none).is_ok());
    cloth.sheets = vec![sheet(18)];
    match ClothRig3d::from_rules(&rig, 60, &cloth, &none) {
        Err(Skel3dError::BadJoint { bone, .. }) => assert_eq!(bone, Bone3dId(18)),
        other => panic!("{other:?}"),
    }
}
