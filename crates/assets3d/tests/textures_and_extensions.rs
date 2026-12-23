use assets3d::{Asset3dError, extract_textures_and_diagnostics, parse_and_validate_glb};
use fixed::Fx;
use game::Rgba;
use serde_json::json;

fn pack_glb(json: serde_json::Value, bin: &[u8]) -> Vec<u8> {
    let mut j_pad = serde_json::to_vec(&json).expect("json");
    while !j_pad.len().is_multiple_of(4) {
        j_pad.push(b' ');
    }
    let mut b_pad = bin.to_vec();
    while !b_pad.len().is_multiple_of(4) {
        b_pad.push(0);
    }
    let total = 12 + 8 + j_pad.len() + 8 + b_pad.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(j_pad.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
    out.extend_from_slice(&j_pad);
    out.extend_from_slice(&(b_pad.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x004E_4942u32.to_le_bytes());
    out.extend_from_slice(&b_pad);
    out
}

fn make_rgba_png(w: u32, h: u32, px: [u8; 4]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().unwrap();
    let data = px.repeat((w * h) as usize);
    writer.write_image_data(&data).unwrap();
    drop(writer);
    out
}

#[test]
fn textures_and_extension_policy_validate_png_and_required_extensions() {
    let png_bytes = make_rgba_png(2, 2, [200, 100, 50, 255]);
    let glb = pack_glb(
        json!({
            "asset": { "version": "2.0" },
            "extensionsUsed": [
                "KHR_materials_emissive_strength",
                "KHR_materials_specular",
                "KHR_texture_transform",
                "KHR_lights_punctual"
            ],
            "extensions": {
                "KHR_lights_punctual": {
                    "lights": [{ "name": "sun", "type": "directional", "color": [1, 0.8, 0.6], "intensity": 2.5 }]
                }
            },
            "bufferViews": [{ "buffer": 0, "byteOffset": 0, "byteLength": png_bytes.len() }],
            "images": [{ "bufferView": 0, "mimeType": "image/png" }],
            "textures": [{ "source": 0 }]
        }),
        &png_bytes,
    );
    let parsed = parse_and_validate_glb(&glb).unwrap();
    let (texs, diag) = extract_textures_and_diagnostics(&parsed, false).unwrap();
    assert_eq!(texs.len(), 1);
    assert_eq!((texs[0].width, texs[0].height), (2, 2));
    assert_eq!(&texs[0].rgba[0..4], &[200, 100, 50, 255]);
    assert!(
        diag.degraded_extensions
            .contains(&"KHR_materials_specular".to_owned())
    );
    assert!(
        diag.degraded_extensions
            .contains(&"KHR_lights_punctual".to_owned())
    );
    assert!(
        !diag
            .degraded_extensions
            .contains(&"KHR_texture_transform".to_owned())
    );
    assert_eq!(diag.punctual_lights.len(), 1);
    assert_eq!(diag.punctual_lights[0].color, Rgba::new(255, 204, 153, 255));
    assert_eq!(
        diag.punctual_lights[0].intensity,
        Fx::from_decimal("2.5").unwrap()
    );

    assert!(matches!(
        extract_textures_and_diagnostics(&parsed, true),
        Err(Asset3dError::UnsupportedUsedExtension(ref e)) if e == "KHR_materials_specular"
    ));

    let req_fail = pack_glb(
        json!({ "asset": { "version": "2.0" }, "extensionsRequired": ["EXT_meshopt_compression"] }),
        &[],
    );
    assert!(matches!(
        extract_textures_and_diagnostics(&parse_and_validate_glb(&req_fail).unwrap(), false),
        Err(Asset3dError::UnsupportedRequiredExtension(ref e)) if e == "EXT_meshopt_compression"
    ));

    let corrupt_png = pack_glb(
        json!({
            "asset": { "version": "2.0" },
            "bufferViews": [{ "buffer": 0, "byteOffset": 0, "byteLength": 4 }],
            "images": [{ "bufferView": 0, "mimeType": "image/png" }]
        }),
        b"nope",
    );
    assert!(matches!(
        extract_textures_and_diagnostics(&parse_and_validate_glb(&corrupt_png).unwrap(), false),
        Err(Asset3dError::InvalidTexture(_))
    ));
}
