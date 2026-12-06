use world::import::TileTransform;

#[test]
fn every_tiled_gid_combination_decodes_flags_and_pure_rotation() {
    const H: u32 = 0x8000_0000;
    const V: u32 = 0x4000_0000;
    const D: u32 = 0x2000_0000;
    let cases = [
        (0, [false, false, false], 0),
        (H, [true, false, false], 0),
        (V, [false, true, false], 0),
        (H | V, [true, true, false], 2),
        (D, [false, false, true], 0),
        (D | H, [true, false, true], 3),
        (D | V, [false, true, true], 1),
        (D | H | V, [true, true, true], 0),
    ];
    for (gid, [flip_x, flip_y, diagonal], rotation) in cases {
        let (base, transform) = TileTransform::from_gid(gid | 7);
        assert_eq!(base, 7);
        assert_eq!(
            transform,
            TileTransform {
                flip_x,
                flip_y,
                diagonal
            }
        );
        assert_eq!(transform.rotation_quarters(), rotation, "gid {gid:#x}");
    }
}
