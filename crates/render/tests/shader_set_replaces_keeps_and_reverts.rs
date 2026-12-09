//! Conformance test 14 of the render contract: a `ShaderSet` checks every source once and never fails, a good
//! replacement bumps the generation, a bad one keeps the previous shader, `revert` goes back to the embedded
//! source, and `status` is sorted by name.

use game::render::{ShaderKind, ShaderSource};
use render::shader::{MAX_SHADERS, ShaderErrorKind, ShaderSet, ShaderState, compose};

const FLASH: &str =
    "fn material(i: LnMaterialIn) -> vec4<f32> {\n    return ln_sprite(i) + i.custom;\n}\n";
const BRIGHT: &str =
    "fn material(i: LnMaterialIn) -> vec4<f32> {\n    return ln_sprite(i) * 2.0;\n}\n";
const CRT: &str = "fn post(i: LnPostIn) -> vec4<f32> {\n    return ln_source(i.uv);\n}\n";
const BROKEN: &str = "fn material(i: LnMaterialIn) -> vec4<f32> {\n    return ln_sprite(i) *;\n}\n";
const BINDS: &str = "@group(2) @binding(0) var<uniform> u: vec4<f32>;\n";

fn sources() -> [ShaderSource; 4] {
    [
        ShaderSource::post("crt", CRT),
        ShaderSource::material("zz_binds", BINDS),
        ShaderSource::material("flash", FLASH),
        ShaderSource::material("broken", BROKEN),
    ]
}

fn fell_back(state: &ShaderState) -> ShaderErrorKind {
    match state {
        ShaderState::FellBack(err) => err.kind,
        other => panic!("expected a fallback, got {other:?}"),
    }
}

fn names(set: &ShaderSet) -> Vec<String> {
    set.status().into_iter().map(|(name, _)| name).collect()
}

#[test]
fn every_source_is_checked_once_and_the_status_is_sorted() {
    let set = ShaderSet::new(&sources());
    assert_eq!(set.generation(), 0);
    assert_eq!(names(&set), ["broken", "crt", "flash", "zz_binds"]);
    let status = set.status();
    assert_eq!(fell_back(&status[0].1), ShaderErrorKind::Parse);
    assert_eq!(status[1].1, ShaderState::Ready);
    assert_eq!(status[2].1, ShaderState::Ready);
    assert_eq!(fell_back(&status[3].1), ShaderErrorKind::Rules);
    assert_eq!(
        set.shader("flash").unwrap().composed,
        compose(ShaderKind::Material, FLASH)
    );
    assert_eq!(set.shader("crt").unwrap().kind, ShaderKind::Post);
    assert!(set.shader("broken").is_none() && set.shader("nope").is_none());
    assert!(ShaderSet::new(&[]).status().is_empty());
}

#[test]
fn a_good_replacement_bumps_the_generation_and_a_bad_one_keeps_the_old_shader() {
    let mut set = ShaderSet::new(&sources());
    set.replace("flash", BRIGHT.to_string()).unwrap();
    assert_eq!(set.generation(), 1);
    assert_eq!(
        set.shader("flash").unwrap().composed,
        compose(ShaderKind::Material, BRIGHT)
    );
    let before = set.status();
    let err = set.replace("flash", BROKEN.to_string()).unwrap_err();
    assert_eq!(
        (err.kind, err.shader.as_str(), err.line),
        (ShaderErrorKind::Parse, "flash", Some(2))
    );
    assert_eq!(set.generation(), 1);
    assert_eq!(set.status(), before);
    assert_eq!(
        set.shader("flash").unwrap().composed,
        compose(ShaderKind::Material, BRIGHT)
    );
    // A fallen-back shader becomes ready once a good version arrives.
    set.replace("broken", FLASH.to_string()).unwrap();
    assert_eq!(set.generation(), 2);
    assert_eq!(set.status()[0].1, ShaderState::Ready);
    // The kind stays the registered one: a material file cannot replace a post pass.
    let err = set.replace("crt", FLASH.to_string()).unwrap_err();
    assert_eq!(err.kind, ShaderErrorKind::Rules);
    assert_eq!(
        set.shader("crt").unwrap().composed,
        compose(ShaderKind::Post, CRT)
    );
    let err = set.replace("missing", FLASH.to_string()).unwrap_err();
    assert_eq!(
        (err.kind, err.shader.as_str()),
        (ShaderErrorKind::Unknown, "missing")
    );
    assert_eq!(
        err.to_string(),
        "shaders/missing.wgsl: unknown: no shader named `missing` is registered"
    );
    assert_eq!(set.generation(), 2);
    assert_eq!(names(&set), ["broken", "crt", "flash", "zz_binds"]);
}

#[test]
fn revert_goes_back_to_the_embedded_source() {
    let mut set = ShaderSet::new(&sources());
    set.replace("flash", BRIGHT.to_string()).unwrap();
    set.replace("broken", FLASH.to_string()).unwrap();
    set.revert("flash");
    assert_eq!(set.generation(), 3);
    assert_eq!(
        set.shader("flash").unwrap().composed,
        compose(ShaderKind::Material, FLASH)
    );
    set.revert("broken");
    assert_eq!(set.generation(), 4);
    assert_eq!(fell_back(&set.status()[0].1), ShaderErrorKind::Parse);
    set.revert("missing");
    assert_eq!(set.generation(), 4);
    assert_eq!(set.status(), ShaderSet::new(&sources()).status());
}

#[test]
fn a_repeated_name_replaces_the_earlier_source() {
    let set = ShaderSet::new(&[
        ShaderSource::material("flash", BROKEN),
        ShaderSource::material("flash", FLASH),
    ]);
    assert_eq!(set.status(), [("flash".to_string(), ShaderState::Ready)]);
    assert_eq!(
        set.shader("flash").unwrap().composed,
        compose(ShaderKind::Material, FLASH)
    );
}

#[test]
fn shaders_past_the_limit_fall_back_and_stay_unregistered() {
    assert_eq!(MAX_SHADERS, 64);
    let names: Vec<&'static str> = (0..66).map(|i| &*format!("s{i:02}").leak()).collect();
    let sources: Vec<ShaderSource> = names
        .iter()
        .map(|&n| ShaderSource::material(n, FLASH))
        .collect();
    let mut set = ShaderSet::new(&sources);
    let status = set.status();
    assert_eq!(status.len(), 66);
    assert!(status[..64].iter().all(|(_, s)| *s == ShaderState::Ready));
    for (name, state) in &status[64..] {
        let ShaderState::FellBack(err) = state else {
            panic!("{name}: {state:?}")
        };
        assert_eq!((err.kind, err.line), (ShaderErrorKind::Rules, None));
        assert!(err.message.contains("64"), "{err}");
    }
    assert_eq!(
        set.replace("s65", BRIGHT.to_string()).unwrap_err().kind,
        ShaderErrorKind::Rules
    );
    assert!(set.shader("s65").is_none());
    assert_eq!(set.generation(), 0);
    set.replace("s63", BRIGHT.to_string()).unwrap();
    assert_eq!(set.generation(), 1);
}
