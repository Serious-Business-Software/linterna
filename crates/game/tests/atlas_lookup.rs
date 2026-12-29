use game::{Atlas, AtlasSprite, draw::AtlasIndex};
#[test]
fn unsorted_duplicate_names_normals_and_atlas_identity() {
    static SPRITES: [AtlasSprite; 80] = {
        let mut a = [AtlasSprite::new("z", 0, 1); 80];
        a[3] = AtlasSprite::new("hero", 0, 2);
        a[4] = AtlasSprite::new("hero", 0, 3);
        a[70] = AtlasSprite::new("hero#normal", 0, 2);
        a[71] = AtlasSprite::new("z#normal", 0, 4);
        a
    };
    static A: Atlas = Atlas {
        pages: &[],
        rects: &[],
        sprites: &SPRITES,
    };
    static B: Atlas = Atlas {
        pages: &[],
        rects: &[],
        sprites: &SPRITES,
    };
    let index = AtlasIndex::new(&A);
    for name in SPRITES
        .iter()
        .map(|s| s.name)
        .chain(["", "missing", "Hero", "hero#absent"])
    {
        let expected = A.sprite(name);
        assert_eq!(index.sprite(name), expected);
        if let Some(id) = expected {
            assert_eq!(index.normal_of(id), A.normal_of(id));
            assert_eq!(AtlasIndex::new(&B).normal_of(id), B.normal_of(id));
        }
    }
}
