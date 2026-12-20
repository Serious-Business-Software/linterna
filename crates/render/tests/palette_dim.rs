use game::Color;
use render::pipeline::color_srgb;

#[test]
fn dim_is_appended_so_existing_colours_keep_their_values() {
    assert_eq!(Color::Black.palette_index().unwrap(), 11);
    assert_eq!(Color::Dim.palette_index().unwrap(), 12);
    assert_eq!(color_srgb(Color::Black), [10, 10, 12]);
    assert_eq!(color_srgb(Color::Gray), [140, 140, 150]);
    assert_eq!(color_srgb(Color::Orange), [245, 150, 50]);
}

#[test]
fn dim_is_a_dark_slate_between_the_background_and_gray() {
    let [r, g, b] = color_srgb(Color::Dim);
    assert_eq!([r, g, b], [42, 47, 58]);
    let browser_background = [13u8, 17, 23];
    let gray = color_srgb(Color::Gray);
    for i in 0..3 {
        let v = [r, g, b][i];
        assert!(
            v > browser_background[i] + 20 && v + 60 < gray[i],
            "channel {i}"
        );
    }
}
