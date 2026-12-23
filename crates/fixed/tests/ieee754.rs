use fixed::{
    Fx, Ieee754Error, QuatFx, Vec3Fx, ieee754_le_quat, ieee754_le_vec3, ieee754_u32_to_fx,
    ieee754_u32_to_micros, ieee754_u32_to_q30,
};

#[test]
fn ieee754_decodes_known_bit_patterns_without_floats() {
    assert_eq!(ieee754_u32_to_fx(0x0000_0000), Ok(Fx::ZERO));
    assert_eq!(ieee754_u32_to_fx(0x8000_0000), Ok(Fx::ZERO)); // -0.0
    assert_eq!(ieee754_u32_to_fx(0x3F80_0000), Ok(Fx::ONE)); // 1.0
    assert_eq!(ieee754_u32_to_fx(0xC148_0000), Ok(Fx::ratio(-25, 2))); // -12.5
}

#[test]
fn ieee754_rejects_non_finite_and_rounds_ties_to_even() {
    assert_eq!(ieee754_u32_to_fx(0x7F80_0000), Err(Ieee754Error::Infinite));
    assert_eq!(ieee754_u32_to_fx(0xFF80_0000), Err(Ieee754Error::Infinite));
    assert_eq!(ieee754_u32_to_fx(0x7FC0_0000), Err(Ieee754Error::Nan));
    assert_eq!(
        ieee754_u32_to_fx(0x4700_0000),
        Err(Ieee754Error::OutOfRange)
    ); // +32768.0
    assert_eq!(ieee754_u32_to_fx(0xC700_0000), Ok(Fx(i32::MIN))); // -32768.0 fits in Q16.16
    assert_eq!(ieee754_u32_to_fx(0x0000_0001), Ok(Fx(0))); // smallest positive subnormal (2^-149) must not shift-panic
    // 0.5 ulp of Q16.16 = 2^-17 = 0x3700_0000 -> rounds to even 0; 0.75 ulp = 0x3740_0000 -> 1; 1.5 ulp = 3 * 2^-17 = 0x37C0_0000 -> rounds to even 2.
    assert_eq!(ieee754_u32_to_fx(0x3700_0000), Ok(Fx(0)));
    assert_eq!(ieee754_u32_to_fx(0x3740_0000), Ok(Fx(1)));
    assert_eq!(ieee754_u32_to_fx(0x37C0_0000), Ok(Fx(2)));
    assert_eq!(ieee754_u32_to_micros(0x3F00_0000), Ok(500_000)); // 0.5 s
    assert_eq!(ieee754_u32_to_micros(0x3DCC_CCCD), Ok(100_000)); // the nearest f32 to 0.1 s
    assert_eq!(
        ieee754_u32_to_micros(0xBF80_0000),
        Err(Ieee754Error::OutOfRange)
    );
    let mut id_bytes = [0u8; 16];
    id_bytes[12..16].copy_from_slice(&0x3F80_0000u32.to_le_bytes());
    assert_eq!(ieee754_le_quat(id_bytes), Ok(QuatFx::IDENTITY));
}

#[test]
fn ieee754_q30_vec3_micros_and_error_edges() {
    assert_eq!(ieee754_u32_to_q30(0x3F80_0000), Ok(QuatFx::ONE_Q30));
    assert_eq!(ieee754_u32_to_q30(0xC000_0000), Ok(i32::MIN)); // -2.0 fits in Q2.30
    assert_eq!(
        ieee754_u32_to_q30(0x4000_0000),
        Err(Ieee754Error::OutOfRange)
    ); // +2.0 overflows
    assert_eq!(ieee754_u32_to_q30(0x3FFF_FFFF), Ok(i32::MAX - 127)); // 2.0 - 2^-23 fits in Q2.30

    let mut vec_bytes = [0u8; 12];
    vec_bytes[0..4].copy_from_slice(&0x3F80_0000u32.to_le_bytes()); // 1.0
    vec_bytes[4..8].copy_from_slice(&0xBF00_0000u32.to_le_bytes()); // -0.5
    vec_bytes[8..12].copy_from_slice(&0x4000_0000u32.to_le_bytes()); // 2.0
    assert_eq!(
        ieee754_le_vec3(vec_bytes),
        Ok(Vec3Fx::new(Fx::ONE, Fx::ratio(-1, 2), Fx::from_int(2)))
    );

    // -0.0 seconds is 0 micros; huge positive seconds overflow u64; subnormal rounds to 0.
    assert_eq!(ieee754_u32_to_micros(0x8000_0000), Ok(0));
    assert_eq!(ieee754_u32_to_micros(0x0000_0001), Ok(0));
    assert_eq!(
        ieee754_u32_to_micros(0x7F00_0000),
        Err(Ieee754Error::OutOfRange)
    );
    assert!(!Ieee754Error::Nan.to_string().is_empty());
    assert!(!Ieee754Error::Infinite.to_string().is_empty());
    assert!(!Ieee754Error::OutOfRange.to_string().is_empty());
}
