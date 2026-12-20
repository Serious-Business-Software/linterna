//! MD-3a, conformance test 2: pack.json validates (contract rule 5).

use content::{ContentError, Limits, PackManifest, pack_schema};

const TINY: &str = r#"{"format":1,"id":"tiny","version":"1.0.0","game":"dodge","title":"Tiny"}"#;

fn manifest_problem(json: &str) -> String {
    match PackManifest::parse(json.as_bytes(), "test-pack", &Limits::DEFAULT) {
        Err(ContentError::Manifest { problem, .. }) => problem,
        other => panic!("{json} was not refused as a manifest: {other:?}"),
    }
}

fn with(field: &str) -> String {
    format!(r#"{{"format":1,"id":"tiny","version":"1.0.0","game":"dodge","title":"Tiny",{field}}}"#)
}

#[test]
fn a_full_manifest_parses_and_round_trips() {
    let json = r#"{"format":1,"id":"dodge-tougher","version":"1.2.3","game":"dodge","title":"Tougher",
        "description":"More chasers.\nFaster.","authors":["Ada"],"license":"CC0-1.0","requires":["base-art"],
        "mods":[{"name":"spawner","module":"mods/spawner.wasm","api":1}]}"#;
    let m = PackManifest::parse(json.as_bytes(), "x", &Limits::DEFAULT).unwrap();
    assert_eq!(m.id, "dodge-tougher");
    assert_eq!(m.mods[0].module.as_str(), "mods/spawner.wasm");
    let back = serde_json::to_vec(&m).unwrap();
    assert_eq!(
        PackManifest::parse(&back, "x", &Limits::DEFAULT).unwrap(),
        m
    );
    let tiny = PackManifest::parse(TINY.as_bytes(), "x", &Limits::DEFAULT).unwrap();
    assert!(tiny.description.is_empty() && tiny.authors.is_empty() && tiny.mods.is_empty());
}

#[test]
fn each_bad_field_is_named() {
    assert!(manifest_problem(&with(r#""colour":"red""#)).contains("unknown field"));
    assert!(
        manifest_problem(r#"{"format":1,"id":"tiny","version":"1.0.0","game":"dodge"}"#)
            .contains("title")
    );
    assert!(
        manifest_problem(r#"{"format":2,"id":"t","version":"1.0.0","game":"g","title":"T"}"#)
            .contains("newer Linterna")
    );
    assert!(
        manifest_problem(r#"{"format":0,"id":"t","version":"1.0.0","game":"g","title":"T"}"#)
            .contains("format must be 1")
    );
    assert!(
        manifest_problem(r#"{"format":1,"id":"Tiny","version":"1.0.0","game":"g","title":"T"}"#)
            .contains("id")
    );
    assert!(
        manifest_problem(r#"{"format":1,"id":"-x","version":"1.0.0","game":"g","title":"T"}"#)
            .contains("id")
    );
    for v in ["1.0", "01.0.0", "1.0.0-beta", "65536.0.0", "1..0", "a.b.c"] {
        let json = format!(r#"{{"format":1,"id":"t","version":"{v}","game":"g","title":"T"}}"#);
        assert!(manifest_problem(&json).contains("version"), "{v}");
    }
    assert!(
        manifest_problem(r#"{"format":1,"id":"t","version":"1.0.0","game":"g","title":""}"#)
            .contains("title")
    );
    assert!(manifest_problem(&with(r#""authors":[""]"#)).contains("author"));
    assert!(manifest_problem(&with(r#""requires":["tiny"]"#)).contains("itself"));
    assert!(manifest_problem(&with(r#""requires":["Bad"]"#)).contains("requires"));
    assert!(
        manifest_problem(&with(r#""mods":[{"name":"m","module":"m.wat","api":1}]"#))
            .contains(".wasm")
    );
    assert!(
        manifest_problem(&with(
            r#""mods":[{"name":"m","module":"../m.wasm","api":1}]"#
        ))
        .contains("not allowed")
    );
    let two =
        r#""mods":[{"name":"m","module":"a.wasm","api":1},{"name":"m","module":"b.wasm","api":1}]"#;
    assert!(manifest_problem(&with(two)).contains("two mods"));
    assert!(manifest_problem("not json").contains("expected"));
    let big = format!(r#"{{"x":"{}"}}"#, "a".repeat(70_000));
    assert!(matches!(
        PackManifest::parse(big.as_bytes(), "x", &Limits::DEFAULT),
        Err(ContentError::TooLarge { .. })
    ));
}

#[test]
fn the_pack_schema_names_every_field() {
    let schema = pack_schema().to_string();
    for field in [
        "format",
        "id",
        "version",
        "game",
        "title",
        "description",
        "authors",
        "license",
        "requires",
        "mods",
        "api",
        "module",
    ] {
        assert!(schema.contains(&format!("\"{field}\"")), "{field}");
    }
}
