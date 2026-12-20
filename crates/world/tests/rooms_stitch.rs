use std::collections::BTreeMap;

use fixed::{Fx, Rng};
use serde_json::json;
use world::import::PropertyMap;
use world::rooms::{
    Door, Level, ObjectKind, Recipe, RoomTemplate, Side, TemplateLayer, TemplateObject,
    TemplateSet, build_graph, pick_weighted, place_rooms, stitch,
};
use world::{Tile, TileCoord};

use Side::{Left, Right, Top};

fn object(
    kind: ObjectKind,
    class: &str,
    x: i32,
    table: Option<&str>,
    variant: Option<&str>,
) -> TemplateObject {
    TemplateObject {
        kind,
        class: class.into(),
        name: format!("{class}_{x}"),
        x: Fx::from_int(x),
        y: Fx::from_int(5),
        width: Fx::ZERO,
        height: Fx::ZERO,
        table: table.map(Into::into),
        variant: variant.map(|o| ("props".to_string(), o.to_string())),
        properties: PropertyMap::new(),
    }
}

/// A 10 by 7 room with a solid border open at its doors (3 wide at offset 2 on the sides, offset 4
/// on top), a background layer, a `props` variant group with options `crates` (weight 3) and
/// `pillars` (weight 1), and objects.
fn template(id: &str, tag: &str, sides: &[Side]) -> RoomTemplate {
    let (w, h) = (10u32, 7u32);
    let doors: Vec<Door> = sides
        .iter()
        .map(|&side| Door {
            side,
            offset: if side == Top { 4 } else { 2 },
            width: 3,
            kind: String::new(),
        })
        .collect();
    let mut t = RoomTemplate {
        id: id.into(),
        size: [w, h],
        tags: [tag.to_string()].into(),
        weight: 1,
        seal_tile: 7,
        tileset: None,
        layers: vec![],
        one_way: Default::default(),
        doors,
        objects: vec![
            object(ObjectKind::Spawn, "spawn", 2, Some("foes"), None),
            object(ObjectKind::Loot, "loot", 4, Some("loot"), Some("crates")),
            object(ObjectKind::Marker, "waypoint", 6, None, None),
        ],
        variant_weights: BTreeMap::from([
            (("props".to_string(), "crates".to_string()), 3),
            (("props".to_string(), "pillars".to_string()), 1),
        ]),
    };
    let mut solid = vec![0u16; (w * h) as usize];
    let mut back = vec![0u16; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) as usize;
            if x == 0 || y == 0 || x == w - 1 || y == h - 1 {
                solid[i] = 2;
            } else {
                back[i] = 3;
            }
        }
    }
    let cells: Vec<[u32; 2]> = t.doors.iter().flat_map(|d| t.door_cells(d)).collect();
    for [x, y] in cells {
        solid[(y * w + x) as usize] = 0;
    }
    let mut crates = vec![0u16; (w * h) as usize];
    crates[(5 * w + 3) as usize] = 10;
    let mut pillars = vec![0u16; (w * h) as usize];
    pillars[(4 * w + 5) as usize] = 11;
    t.layers = vec![
        TemplateLayer {
            name: "solid".into(),
            collision: true,
            variant: None,
            tiles: solid,
        },
        TemplateLayer {
            name: "back".into(),
            collision: false,
            variant: None,
            tiles: back,
        },
        TemplateLayer {
            name: "decor".into(),
            collision: false,
            variant: Some(("props".into(), "crates".into())),
            tiles: crates,
        },
        TemplateLayer {
            name: "decor".into(),
            collision: false,
            variant: Some(("props".into(), "pillars".into())),
            tiles: pillars,
        },
    ];
    t
}

fn set() -> TemplateSet {
    TemplateSet::new(vec![
        template("a_entrance", "entrance", &[Right, Top]),
        template("b_hall", "combat", &[Left, Right, Top]),
        template("c_exit", "exit", &[Left]),
        template("d_attic", "attic", &[Side::Bottom]),
    ])
    .unwrap()
}

fn recipe() -> Recipe {
    Recipe::from_json(
        &json!({
            "version": 1, "name": "stitch", "movement": {"mode": "none"},
            "main": [{"tag": "entrance"}, {"tag": "combat", "count": [1, 3]}, {"tag": "exit"}],
            "branches": [{"tag": "attic", "count": [0, 1], "from": ["combat", "entrance"]}],
            "tables": {"foes": [{"value": "bat", "weight": 1}, {"value": "rat", "weight": 1}],
                       "loot": [{"value": "coin", "weight": 1}]}
        })
        .to_string(),
    )
    .unwrap()
}

fn level(seed: u32) -> Option<Level> {
    let (r, s) = (recipe(), set());
    let g = build_graph(&r, &s, seed).unwrap();
    let (placed, links) = place_rooms(&r, &s, &g, seed).ok()?;
    Some(stitch(&r, &s, &g, &placed, &links, [seed, 0, seed]))
}

fn template_of<'a>(s: &'a TemplateSet, id: &str) -> &'a RoomTemplate {
    s.templates().iter().find(|t| t.id == id).unwrap()
}

#[test]
fn stitched_tiles_are_the_templates_at_their_offsets_with_seals_over_unused_doors() {
    let s = set();
    let mut checked = 0;
    for seed in 0..60 {
        let Some(level) = level(seed) else { continue };
        checked += 1;
        assert_eq!(
            (
                level.seed,
                level.attempt,
                level.sub_seed,
                level.recipe.as_str()
            ),
            (seed, 0, seed, "stitch")
        );
        let (mut min, mut max) = ([i32::MAX; 2], [i32::MIN; 2]);
        for room in &level.rooms {
            let t = template_of(&s, &room.template);
            assert!(t.tags.contains(&room.tag));
            let used: Vec<[i32; 2]> = level
                .links
                .iter()
                .filter(|l| l.parent == room.node || l.child == room.node)
                .flat_map(|l| {
                    let c = l.cells;
                    (0..c.size[1] as i32).flat_map(move |dy| {
                        (0..c.size[0] as i32).map(move |dx| [c.min.x + dx, c.min.y + dy])
                    })
                })
                .collect();
            let o = room.rect.min;
            min = [min[0].min(o.x), min[1].min(o.y)];
            max = [max[0].max(o.x + 10), max[1].max(o.y + 7)];
            for y in 0..7 {
                for x in 0..10 {
                    let at = TileCoord {
                        x: o.x + x,
                        y: o.y + y,
                    };
                    let i = (y * 10 + x) as usize;
                    let door = t
                        .doors
                        .iter()
                        .any(|d| t.door_cells(d).any(|c| c == [x as u32, y as u32]));
                    let got = level.tiles.get(at);
                    let wanted = t.layers[0].tiles[i];
                    if door {
                        // A door cell is open when one of this room's links uses it (on either side).
                        let open = used.iter().any(|c| {
                            [c[0], c[1]] == [at.x, at.y]
                                || (c[0] - at.x).abs() + (c[1] - at.y).abs() == 1
                        });
                        if open {
                            assert_eq!(got, Tile::EMPTY, "used door at {at:?}");
                        } else {
                            assert_eq!(
                                got,
                                Tile {
                                    id: 7,
                                    solid: true,
                                    opaque: true
                                },
                                "sealed door at {at:?}"
                            );
                        }
                    } else if wanted != 0 {
                        assert_eq!(
                            got,
                            Tile {
                                id: wanted,
                                solid: true,
                                opaque: true
                            }
                        );
                    } else {
                        assert_eq!(got, Tile::EMPTY);
                    }
                    let back = level.layers["back"].get(at);
                    assert_eq!(
                        back,
                        Tile {
                            id: t.layers[1].tiles[i],
                            solid: false,
                            opaque: false
                        }
                    );
                }
            }
        }
        assert_eq!(
            level.bounds.min,
            TileCoord {
                x: min[0],
                y: min[1]
            }
        );
        assert_eq!(
            level.bounds.size,
            [(max[0] - min[0]) as u32, (max[1] - min[1]) as u32]
        );
        assert_eq!(
            level.tiles.get(TileCoord {
                x: min[0] - 1,
                y: min[1] - 1
            }),
            Tile::EMPTY
        );
        assert_eq!(level.layers.keys().collect::<Vec<_>>(), ["back", "decor"]);
        assert!(level.start.is_none() && level.exit.is_none());
    }
    assert!(checked > 30, "{checked}");
}

#[test]
fn variants_pick_one_option_per_room_from_its_own_stream() {
    let mut crates_seen = 0;
    let mut rooms_seen = 0;
    for seed in 0..60 {
        let Some(level) = level(seed) else { continue };
        for room in &level.rooms {
            rooms_seen += 1;
            let mut rng = Rng::with_stream(seed, 0x100 + room.node);
            let option = ["crates", "pillars"][pick_weighted(&mut rng, &[3, 1])];
            assert_eq!(
                room.variants,
                BTreeMap::from([("props".to_string(), option.to_string())])
            );
            let o = room.rect.min;
            let crate_tile = level.layers["decor"].get(TileCoord {
                x: o.x + 3,
                y: o.y + 5,
            });
            let pillar_tile = level.layers["decor"].get(TileCoord {
                x: o.x + 5,
                y: o.y + 4,
            });
            assert_eq!(
                (crate_tile.id, pillar_tile.id),
                if option == "crates" { (10, 0) } else { (0, 11) }
            );
            let loot = level
                .objects
                .iter()
                .filter(|ob| ob.room == room.node && ob.kind == ObjectKind::Loot)
                .count();
            assert_eq!(
                loot,
                usize::from(option == "crates"),
                "variant objects follow their option"
            );
            crates_seen += usize::from(option == "crates");
        }
    }
    assert!(
        crates_seen * 2 > rooms_seen,
        "weight 3 against 1: {crates_seen} of {rooms_seen}"
    );
}

#[test]
fn objects_are_translated_in_room_order_and_tables_pick_by_weight() {
    let mut picks = [0u32; 2];
    for seed in 0..300 {
        let Some(level) = level(seed) else { continue };
        let rooms: Vec<u32> = level.objects.iter().map(|o| o.room).collect();
        assert!(rooms.windows(2).all(|w| w[0] <= w[1]));
        for room in &level.rooms {
            let mine: Vec<_> = level
                .objects
                .iter()
                .filter(|o| o.room == room.node)
                .collect();
            let o = room.rect.min;
            let mut rng = Rng::with_stream(seed, 0x1_0000 + room.node);
            for ob in &mine {
                assert_eq!(ob.y, Fx::from_int(o.y + 5));
                let x = ob.x.raw() / Fx::ONE.raw() - o.x;
                assert_eq!(ob.name, format!("{}_{x}", ob.class));
                match ob.class.as_str() {
                    "spawn" => {
                        let want = ["bat", "rat"][pick_weighted(&mut rng, &[1, 1])];
                        assert_eq!(ob.pick.as_deref(), Some(want));
                        picks[usize::from(want == "rat")] += 1;
                    }
                    "loot" => {
                        assert_eq!(pick_weighted(&mut rng, &[1]), 0);
                        assert_eq!(ob.pick.as_deref(), Some("coin"));
                    }
                    _ => assert_eq!(ob.pick, None),
                }
            }
            assert_eq!(mine[0].class, "spawn", "template object order");
            assert_eq!(mine.last().unwrap().class, "waypoint");
        }
    }
    let total = picks[0] + picks[1];
    assert!(
        total > 300 && picks[0] * 10 >= total * 4 && picks[0] * 10 <= total * 6,
        "{picks:?}"
    );
}
