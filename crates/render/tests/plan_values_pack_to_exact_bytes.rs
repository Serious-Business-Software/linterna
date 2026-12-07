//! Conformance test 3 of the render contract: plan numbers become shader numbers by fixed rules, with exact bytes.
//! The expected bit patterns were computed independently (in Python, `f64` then narrowed to `f32`).

use fixed::Fx;
use game::Rgba;
use render::plan::uniforms::{
    LnFrame, frame_bytes, frame_uniforms, fx_to_f32, param_block, rgba_linear_premultiplied,
    u8_to_f32,
};

fn bits(v: [f32; 4]) -> [u32; 4] {
    v.map(f32::to_bits)
}

#[test]
fn plan_values_pack_to_exact_bytes() {
    assert_eq!(std::mem::size_of::<LnFrame>(), 48);
    assert_eq!(fx_to_f32(Fx::ZERO).to_bits(), 0);
    assert_eq!(fx_to_f32(Fx(1)).to_bits(), 0x3780_0000);
    assert_eq!(fx_to_f32(Fx::from_int(256)), 256.0);
    assert_eq!(fx_to_f32(Fx(i32::MAX)).to_bits(), 0x4700_0000);
    assert_eq!(fx_to_f32(Fx(i32::MIN)), -32768.0);
    assert_eq!(fx_to_f32(Fx::parse("-1.5").unwrap()).to_bits(), 0xbfc0_0000);
    assert_eq!(u8_to_f32(0), 0.0);
    assert_eq!(u8_to_f32(255), 1.0);
    assert_eq!(u8_to_f32(128).to_bits(), 0x3f00_8081);
}

#[test]
fn colours_are_linear_and_premultiplied() {
    assert_eq!(
        rgba_linear_premultiplied(Rgba::rgb(255, 255, 255)),
        [1.0; 4]
    );
    assert_eq!(
        rgba_linear_premultiplied(Rgba::rgb(0, 0, 0)),
        [0.0, 0.0, 0.0, 1.0]
    );
    assert_eq!(
        rgba_linear_premultiplied(Rgba::new(255, 255, 255, 0)),
        [0.0; 4]
    );
    assert_eq!(
        bits(rgba_linear_premultiplied(Rgba::new(128, 0, 255, 128))),
        [0x3ddd_e871, 0, 0x3f00_8081, 0x3f00_8081]
    );
    // 10 is below the sRGB curve's knee, so it takes the linear segment.
    assert_eq!(
        bits(rgba_linear_premultiplied(Rgba::rgb(10, 200, 64))),
        [0x3b46_eb61, 0x3f13_dc50, 0x3d51_ffec, 0x3f80_0000]
    );
    assert_eq!(
        bits(rgba_linear_premultiplied(Rgba::new(255, 255, 255, 51))),
        [0x3e4c_cccd; 4]
    );
}

#[test]
fn the_frame_block_has_the_documented_layout() {
    let frame = frame_uniforms(600, 60, 1.0, [1280, 720], 1080);
    assert_eq!(
        frame,
        LnFrame {
            time: 10.0,
            alpha: 1.0,
            tick: 600,
            tick_rate: 60,
            resolution: [1280.0, 720.0],
            texel: [f32::from_bits(0x3a4c_cccd), f32::from_bits(0x3ab6_0b61)],
            virtual_px: 1.5,
            _pad: [0.0; 3],
        }
    );
    let bytes = frame_bytes(&frame);
    let word = |i: usize| u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap());
    let words: Vec<u32> = (0..12).map(word).collect();
    assert_eq!(
        words,
        vec![
            0x4120_0000, // time 10.0
            0x3f80_0000, // alpha 1.0
            600,
            60,
            0x44a0_0000, // 1280.0
            0x4434_0000, // 720.0
            0x3a4c_cccd,
            0x3ab6_0b61,
            0x3fc0_0000, // 1080 / 720
            0,
            0,
            0,
        ]
    );
}

#[test]
fn time_comes_from_ticks_and_wraps_every_hour() {
    let time = |tick, rate, alpha| frame_uniforms(tick, rate, alpha, [8, 8], 720).time;
    assert_eq!(time(0, 60, 0.0), 0.0);
    assert_eq!(time(0, 60, 1.0), 0.0);
    assert_eq!(time(1, 60, 0.0), 0.0);
    assert_eq!(time(10, 60, 0.5).to_bits(), 0x3e22_2222);
    assert_eq!(time(60 * 3600 - 1, 60, 1.0), 3599.9833);
    assert_eq!(time(60 * 3600, 60, 1.0), 0.0);
    assert_eq!(time(60 * 3600 + 1, 60, 1.0).to_bits(), 0x3c88_8889);
    assert_eq!(time(30 * 3600 * 3 + 45, 30, 1.0), 1.5);
    assert_eq!(time(500, 0, 1.0), 0.0);
    // The same tick and fraction always give the same block.
    assert_eq!(
        frame_uniforms(77, 60, 0.25, [3, 5], 360),
        frame_uniforms(77, 60, 0.25, [3, 5], 360)
    );
    let empty = frame_uniforms(1, 60, 1.0, [0, 4], 720);
    assert_eq!((empty.texel, empty.alpha), ([0.0, 0.25], 1.0));
}

#[test]
fn parameters_pack_row_by_row() {
    let mut params = [[Fx::ZERO; 4]; 4];
    for (r, row) in params.iter_mut().enumerate() {
        for (c, v) in row.iter_mut().enumerate() {
            *v = Fx::from_int((r * 4 + c) as i32 - 3);
        }
    }
    let block = param_block(&params);
    for i in 0..16 {
        let got = f32::from_le_bytes(block[i * 4..i * 4 + 4].try_into().unwrap());
        assert_eq!(got, i as f32 - 3.0, "parameter {i}");
    }
    assert_eq!(param_block(&[[Fx::ZERO; 4]; 4]), [0; 64]);
    assert_eq!(
        &param_block(&[[Fx(1); 4]; 4])[..4],
        &0x3780_0000u32.to_le_bytes()
    );
}
