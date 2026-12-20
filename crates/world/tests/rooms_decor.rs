use std::path::PathBuf;

use fixed::{Rng, mix32, rand, rand_below};
use world::rooms::{
    DECOR_STREAM, DecorMask, DecorOn, DecorPass, HOOK_STREAM, Level, Recipe, TemplateSet, decorate,
    generate, generate_with,
};
use world::{TileCoord, blob_index, blob_mask, edge_mask};

fn fixtures() -> (TemplateSet, Recipe) {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/rooms");
    let set = TemplateSet::load_dir(&dir).unwrap();
    let json = std::fs::read_to_string(dir.join("crypt.recipe.json")).unwrap();
    (set, Recipe::from_json(&json).unwrap())
}

/// The level of `seed` generated without decoration passes.
fn plain(seed: u32) -> (TemplateSet, Recipe, Level) {
    let (set, recipe) = fixtures();
    let mut bare = recipe.clone();
    bare.decor.clear();
    let level = generate(&set, &bare, seed).unwrap();
    (set, recipe, level)
}

fn room_cells(level: &Level) -> Vec<TileCoord> {
    let mut out = Vec::new();
    for r in &level.rooms {
        for y in r.rect.min.y..r.rect.min.y + r.rect.size[1] as i32 {
            for x in r.rect.min.x..r.rect.min.x + r.rect.size[0] as i32 {
                out.push(TileCoord { x, y });
            }
        }
    }
    out
}

fn solid(level: &Level, c: TileCoord) -> bool {
    let in_room = level.rooms.iter().any(|r| {
        (r.rect.min.x..r.rect.min.x + r.rect.size[0] as i32).contains(&c.x)
            && (r.rect.min.y..r.rect.min.y + r.rect.size[1] as i32).contains(&c.y)
    });
    !in_room || level.tiles.get(c).solid
}

fn at(c: TileCoord, dx: i32, dy: i32) -> TileCoord {
    TileCoord {
        x: c.x + dx,
        y: c.y + dy,
    }
}

#[test]
fn scatter_writes_open_cells_matching_on_from_each_cells_own_hash() {
    for on in [
        DecorOn::Floor,
        DecorOn::Ceiling,
        DecorOn::Wall,
        DecorOn::Open,
    ] {
        let (_, _, mut level) = plain(21);
        let before = level.digest();
        let tiles_before = level.tiles.clone();
        let pass = DecorPass::Scatter {
            layer: "decor".into(),
            tiles: vec![40, 41, 42],
            chance: [1, 3],
            on,
        };
        // Pass index 1: an earlier pass shifts the stream.
        let passes = [
            DecorPass::Scatter {
                layer: "other".into(),
                tiles: vec![7],
                chance: [0, 1],
                on,
            },
            pass,
        ];
        decorate(&mut level, &passes);
        assert_ne!(level.digest(), before);
        let decor = &level.layers["decor"];
        let mut written = 0;
        for c in room_cells(&level) {
            assert_eq!(
                level.tiles.get(c),
                tiles_before.get(c),
                "collision never changes"
            );
            let matches = match on {
                DecorOn::Floor => solid(&level, at(c, 0, 1)),
                DecorOn::Ceiling => solid(&level, at(c, 0, -1)),
                DecorOn::Wall => solid(&level, at(c, -1, 0)) || solid(&level, at(c, 1, 0)),
                DecorOn::Open => true,
            };
            let r = rand(level.sub_seed, c.x as u32, c.y as u32, DECOR_STREAM + 1);
            let expected = (!solid(&level, c) && matches && rand_below(r, 3) < 1)
                .then(|| [40, 41, 42][rand_below(mix32(r), 3) as usize]);
            let got = decor.get(c);
            assert_eq!((got.id != 0).then_some(got.id), expected, "{on:?} at {c:?}");
            assert!(!got.solid && !got.opaque);
            written += usize::from(got.id != 0);
        }
        assert!(written > 0, "{on:?}");
        assert!(
            !level.layers.contains_key("other"),
            "a chance of 0 writes nothing"
        );
    }
}

#[test]
fn scatter_skips_cells_already_drawn_and_repeats_exactly() {
    let (_, _, level) = plain(30);
    let pass = DecorPass::Scatter {
        layer: "back".into(),
        tiles: vec![50],
        chance: [1, 1],
        on: DecorOn::Open,
    };
    let mut a = level.clone();
    decorate(&mut a, std::slice::from_ref(&pass));
    for c in room_cells(&level) {
        let was = level.layers["back"].get(c).id;
        let want = if was != 0 || solid(&level, c) {
            was
        } else {
            50
        };
        assert_eq!(a.layers["back"].get(c).id, want, "{c:?}");
    }
    let mut b = level.clone();
    decorate(&mut b, &[pass]);
    assert_eq!(a.digest(), b.digest());
}

#[test]
fn autotile_writes_first_plus_the_mask_index_on_every_solid_cell() {
    for mask in [DecorMask::Blob, DecorMask::Edge] {
        let (_, _, mut level) = plain(8);
        decorate(
            &mut level,
            &[DecorPass::Autotile {
                layer: "terrain".into(),
                mask,
                first: 16,
            }],
        );
        let terrain = &level.layers["terrain"];
        for c in room_cells(&level) {
            let s = |dx, dy| solid(&level, at(c, dx, dy));
            let index = match mask {
                DecorMask::Blob => blob_index(blob_mask([
                    s(0, -1),
                    s(1, -1),
                    s(1, 0),
                    s(1, 1),
                    s(0, 1),
                    s(-1, 1),
                    s(-1, 0),
                    s(-1, -1),
                ])),
                DecorMask::Edge => edge_mask([s(0, -1), s(1, 0), s(0, 1), s(-1, 0)]),
            };
            let want = if level.tiles.get(c).solid {
                16 + u16::from(index)
            } else {
                0
            };
            assert_eq!(terrain.get(c).id, want, "{mask:?} at {c:?}");
        }
    }
}

#[test]
fn generate_runs_the_recipes_passes_and_the_hook_gets_its_stream() {
    let (set, recipe, bare) = plain(2);
    let level = generate(&set, &recipe, 2).unwrap();
    assert_eq!(level.rooms, bare.rooms, "decoration changes no room");
    assert!(level.layers.contains_key("decor") && level.layers.contains_key("terrain"));
    let mut by_hand = bare.clone();
    decorate(&mut by_hand, &recipe.decor);
    assert_eq!(by_hand.digest(), level.digest());

    let mut seen = None;
    let hooked = generate_with(&set, &recipe, 2, &mut |level, rng| {
        seen = Some(rng.below(1_000_000));
        level.start = Some(TileCoord { x: -5, y: -5 });
        level.recipe = "edited".into();
    })
    .unwrap();
    let mut expected = Rng::with_stream(level.sub_seed, HOOK_STREAM);
    assert_eq!(seen, Some(expected.below(1_000_000)));
    assert_eq!(HOOK_STREAM, 0x3_0000);
    assert_eq!(DECOR_STREAM, 0x2_0000);
    assert_eq!(
        (hooked.start, hooked.recipe.as_str()),
        (Some(TileCoord { x: -5, y: -5 }), "edited")
    );
    assert_eq!(
        generate_with(&set, &recipe, 2, &mut |_, _| {})
            .unwrap()
            .digest(),
        level.digest()
    );
}

#[test]
fn golden_digests_with_decoration() {
    let (set, recipe) = fixtures();
    let digests: Vec<String> = (1..=3)
        .map(|seed| generate(&set, &recipe, seed).unwrap().digest().to_hex())
        .collect();
    assert_eq!(
        digests,
        ["090bc263337c5c42", "ad61c9b620618919", "889a07f9a9795f9a"]
    );
}
