use world::{BLOB_MASKS, blob_index, reduce_blob};

#[test]
fn const_blob_indices_match_the_canonical_order() {
    const INDICES: [u8; 256] = {
        let mut indices = [0; 256];
        let mut i = 0;
        while i < indices.len() {
            indices[i] = blob_index(i as u8);
            i += 1;
        }
        indices
    };
    for mask in 0..=u8::MAX {
        let expected = BLOB_MASKS
            .iter()
            .position(|&m| m == reduce_blob(mask))
            .unwrap();
        assert_eq!(usize::from(INDICES[usize::from(mask)]), expected);
    }
}
