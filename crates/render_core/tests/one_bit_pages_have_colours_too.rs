//! A renderer with colours reads an atlas page of two bits a pixel as the pixels it was made from.

use game::one_bit::BitPage;
use render_core::atlas_page::decode_page;

const SIZE: [u32; 2] = [45, 7];

/// Black, white and clear pixels; a clear one has no colour of its own.
fn pixels() -> Vec<u8> {
    let kinds = [[0, 0, 0, 255], [255; 4], [0; 4], [255; 4], [0; 4]];
    let one = |i: u32| kinds[(i * i % 11 % 5) as usize];
    (0..SIZE[0] * SIZE[1]).flat_map(one).collect()
}

#[test]
fn a_page_gives_back_its_pixels() {
    let bytes = BitPage::pack(SIZE, &pixels()).unwrap();
    assert_eq!(bytes.len(), 16 + 2 * 8 * 7);
    let page = decode_page(&bytes).unwrap();
    assert_eq!(page.size, SIZE);
    assert!(page.rgba == pixels());
}

#[test]
fn greys_and_colours_do_not_fit() {
    for other in [
        [1, 0, 0, 255],
        [255, 255, 254, 255],
        [0, 0, 0, 254],
        [0, 0, 0, 1],
    ] {
        let mut pixels = pixels();
        pixels[..4].copy_from_slice(&other);
        assert_eq!(BitPage::pack(SIZE, &pixels), None);
    }
    let mut hidden = pixels();
    hidden[8..12].copy_from_slice(&[200, 1, 2, 0]);
    assert_eq!(BitPage::pack(SIZE, &hidden), BitPage::pack(SIZE, &pixels()));
    assert_eq!(BitPage::pack([44, 7], &pixels()), None);
    assert_eq!(BitPage::pack([0, 7], &[]), None);
}

#[test]
fn a_broken_page_is_refused() {
    let bytes = BitPage::pack(SIZE, &pixels()).unwrap();
    for len in 0..bytes.len() {
        assert!(decode_page(&bytes[..len]).is_err(), "{len}");
    }
    let longer = [&bytes[..], &[0]].concat();
    assert!(decode_page(&longer).is_err());
    let mut huge = bytes;
    huge[8..16].fill(255);
    assert!(decode_page(&huge).is_err());
}
