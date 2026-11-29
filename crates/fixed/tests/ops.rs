use fixed::ops::*;
#[test]
fn wrapping() {
    assert_eq!(add(i32::MAX, 1), i32::MIN);
    assert_eq!(sub(i32::MIN, 1), i32::MAX);
    assert_eq!(mul(i32::MAX, 2), -2);
}
#[test]
fn division_matches_wgsl() {
    assert_eq!(div(7, 2), 3);
    assert_eq!(div(-7, 2), -3);
    assert_eq!(div(5, 0), 5);
    assert_eq!(div(i32::MIN, -1), i32::MIN);
    assert_eq!(rem(-7, 2), -1);
    assert_eq!(rem(5, 0), 0);
    assert_eq!(rem(i32::MIN, -1), 0);
}
#[test]
fn shifts_mask_amount() {
    assert_eq!(shl(1, 33), 2);
    assert_eq!(shr(-8, 1), -4);
    assert_eq!(shr(-8, 33), -4);
    assert_eq!(shr_u(0x8000_0000, 31), 1);
}
