//! The Spine reader's setup data (skeletal animation contract, rules 3 and 31; test 27's Spine setup half and test
//! 28's setup cases): a hand-written 4.2 export imports to its committed `.skel.json` byte for byte, the 4.1
//! `transform` bone key reads the same, numbers are exact, and every unsupported setup feature is refused by name,
//! together, or dropped with a warning when ignored.

use devtools::skel_import::spine::import;
use serde_json::{Value, json};
use skel::{Inherit, SkeletonData};

const SETUP: &str = include_str!("data/spine/setup.json");
const SETUP_41: &str = include_str!("data/spine/setup_41.json");
const SETUP_SKEL: &str = include_str!("data/spine/setup.skel.json");

fn read(text: &str) -> SkeletonData {
    let imported = import(text, "setup", "0.5", &[]).expect("imports");
    assert!(imported.warnings.is_empty(), "{:?}", imported.warnings);
    SkeletonData::from_json(&imported.json, &|_| true).expect("valid")
}

#[test]
fn the_setup_export_imports_to_its_skel_json() {
    let imported = import(SETUP, "setup", "0.5", &[]).expect("imports");
    assert_eq!(imported.json, SETUP_SKEL.trim_end());
    let data = read(SETUP);
    assert_eq!(data.source.as_deref(), Some("spine 4.2.40"));
    // Lengths take the asset scale exactly: -3.3 * 0.5 * 65536 = -108134.4.
    let arm = &data.bones[data.bone("arm").expect("arm").index()];
    assert_eq!(
        (arm.setup.y.raw(), arm.setup.rotation.raw()),
        (-108134, -6561792)
    );
    assert_eq!(arm.inherit, Inherit::NoRotation);
    // Angles and factors do not.
    let torso = &data.bones[data.bone("torso").expect("torso").index()];
    assert_eq!(
        (
            torso.length.raw(),
            torso.setup.scale_x.raw(),
            torso.setup.shear_y.raw()
        ),
        (1974272, 81920, -491520)
    );
    assert_eq!(
        data.ik.iter().map(|k| k.name.as_str()).collect::<Vec<_>>(),
        ["leg", "point"],
        "by order"
    );
    assert_eq!(
        (data.ik[1].mix.raw(), data.ik[0].bend_positive),
        (49152, false)
    );
    let face = &data.slots[2];
    assert_eq!((face.color.a, face.bone), (128, 3));
    let events: Vec<_> = data
        .events
        .iter()
        .map(|e| (e.name.as_str(), e.int, e.string.as_deref()))
        .collect();
    assert_eq!(
        events,
        [
            ("step", 1, Some("left")),
            ("shout", 0, None),
            ("land", -3, None)
        ]
    );
}

#[test]
fn the_older_transform_key_reads_the_same() {
    let (new, old) = (read(SETUP), read(SETUP_41));
    assert_eq!(new.bones, old.bones);
    assert_eq!(old.source.as_deref(), Some("spine 4.1.24"));
}

/// One change to an export.
type Edit = Box<dyn Fn(&mut Value)>;

/// The setup export with `edit` applied, as text.
fn edited(edit: impl Fn(&mut Value)) -> String {
    let mut v: Value = serde_json::from_str(SETUP).expect("json");
    edit(&mut v);
    v.to_string()
}

#[test]
fn unsupported_setup_features_are_refused_or_ignored() {
    let cases: Vec<(&str, Edit)> = vec![
        (
            "transform constraints",
            Box::new(|v| {
                v["transform"] = json!([{"name": "t", "bones": ["head"], "target": "aim"}])
            }),
        ),
        (
            "path constraints",
            Box::new(|v| v["path"] = json!([{"name": "p", "bones": ["head"], "target": "face"}])),
        ),
        (
            "physics constraints",
            Box::new(|v| v["physics"] = json!([{"name": "f", "bone": "head"}])),
        ),
        (
            "noScaleOrReflection",
            Box::new(|v| v["bones"][3]["inherit"] = json!("noScaleOrReflection")),
        ),
        (
            "skin bones",
            Box::new(|v| v["bones"][9]["skin"] = json!(true)),
        ),
        (
            "dark colours",
            Box::new(|v| v["slots"][1]["dark"] = json!("202020")),
        ),
        (
            "blend modes",
            Box::new(|v| v["slots"][2]["blend"] = json!("additive")),
        ),
        (
            "ik stretch",
            Box::new(|v| v["ik"][0]["stretch"] = json!(true)),
        ),
        (
            "ik compress",
            Box::new(|v| v["ik"][1]["compress"] = json!(true)),
        ),
        (
            "ik softness",
            Box::new(|v| v["ik"][1]["softness"] = json!(4.5)),
        ),
    ];
    for (feature, edit) in &cases {
        let e = import(&edited(edit), "setup", "0.5", &[])
            .expect_err(feature)
            .to_string();
        assert!(e.contains(feature), "{feature}: {e}");
        let ignored = import(&edited(edit), "setup", "0.5", &[feature.to_string()]).expect(feature);
        assert_eq!(ignored.warnings.len(), 1, "{feature}");
        assert!(ignored.warnings[0].contains(feature));
    }
    let all = edited(|v| cases.iter().for_each(|(_, edit)| edit(v)));
    let e = import(&all, "setup", "0.5", &[]).expect_err("all refused");
    assert_eq!(e.problems.len(), cases.len(), "{e}");
    let every: Vec<String> = cases.iter().map(|(f, _)| f.to_string()).collect();
    assert_eq!(
        import(&all, "setup", "0.5", &every)
            .expect("all ignored")
            .warnings
            .len(),
        cases.len()
    );
}

#[test]
fn other_versions_and_broken_exports_are_refused() {
    let e = import(&SETUP.replace("4.2.40", "3.8.99"), "setup", "0.5", &[]).expect_err("3.8");
    assert!(e.to_string().contains("3.8.99"), "{e}");
    let e = import(
        &edited(|v| v["bones"][2]["parent"] = json!("nobody")),
        "setup",
        "0.5",
        &[],
    )
    .expect_err("parent");
    assert!(e.to_string().contains("nobody"), "{e}");
    let e = import(
        &edited(|v| v["ik"][0]["target"] = json!("arm")),
        "setup",
        "0.5",
        &[],
    )
    .expect_err("validated");
    assert!(e.to_string().contains("point"), "{e}");
    assert!(import("{", "setup", "0.5", &[]).is_err());
}
