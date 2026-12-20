//! MD-5b, conformance test 5: a library resolves a manifest or names the mismatch (contract rule 13).

use content::{ContentLibrary, ContentSet, Limits, Mismatch, Pack, compare};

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

#[test]
fn the_library_resolves_exactly_or_names_the_mismatch() {
    let a = pack("a", "", &[("a.txt", "a")]);
    let b = pack("b", "", &[("b.txt", "b")]);
    let recorded = ContentSet::new("dodge", vec![a.clone(), b.clone()], &Limits::DEFAULT)
        .unwrap()
        .manifest();
    let mut lib = ContentLibrary::new();
    lib.add(b.clone());
    lib.add(a.clone());
    let set = lib.resolve("dodge", &recorded, &Limits::DEFAULT).unwrap();
    assert_eq!(set.manifest(), recorded);

    let a2 = pack("a", "", &[("a.txt", "A")]);
    let mut changed = ContentLibrary::new();
    changed.add(a2.clone());
    changed.add(b.clone());
    let err = changed
        .resolve("dodge", &recorded, &Limits::DEFAULT)
        .unwrap_err();
    assert_eq!(
        err,
        Mismatch::Changed {
            id: "a".into(),
            recorded: a.hash().to_hex(),
            found: a2.hash().to_hex()
        }
    );
    let text = err.to_string();
    assert!(
        text.contains(&a.hash().short()) && text.contains(&a2.hash().short()),
        "{text}"
    );

    let mut missing = ContentLibrary::new();
    missing.add(a.clone());
    let err = missing
        .resolve("dodge", &recorded, &Limits::DEFAULT)
        .unwrap_err();
    assert!(
        matches!(&err, Mismatch::Missing { id, .. } if id == "b"),
        "{err}"
    );
    assert!(err.to_string().contains("pack b 1.0.0 (sha256 "), "{err}");

    let mut runtime = recorded.clone();
    runtime.mods_runtime = Some("abi0+old".into());
    assert!(matches!(
        lib.resolve("dodge", &runtime, &Limits::DEFAULT),
        Err(Mismatch::Runtime { .. })
    ));
    assert!(matches!(
        lib.resolve("pong", &recorded, &Limits::DEFAULT),
        Err(Mismatch::Invalid(_))
    ));
    let one = Limits::new(Limits {
        packs: 1,
        ..Limits::DEFAULT
    });
    assert!(matches!(
        lib.resolve("dodge", &recorded, &one),
        Err(Mismatch::Invalid(_))
    ));
    // A crafted manifest naming one pack many times is refused before anything is resolved.
    let mut many = recorded.clone();
    many.packs = vec![recorded.packs[0].clone(); 1000];
    let err = lib.resolve("dodge", &many, &Limits::DEFAULT).unwrap_err();
    assert!(err.to_string().contains("1000 packs"), "{err}");
    many.packs.truncate(2);
    let err = lib.resolve("dodge", &many, &Limits::DEFAULT).unwrap_err();
    assert!(err.to_string().contains("twice"), "{err}");
}

#[test]
fn compare_reports_extra_and_order() {
    let a = pack("a", "", &[]);
    let b = pack("b", "", &[]);
    let ab = ContentSet::new("dodge", vec![a.clone(), b.clone()], &Limits::DEFAULT)
        .unwrap()
        .manifest();
    let ba = ContentSet::new("dodge", vec![b.clone(), a.clone()], &Limits::DEFAULT)
        .unwrap()
        .manifest();
    let only_a = ContentSet::new("dodge", vec![a], &Limits::DEFAULT)
        .unwrap()
        .manifest();
    assert_eq!(compare(&ab, &ab), Ok(()));
    assert_eq!(
        compare(&only_a, &ab),
        Err(Mismatch::Extra { id: "b".into() })
    );
    assert!(matches!(
        compare(&ab, &only_a),
        Err(Mismatch::Missing { .. })
    ));
    let err = compare(&ab, &ba).unwrap_err();
    assert_eq!(
        err.to_string(),
        "the packs were recorded in the order a, b but are loaded as b, a"
    );
}
