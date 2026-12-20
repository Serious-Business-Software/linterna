use std::path::PathBuf;

use world::TileCoord;
use world::rooms::{
    Level, ObjectKind, PREVIEW_DOOR, PREVIEW_EXIT, PREVIEW_LOOT, PREVIEW_MARKER, PREVIEW_OPEN,
    PREVIEW_OUTLINE, PREVIEW_OUTSIDE, PREVIEW_SEAL, PREVIEW_SOLID, PREVIEW_SPAWN, PREVIEW_START,
    Recipe, TemplateSet, generate, object_cell,
};

fn fixtures() -> (TemplateSet, Recipe) {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/rooms");
    let set = TemplateSet::load_dir(&dir).unwrap();
    let json = std::fs::read_to_string(dir.join("crypt.recipe.json")).unwrap();
    (set, Recipe::from_json(&json).unwrap())
}

/// The colour at the centre of cell `c` (away from outlines).
fn colour(level: &Level, image: &([u32; 2], Vec<u8>), scale: u32, c: TileCoord) -> [u8; 3] {
    let x = (c.x - level.bounds.min.x) as u32 * scale + scale / 2;
    let y = (c.y - level.bounds.min.y) as u32 * scale + scale / 2;
    let i = ((y * image.0[0] + x) * 4) as usize;
    assert_eq!(image.1[i + 3], 255);
    [image.1[i], image.1[i + 1], image.1[i + 2]]
}

#[test]
fn the_preview_draws_tiles_doors_objects_start_and_exit() {
    let (set, recipe) = fixtures();
    let level = generate(&set, &recipe, 6).unwrap();
    let image = level.preview_rgba(&set, 4);
    let [w, h] = level.bounds.size;
    assert_eq!(image.0, [w * 4, h * 4]);
    assert_eq!(image.1.len(), (w * 4 * h * 4 * 4) as usize);
    let at = |c| colour(&level, &image, 4, c);
    assert_eq!(at(level.start.unwrap()), PREVIEW_START);
    assert_eq!(at(level.exit.unwrap()), PREVIEW_EXIT);
    for link in &level.links {
        assert_eq!(at(link.cells.min), PREVIEW_DOOR, "{link:?}");
    }
    for o in &level.objects {
        let c = object_cell(o.x, o.y, o.width, o.height);
        if Some(c) == level.start
            || Some(c) == level.exit
            || level
                .objects
                .iter()
                .any(|p| !std::ptr::eq(p, o) && object_cell(p.x, p.y, p.width, p.height) == c)
        {
            continue;
        }
        let want = match o.kind {
            ObjectKind::Spawn => PREVIEW_SPAWN,
            ObjectKind::Loot => PREVIEW_LOOT,
            ObjectKind::Marker => PREVIEW_MARKER,
        };
        assert_eq!(at(c), want, "{o:?}");
    }
    let (mut seals, mut solid, mut open, mut outside) = (0, 0, 0, 0);
    for y in level.bounds.min.y..level.bounds.min.y + h as i32 {
        for x in level.bounds.min.x..level.bounds.min.x + w as i32 {
            let c = TileCoord { x, y };
            let got = at(c);
            let in_room = level.rooms.iter().any(|r| {
                (r.rect.min.x..r.rect.min.x + r.rect.size[0] as i32).contains(&x)
                    && (r.rect.min.y..r.rect.min.y + r.rect.size[1] as i32).contains(&y)
            });
            if !in_room {
                assert_eq!(got, PREVIEW_OUTSIDE, "{c:?}");
                outside += 1;
            } else if got == PREVIEW_SEAL {
                assert!(level.tiles.get(c).solid, "seals are solid");
                seals += 1;
            } else if got == PREVIEW_SOLID {
                assert!(level.tiles.get(c).solid);
                solid += 1;
            } else if got == PREVIEW_OPEN {
                assert!(!level.tiles.get(c).solid);
                open += 1;
            }
        }
    }
    assert!(
        seals > 0 && solid > 0 && open > 0 && outside > 0,
        "{seals} {solid} {open} {outside}"
    );
    let corner = level.rooms[0].rect.min;
    let px = (((corner.y - level.bounds.min.y) as u32 * 4 * image.0[0]
        + (corner.x - level.bounds.min.x) as u32 * 4)
        * 4) as usize;
    assert_eq!(image.1[px..px + 3], PREVIEW_OUTLINE);
}

#[test]
fn the_preview_scale_is_at_least_one_and_repeats() {
    let (set, recipe) = fixtures();
    let level = generate(&set, &recipe, 6).unwrap();
    let one = level.preview_rgba(&set, 0);
    assert_eq!(one.0, level.bounds.size);
    assert_eq!(one, level.preview_rgba(&set, 1));
    assert_eq!(level.preview_rgba(&set, 3), level.preview_rgba(&set, 3));
}
