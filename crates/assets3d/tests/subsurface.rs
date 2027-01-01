//! Materials that light goes into are read from two standard extensions, which only mean it together, and kept in a chunk
//! of their own. Packs without them are as before, and damaged ones are refused.

use assets3d::{
    Asset3dError, ChunkCodec, L3d2ChunkSpec, L3d2Header, L3dView, SUBSURFACE_TAG, Subsurface3d,
    extract_textures_and_diagnostics, parse_and_validate_glb, write_l3d2_container,
};
use serde_json::{Value, json};

const THROUGH: &str = "KHR_materials_diffuse_transmission";
const VOLUME: &str = "KHR_materials_volume";

fn glb(materials: &[Value]) -> Vec<u8> {
    let root = json!({
        "asset": { "version": "2.0" },
        "extensionsUsed": [THROUGH, VOLUME],
        "materials": materials,
    });
    let mut text = root.to_string().into_bytes();
    text.resize(text.len().next_multiple_of(4), b' ');
    let mut out = b"glTF".to_vec();
    for word in [2, 20 + text.len() as u32, text.len() as u32, 0x4E4F_534A] {
        out.extend(word.to_le_bytes());
    }
    out.extend(text);
    out
}

fn through() -> Value {
    json!({ "diffuseTransmissionFactor": 0.5, "diffuseTransmissionColorFactor": [1, 0.4, 0.2] })
}

fn volume() -> Value {
    json!({ "thicknessFactor": 0.01, "attenuationDistance": 0.0037, "attenuationColor": [0.6, 0.2, 0] })
}

fn both(through: &Value, volume: &Value) -> Value {
    json!({ "extensions": { THROUGH: through, VOLUME: volume } })
}

fn skin() -> Subsurface3d {
    Subsurface3d {
        material: 1,
        through: 32768,
        tint: [65535, 26214, 13107],
        color: [39321, 13107, 0],
        distance: 3700,
    }
}

/// What the importer says it did not understand, and whether a strict import takes the file.
fn degraded(file: &[u8]) -> (Vec<String>, bool) {
    let glb = parse_and_validate_glb(file).unwrap();
    let (_, said) = extract_textures_and_diagnostics(&glb, false).unwrap();
    let strict = extract_textures_and_diagnostics(&glb, true).is_ok();
    (said.degraded_extensions, strict)
}

#[test]
fn the_two_extensions_together_are_a_material_that_light_goes_into() {
    let file = glb(&[json!({}), both(&through(), &volume())]);
    let found = Subsurface3d::from_glb(&file).unwrap();
    assert_eq!(found.len(), 1);
    let near = |a: u16, b: u16| a.abs_diff(b) <= 1;
    assert_eq!((found[0].material, found[0].distance), (1, 3700));
    assert!(near(found[0].through, skin().through));
    let pairs = [(found[0].tint, skin().tint), (found[0].color, skin().color)];
    for (got, want) in pairs {
        assert!(got.iter().zip(want).all(|(&a, b)| near(a, b)), "{got:?}");
    }
    assert_eq!(degraded(&file), (vec![], true));
}

#[test]
fn colors_that_are_left_out_are_white() {
    let file = glb(&[both(
        &json!({ "diffuseTransmissionFactor": 1 }),
        &json!({ "thicknessFactor": 1, "attenuationDistance": 2 }),
    )]);
    let found = Subsurface3d::from_glb(&file).unwrap()[0];
    assert_eq!((found.tint, found.color), ([65535; 3], [65535; 3]));
    assert_eq!((found.through, found.distance), (65535, 2_000_000));
}

#[test]
fn either_one_alone_means_something_else_and_is_reported_as_before() {
    let without = |part: &Value, name: &str| {
        let mut part = part.clone();
        part.as_object_mut().unwrap().remove(name);
        part
    };
    let cases = [
        json!({ "extensions": { THROUGH: through() } }),
        json!({ "extensions": { VOLUME: volume() } }),
        both(&through(), &without(&volume(), "thicknessFactor")),
        both(&through(), &without(&volume(), "attenuationDistance")),
        both(&without(&through(), "diffuseTransmissionFactor"), &volume()),
    ];
    for material in cases {
        let file = glb(std::slice::from_ref(&material));
        assert_eq!(Subsurface3d::from_glb(&file).unwrap(), [], "{material}");
        let (said, strict) = degraded(&file);
        assert!(!said.is_empty() && !strict, "{material}: {said:?}");
    }
}

#[test]
fn textures_of_the_two_are_not_read_and_that_is_reported() {
    let places = [
        (0, "diffuseTransmissionTexture"),
        (0, "diffuseTransmissionColorTexture"),
        (1, "thicknessTexture"),
    ];
    for (which, name) in places {
        let mut parts = [through(), volume()];
        parts[which][name] = json!({ "index": 0 });
        let file = glb(&[both(&parts[0], &parts[1])]);
        assert_eq!(Subsurface3d::from_glb(&file).unwrap().len(), 1, "{name}");
        let (said, strict) = degraded(&file);
        assert!(said.len() == 2 && !strict, "{name}: {said:?}");
    }
}

#[test]
fn a_share_above_one_is_refused() {
    let file = glb(&[both(
        &json!({ "diffuseTransmissionFactor": 1.5 }),
        &volume(),
    )]);
    let found = Subsurface3d::from_glb(&file);
    assert!(matches!(found, Err(Asset3dError::DecimalOutOfRange(_))));
}

/// The chunk of [`skin`], written out.
fn chunk() -> Vec<u8> {
    let words = [
        1, 1, 1, 32768, 65535, 26214, 13107, 39321, 13107, 0, 3700, 0,
    ];
    words.iter().flat_map(|w: &u16| w.to_le_bytes()).collect()
}

fn read(raw: &[u8]) -> Result<Vec<Subsurface3d>, Asset3dError> {
    let spec = L3d2ChunkSpec {
        tag: SUBSURFACE_TAG,
        codec: ChunkCodec::Raw,
        align_log2: 4,
        flags: 0,
        raw,
    };
    let file = write_l3d2_container(&L3d2Header::default(), &[spec]).unwrap();
    L3dView::parse(&file).unwrap().subsurface()
}

#[test]
fn the_chunk_has_these_bytes_and_comes_back() {
    assert_eq!(Subsurface3d::encode(&[skin()]).unwrap(), chunk());
    assert_eq!(read(&chunk()).unwrap(), [skin()]);
    let none = write_l3d2_container(&L3d2Header::default(), &[]).unwrap();
    assert_eq!(L3dView::parse(&none).unwrap().subsurface().unwrap(), []);
}

#[test]
fn a_damaged_chunk_is_refused() {
    let with = |at: usize, v: u8| {
        let mut raw = chunk();
        raw[at] = v;
        raw
    };
    let mut no_distance = chunk();
    no_distance[20..].fill(0);
    let mut twice = chunk();
    twice[2] = 2;
    twice.extend_from_within(4..);
    let mut long = chunk();
    long.push(0);
    let cases = [
        (with(0, 2), "subsurface version"),
        (with(2, 2), "subsurface length"),
        (with(2, 0), "subsurface length"),
        (chunk()[..20].to_vec(), "subsurface length"),
        (long, "subsurface length"),
        (no_distance, "subsurface distance"),
        (twice, "subsurface material order"),
        (vec![1, 0, 0, 0], "subsurface without a material"),
    ];
    for (raw, want) in cases {
        match read(&raw) {
            Err(Asset3dError::InvalidL3d(why)) => assert_eq!(why, want),
            other => panic!("{want}: {other:?}"),
        }
    }
}
