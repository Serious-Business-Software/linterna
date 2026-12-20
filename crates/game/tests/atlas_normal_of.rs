//! CL contract test 10: `Atlas::normal_of` finds an image's normal map (`<name>#normal`) when its frame count
//! matches, a mismatch or an atlas without normal maps has none, and `Atlas::sprite` refuses names with `#`, so a game
//! never draws a normal map by accident.

use game::{Atlas, AtlasSprite};

static ATLAS: Atlas = Atlas {
    pages: &[],
    rects: &[],
    sprites: &[
        AtlasSprite::new("hero", 0, 3),
        AtlasSprite::new("wall", 3, 1),
        AtlasSprite::new("lamp", 4, 2),
        AtlasSprite::new("hero#normal", 6, 3),
        AtlasSprite::new("lamp#normal", 9, 1),
    ],
};

static PLAIN: Atlas = Atlas {
    pages: &[],
    rects: &[],
    sprites: &[AtlasSprite::new("hero", 0, 3)],
};

#[test]
fn an_image_finds_its_normal_map() {
    let hero = ATLAS.sprite("hero").unwrap();
    let normal = ATLAS.normal_of(hero).unwrap();
    assert_eq!(normal.name(), "hero#normal");
    assert_eq!(normal.frames(), 3);
}

#[test]
fn images_without_a_matching_normal_map_have_none() {
    assert_eq!(ATLAS.normal_of(ATLAS.sprite("wall").unwrap()), None);
    assert_eq!(
        ATLAS.normal_of(ATLAS.sprite("lamp").unwrap()),
        None,
        "frame counts differ"
    );
    assert_eq!(PLAIN.normal_of(PLAIN.sprite("hero").unwrap()), None);
    // A sprite of another atlas has none in this one.
    assert_eq!(PLAIN.normal_of(ATLAS.sprite("hero").unwrap()), None);
}

#[test]
fn sprite_refuses_normal_map_names() {
    assert_eq!(ATLAS.sprite("hero#normal"), None);
    assert_eq!(ATLAS.sprite("lamp#normal"), None);
}
