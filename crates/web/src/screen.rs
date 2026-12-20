//! The web player's side of the game's screen (E5 rule 9): the page's safe-area insets in drawable pixels, and
//! whether the browser is on a phone. Pure arithmetic, so it builds and is tested natively.

/// The page's computed `env(safe-area-inset-*)` values (CSS pixels, in the order left, top, right, bottom) in
/// drawable pixels: each times `device_pixel_ratio`, rounded up; a negative or non-finite value (or ratio) counts as 0.
pub fn css_insets(
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
    device_pixel_ratio: f64,
) -> [u32; 4] {
    let ratio = if device_pixel_ratio.is_finite() && device_pixel_ratio > 0.0 {
        device_pixel_ratio
    } else {
        0.0
    };
    [left, top, right, bottom].map(|css| {
        let px = css * ratio;
        if px.is_finite() && px > 0.0 {
            px.ceil().min(f64::from(u32::MAX)) as u32
        } else {
            0
        }
    })
}

/// Whether the browser is on a phone: a coarse primary pointer and a screen whose shorter side is under 600 CSS
/// pixels (a portrait game's E1 test). It aligns a portrait frame to the bottom and sets `Platform::mobile`.
pub fn is_phone(coarse_pointer: bool, short_side_css: f64) -> bool {
    coarse_pointer && short_side_css.is_finite() && short_side_css < 600.0
}
