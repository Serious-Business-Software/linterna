use fixed::{StateHash, mix32, rand, rand_below};

#[test]
fn vectors() {
    assert_eq!(mix32(0), 0);
    assert_eq!(mix32(1), 0x688990c0);
    assert_eq!(mix32(0xdeadbeef), 0xe628c683);
    assert_eq!(rand(1, 2, 3, 4), 0x8f0ba4b8);
    assert_eq!(rand(0, 0, 0, 0), 0x41f39e5e);
    assert_eq!(rand_below(u32::MAX, 10), 9);
    assert_eq!(rand_below(0, 10), 0);
}

#[test]
fn state_hash_is_order_independent() {
    let s7 = StateHash::slot(7, &[1, 2, 3]);
    let s8 = StateHash::slot(8, &[4, 5]);
    assert_eq!(s7.to_hex(), "1a788e838b058b68");
    assert_eq!(s7.combine(s8), s8.combine(s7));
    assert_eq!(s7.combine(s8).to_hex(), "ec0ea4bd79869131");
    assert_eq!(
        StateHash::from_hex("ec0ea4bd79869131"),
        Some(s7.combine(s8))
    );
}
