//! The render contract's comparison classes: Exact, Near (every channel within 3) and Filtered (99% of pixels
//! within 4, all within 16, each channel's mean absolute error at most 1.0).

use render::compare::{Class, check, diff};
use render::readback::RgbaImage;

fn image(width: u32, height: u32, value: u8) -> RgbaImage {
    let pixels = vec![value; (width * height * 4) as usize];
    RgbaImage {
        width,
        height,
        pixels,
    }
}

#[test]
fn identical_images_pass_every_class() {
    let a = image(10, 10, 100);
    for class in [Class::Exact, Class::Near, Class::Filtered] {
        assert_eq!(check(&a, &a.clone(), class), Ok(()), "{class:?}");
    }
    let d = diff(&a, &a).unwrap();
    assert_eq!((d.max, d.within_4, d.mean), (0, 1.0, [0.0; 4]));
}

#[test]
fn near_allows_three_per_channel_and_no_more() {
    let a = image(10, 10, 100);
    let mut b = a.clone();
    b.pixels[5] = 103;
    assert!(check(&b, &a, Class::Exact).is_err());
    assert_eq!(check(&b, &a, Class::Near), Ok(()));
    b.pixels[5] = 96;
    assert!(
        check(&b, &a, Class::Near)
            .unwrap_err()
            .contains("max channel difference 4")
    );
    assert_eq!(check(&b, &a, Class::Filtered), Ok(()));
}

#[test]
fn filtered_counts_pixels_bounds_the_worst_and_the_mean() {
    // 100 by 10: one pixel of 1000 may be off by up to 16, but not 17.
    let a = image(100, 10, 100);
    let mut b = a.clone();
    b.pixels[0] = 116;
    assert_eq!(check(&b, &a, Class::Filtered), Ok(()));
    b.pixels[0] = 117;
    assert!(check(&b, &a, Class::Filtered).is_err());
    // Eleven pixels off by 5 in red is 1.1% of pixels outside 4.
    let mut c = a.clone();
    for p in 0..11 {
        c.pixels[p * 4] = 105;
    }
    let d = diff(&c, &a).unwrap();
    assert!((d.within_4 - 0.989).abs() < 1e-9, "{d:?}");
    assert!(check(&c, &a, Class::Filtered).is_err());
    // Every pixel off by 2 in green passes the counts but a mean of 2.0 fails.
    let mut e = a.clone();
    for p in 0..1000 {
        e.pixels[p * 4 + 1] = 102;
    }
    let d = diff(&e, &a).unwrap();
    assert_eq!((d.max, d.within_4, d.mean), (2, 1.0, [0.0, 2.0, 0.0, 0.0]));
    assert_eq!(check(&e, &a, Class::Near), Ok(()));
    assert!(check(&e, &a, Class::Filtered).is_err());
}

#[test]
fn different_sizes_never_match() {
    let err = diff(&image(4, 2, 0), &image(2, 4, 0)).unwrap_err();
    assert_eq!(err, "sizes differ: 4x2 and 2x4");
}
