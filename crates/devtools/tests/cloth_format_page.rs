//! The examples of `docs/cloth-format.md` pack as they are written, without a warning, and hang as cloth (cloth contract, CLO-29).

use assets3d::{BodyRules3d, ClothRules3d, L3dSimBundle};
use devtools::models3d_pack::{L3d2Profile, ModelSpec, pack_models_with_profile};
use fixed::{Fx, QuatFx, WorldPos3};
use game::d3::Pose3d;
use skel3d::{ClothFeel3d, ClothRig3d, ClothState3d, ClothWorld3d, SkeletonData3d};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};

/// The blocks of JSON on the page.
fn examples() -> Vec<String> {
    let page = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/cloth-format.md");
    let page = std::fs::read_to_string(page).unwrap_or_default();
    let blocks = page.split("```json\n").skip(1);
    let blocks = blocks.map(|b| b.split("```").next().unwrap().to_owned());
    blocks.collect()
}

fn glb(json: &str) -> Vec<u8> {
    let mut text = json.as_bytes().to_vec();
    text.resize(text.len().next_multiple_of(4), b' ');
    let mut out = b"glTF".to_vec();
    for word in [2, 20 + text.len() as u32, text.len() as u32, 0x4E4F_534A] {
        out.extend(word.to_le_bytes());
    }
    out.extend(text);
    out
}

fn pack(json: &str) -> Vec<u8> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let next = NEXT.fetch_add(1, Ordering::Relaxed);
    let name = format!("linterna_cloth_page_{}_{next}", std::process::id());
    let dir = std::env::temp_dir().join(name);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("page.glb"), glb(json)).unwrap();
    let models = BTreeMap::from([("page".to_owned(), ModelSpec::Path("page.glb".into()))]);
    let packed = pack_models_with_profile(&dir, &models, L3d2Profile::Portable);
    std::fs::remove_dir_all(&dir).unwrap();
    let packed = packed.unwrap().into_iter().next().unwrap();
    assert_eq!(packed.warnings, [""; 0]);
    packed.l3d
}

/// The cloth of the example, after it hung for two seconds. Every bone of it still points down.
fn hung(json: &str) -> ClothRules3d {
    let bytes = pack(json);
    let rig = SkeletonData3d::from_sim(&L3dSimBundle::decode(&bytes).unwrap()).unwrap();
    let cloth = ClothRules3d::decode(&bytes).unwrap();
    let body = BodyRules3d::decode(&bytes).unwrap();
    assert!(!body.colliders.is_empty());
    let made = ClothRig3d::from_rules(&rig, 60, &cloth, &body).unwrap();
    let mut state = ClothState3d::new();
    let root = Pose3d {
        pos: WorldPos3::ORIGIN,
        rot: QuatFx::IDENTITY,
    };
    let mut pose = rig.setup_pose_eval();
    for _ in 0..120 {
        pose = rig.setup_pose_eval();
        made.step(&mut state, root, &mut pose, ClothWorld3d::default());
    }
    for row in cloth.sheets.iter().flat_map(|s| &s.rows) {
        let [first, last] = [row.first, row.last].map(|j| rig.mapped_bone(j).unwrap());
        let drop = pose.world_pos(first).y - pose.world_pos(last).y;
        assert!(drop > Fx::ratio(1, 5), "{drop:?}");
    }
    cloth
}

#[test]
fn the_coat_of_the_page_packs_and_hangs() {
    let examples = examples();
    assert_eq!(examples.len(), 2);
    let cloth = hung(&examples[0]);
    assert_eq!(cloth.sheets.len(), 1);
    assert!(cloth.sheets[0].closed);
    assert_eq!(cloth.sheets[0].rows.len(), 6);
}

#[test]
fn the_strips_of_the_page_pack_and_hang() {
    let examples = examples();
    assert_eq!(examples.len(), 2);
    let cloth = hung(&examples[1]);
    assert_eq!(cloth.sheets.len(), 2);
    // The page says that these are the settings of a strip.
    let strip = ClothFeel3d::strip();
    for sheet in &cloth.sheets {
        assert_eq!((sheet.rows.len(), sheet.closed), (1, false));
        let feel = &sheet.feel;
        assert_eq!((feel.hertz, feel.gravity), (strip.hertz, strip.gravity));
        assert!((feel.drag - strip.drag).abs() <= Fx(1));
        assert_eq!((feel.damping, feel.swing), (strip.damping, strip.swing));
    }
}
