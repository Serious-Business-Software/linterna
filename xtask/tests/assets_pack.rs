//! The atlas shelf packer, strip splitting, PNG round trips and the `assets.json` manifest.

use xtask::assets::{
    Image, PAD, PAGE, Rgba, Strip, decode_png, png_bytes, read_manifest, shelf_pack, split_frames,
};

/// Whether two placed frames, each grown by `PAD` on its right and bottom, overlap.
fn touch(a: [u32; 3], sa: [u32; 2], b: [u32; 3], sb: [u32; 2]) -> bool {
    a[0] == b[0]
        && a[1] < b[1] + sb[0] + PAD
        && b[1] < a[1] + sa[0] + PAD
        && a[2] < b[2] + sb[1] + PAD
        && b[2] < a[2] + sa[1] + PAD
}

#[test]
fn packed_frames_stay_inside_the_page_and_one_pixel_apart() {
    let sizes: Vec<[u32; 2]> = (0..300u32)
        .map(|i| [1 + i * 37 % 120, 1 + i * 53 % 90])
        .collect();
    let at = shelf_pack(&sizes).unwrap();
    assert_eq!(at.len(), sizes.len());
    for (i, (&a, &s)) in at.iter().zip(&sizes).enumerate() {
        assert!(a[1] >= PAD && a[2] >= PAD, "frame {i} at {a:?}");
        assert!(
            a[1] + s[0] + PAD <= PAGE && a[2] + s[1] + PAD <= PAGE,
            "frame {i} at {a:?}"
        );
        for j in 0..i {
            assert!(!touch(a, s, at[j], sizes[j]), "frames {j} and {i} touch");
        }
    }
    assert_eq!(at, shelf_pack(&sizes).unwrap(), "packing is deterministic");
}

#[test]
fn tall_frames_go_first_and_a_full_page_spills_to_the_next() {
    let at = shelf_pack(&[[4, 4], [10, 20], [2040, 1500], [2040, 1500]]).unwrap();
    assert_eq!(at[2], [0, 1, 1], "the tallest first, at the top left");
    assert_eq!(at[3], [1, 1, 1], "no room below it: a new page");
    assert_eq!(at[1], [1, 1, 1502], "then the next tallest on a new shelf");
    assert_eq!(at[0], [1, 12, 1502], "beside it, one pixel apart");
}

#[test]
fn a_frame_larger_than_a_page_is_refused() {
    let err = shelf_pack(&[[PAGE - 1, 4]]).unwrap_err().to_string();
    assert!(err.contains("does not fit"), "{err}");
    assert!(shelf_pack(&[[PAGE - 2, PAGE - 2]]).is_ok());
    assert!(shelf_pack(&[[0, 4]]).is_err(), "an empty frame");
}

fn numbered(w: u32, h: u32) -> Rgba {
    Rgba {
        w,
        h,
        px: (0..w * h).flat_map(|i| [i as u8, 0, 0, 255]).collect(),
    }
}

#[test]
fn a_strip_splits_row_major_and_must_divide_evenly() {
    let img = numbered(6, 4);
    let frames = split_frames(&img, Some([3, 2])).unwrap();
    assert_eq!(frames.len(), 4);
    let first = |f: &Rgba| f.px[0];
    assert_eq!(frames.iter().map(first).collect::<Vec<_>>(), [0, 3, 12, 15]);
    assert_eq!(
        frames[3].px[4 * 4],
        22,
        "second row, second pixel of the last frame"
    );
    assert_eq!(split_frames(&img, None).unwrap(), vec![img.clone()]);
    assert!(split_frames(&img, Some([4, 2])).is_err());
    assert!(split_frames(&img, Some([0, 2])).is_err());
}

#[test]
fn the_manifest_reads_plain_paths_and_strips_and_rejects_bad_names_and_keys() {
    let m = read_manifest(
        r#"{"images": {"wall": "art/wall.png", "walk": {"path": "art/walk.png", "frame": [16, 8]}}}"#,
    )
    .unwrap();
    let names: Vec<&String> = m.images.keys().collect();
    assert_eq!(names, ["walk", "wall"], "name order");
    assert_eq!(m.images["wall"], Image::Path("art/wall.png".into()));
    let strip = Strip {
        path: "art/walk.png".into(),
        frame: [16, 8],
    };
    assert_eq!(m.images["walk"], Image::Strip(strip));
    assert_eq!(m.images["walk"].frame(), Some([16, 8]));
    assert_eq!(m.images["wall"].path(), "art/wall.png");
    for bad in [
        r#"{"images": {}, "extra": 1}"#,
        r#"{"images": {"a": {"path": "a.png", "frame": [1, 1], "x": 0}}}"#,
        r#"{"images": {"Wall": "a.png"}}"#,
        r#"{"images": {"9a": "a.png"}}"#,
        r#"{"images": {"atlas": "a.png"}}"#,
    ] {
        assert!(read_manifest(bad).is_err(), "{bad}");
    }
}

#[test]
fn png_bytes_round_trip_through_decode_png() {
    let img = numbered(5, 3);
    assert_eq!(decode_png(&png_bytes(&img).unwrap()).unwrap(), img);
    assert_eq!(png_bytes(&img).unwrap(), png_bytes(&img).unwrap());
}
