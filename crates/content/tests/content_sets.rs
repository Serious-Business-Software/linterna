//! MD-5a, conformance test 4: content sets overlay in order (contract rules 9 to 12).

use content::{ContentError, ContentManifest, ContentSet, Limits, MODS_RUNTIME, Pack};
use std::sync::atomic::{AtomicU32, Ordering};

fn pack(id: &str, extra: &str, files: &[(&str, &str)]) -> Pack {
    let json = format!(
        r#"{{"format":1,"id":"{id}","version":"1.0.0","game":"dodge","title":"T"{extra}}}"#
    );
    let files = files
        .iter()
        .map(|(p, b)| (p.to_string(), b.as_bytes().to_vec()))
        .collect();
    Pack::from_files(id, json.as_bytes(), files, &Limits::DEFAULT).unwrap()
}

fn set_problem(packs: Vec<Pack>, limits: &Limits) -> String {
    match ContentSet::new("dodge", packs, limits) {
        Err(e) => e.to_string(),
        Ok(_) => panic!("invalid set accepted"),
    }
}

#[test]
fn later_packs_override_earlier_ones() {
    let base = pack(
        "base",
        "",
        &[("a.txt", "base a"), ("levels/one.json", r#"{"n":1}"#)],
    );
    let fix = pack(
        "fix",
        r#","requires":["base"]"#,
        &[("a.txt", "fixed a"), ("levels/two.json", "[2]")],
    );
    let set = ContentSet::new("dodge", vec![base, fix], &Limits::DEFAULT).unwrap();
    assert_eq!(set.file("a.txt"), Some(&b"fixed a"[..]));
    assert_eq!(set.source("a.txt").unwrap().id(), "fix");
    assert_eq!(set.source("levels/one.json").unwrap().id(), "base");
    assert_eq!(set.file("nothing.txt"), None);
    let listed: Vec<&str> = set.list("levels").iter().map(|p| p.as_str()).collect();
    assert_eq!(listed, ["levels/one.json", "levels/two.json"]);
    assert_eq!(set.list("").len(), 3);
    assert_eq!(
        set.json::<serde_json::Value>("levels/one.json")
            .unwrap()
            .unwrap()["n"],
        1
    );
    assert_eq!(set.json::<u32>("missing.json").unwrap(), None);
    assert_eq!(set.text("a.txt").unwrap(), Some("fixed a"));
}

#[test]
fn bad_data_names_the_pack_and_path() {
    let p = pack("p", "", &[("bad.json", "{oops"), ("bin.txt", "\u{0}")]);
    let set = ContentSet::new("dodge", vec![p], &Limits::DEFAULT).unwrap();
    let err = set.json::<serde_json::Value>("bad.json").unwrap_err();
    assert!(
        matches!(&err, ContentError::Parse { pack, path, .. } if pack == "p" && path == "bad.json"),
        "{err}"
    );
    let wrong_type = set.json::<u32>("bin.txt").unwrap_err().to_string();
    assert!(wrong_type.contains("pack p: bin.txt"), "{wrong_type}");
}

#[test]
fn invalid_sets_are_refused_naming_the_pack() {
    let other = Pack::from_files(
        "o",
        br#"{"format":1,"id":"o","version":"1.0.0","game":"pong","title":"T"}"#,
        vec![],
        &Limits::DEFAULT,
    )
    .unwrap();
    assert!(set_problem(vec![other], &Limits::DEFAULT).contains("for game \"pong\""));
    assert!(
        set_problem(
            vec![pack("a", "", &[]), pack("a", "", &[])],
            &Limits::DEFAULT
        )
        .contains("twice")
    );
    let needs = pack("b", r#","requires":["a"]"#, &[]);
    assert!(set_problem(vec![needs.clone()], &Limits::DEFAULT).contains("requires pack a"));
    assert!(
        set_problem(vec![needs, pack("a", "", &[])], &Limits::DEFAULT).contains("requires pack a")
    );
    let two = Limits::new(Limits {
        packs: 1,
        ..Limits::DEFAULT
    });
    assert!(
        set_problem(vec![pack("a", "", &[]), pack("b", "", &[])], &two)
            .contains("more than 1 packs")
    );
    let modded = || {
        pack(
            "m",
            r#","mods":[{"name":"x","module":"x.wasm","api":1}]"#,
            &[("x.wasm", "\0asm")],
        )
    };
    let no_mods = Limits::new(Limits {
        set_mods: 0,
        ..Limits::DEFAULT
    });
    assert!(set_problem(vec![modded()], &no_mods).contains("more than 0 mods"));
    let tiny = Limits::new(Limits {
        set_bytes: 3,
        ..Limits::DEFAULT
    });
    assert!(
        set_problem(vec![pack("a", "", &[("a.txt", "four")])], &tiny)
            .contains("larger than the limit")
    );
    assert!(
        ContentSet::new("dodge", vec![], &Limits::DEFAULT)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn the_manifest_lists_packs_in_order() {
    let a = pack("a", "", &[("a.txt", "a")]);
    let m = pack(
        "m",
        r#","mods":[{"name":"x","module":"x.wasm","api":1}]"#,
        &[("x.wasm", "\0asm")],
    );
    let plain = ContentSet::new("dodge", vec![a.clone()], &Limits::DEFAULT)
        .unwrap()
        .manifest();
    assert_eq!(plain.packs[0].id, "a");
    assert_eq!(plain.packs[0].hash, a.hash().to_hex());
    assert_eq!(plain.mods_runtime, None);
    let json = serde_json::to_string(&plain).unwrap();
    assert!(!json.contains("mods_runtime"), "{json}");
    let modded = ContentSet::new("dodge", vec![a, m.clone()], &Limits::DEFAULT).unwrap();
    let man = modded.manifest();
    assert_eq!(
        man.packs.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
        ["a", "m"]
    );
    assert_eq!(man.mods_runtime.as_deref(), Some(MODS_RUNTIME));
    let mods = modded.mods();
    assert_eq!(mods.len(), 1);
    assert_eq!(
        (mods[0].0, mods[0].1.name.as_str(), mods[0].2),
        (1, "x", &b"\0asm"[..])
    );
    assert!(serde_json::from_str::<ContentManifest>(r#"{"packs":[],"extra":1}"#).is_err());
}

#[test]
fn cached_values_are_made_once_and_shared() {
    static MADE: AtomicU32 = AtomicU32::new(0);
    let set = ContentSet::new("dodge", vec![pack("a", "", &[])], &Limits::DEFAULT).unwrap();
    let clone = set.clone();
    let a = set.cached(|s| {
        MADE.fetch_add(1, Ordering::Relaxed);
        s.packs().len()
    });
    let b = clone.cached(|_| {
        MADE.fetch_add(1, Ordering::Relaxed);
        99usize
    });
    assert_eq!((*a, *b, MADE.load(Ordering::Relaxed)), (1, 1, 1));
    assert_eq!(*set.cached(|_| String::from("other type")), "other type");
    assert!(ContentSet::empty().ptr_eq(&ContentSet::empty()));
    assert!(ContentSet::empty().ptr_eq(ContentSet::empty_ref()));
}
