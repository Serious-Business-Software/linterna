//! The simpler versions of whole parts are the same triangles, in the same order, as they always were.

use assets3d::LodRange3d;
use devtools::models3d_lod::{DEFAULT_LOD_RATIOS, generate_shared_vb_lods_with_attrs};

/// A rough sheet of 20 by 20 squares, from whole numbers only, so that it is the same on every machine.
fn sheet() -> (Vec<[f32; 3]>, Vec<u32>) {
    let n = 20;
    let place = |v: u32| {
        let (x, y) = (v % (n + 1), v / (n + 1));
        let height = (x * x * 7 + y * 13 + x * y * 5) % 32;
        [x as f32, y as f32, height as f32 / 32.0]
    };
    let square = |c: u32| {
        let a = c / n * (n + 1) + c % n;
        [a, a + 1, a + n + 2, a, a + n + 2, a + n + 1]
    };
    let places = (0..(n + 1) * (n + 1)).map(place).collect();
    (places, (0..n * n).flat_map(square).collect())
}

/// FNV-1a over the indices and the numbers of each version.
fn digest(indices: &[u32], lods: &[LodRange3d]) -> u64 {
    let numbers = lods.iter().flat_map(|l| {
        let error = u32::from(l.max_screen_error_px);
        [
            l.index_offset,
            l.index_count,
            error,
            l.min_distance_fx.0 as u32,
        ]
    });
    let bytes = indices
        .iter()
        .copied()
        .chain(numbers)
        .flat_map(u32::to_le_bytes);
    bytes.fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

#[test]
fn whole_versions_are_as_they_were() {
    let (positions, indices) = sheet();
    let painted: Vec<[f32; 8]> = positions
        .iter()
        .map(|&[x, y, _]| {
            let paint = if (x as u32 / 5 + y as u32 / 5).is_multiple_of(2) {
                1.0
            } else {
                0.5
            };
            [paint, 1.0, 1.0, 1.0, x / 20.0, y / 20.0, 0.0, 0.0]
        })
        .collect();
    let bones: Vec<[u8; 4]> = positions
        .iter()
        .map(|p| [u8::from(p[0] > 9.0), 0, 0, 0])
        .collect();
    let locked: Vec<bool> = (0..positions.len()).map(|v| v % 37 == 0).collect();
    let free = vec![false; positions.len()];
    let plain = vec![[1.0; 8]; positions.len()];
    let run = |locked: &[bool], bones, attrs: &[[f32; 8]]| {
        let ratios = &DEFAULT_LOD_RATIOS;
        let (indices, lods) =
            generate_shared_vb_lods_with_attrs(&positions, &indices, locked, bones, attrs, ratios);
        (lods.len(), digest(&indices, &lods))
    };
    let all = [
        run(&free, None, &plain),
        run(&locked, None, &painted),
        run(&locked, Some(&bones[..]), &painted),
        run(&free, None, &[]),
    ];
    let plain = (3, 0x64c5_7957_2305_b15e);
    let (painted, on_bones) = ((3, 0x908c_278e_9fa3_bd56), (3, 0x3b97_30e9_f510_d659));
    assert_eq!(all, [plain, painted, on_bones, plain]);
}
