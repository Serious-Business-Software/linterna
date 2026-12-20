use std::collections::BTreeMap;

use serde_json::{Value, json};
use world::rooms::{
    Door, Failure, Placement, Recipe, RoomLink, RoomTemplate, Side, TemplateLayer, TemplateSet,
    build_graph, place_rooms,
};
use world::{TileCoord, TileRect};

use Side::{Bottom, Left, Right, Top};

/// A `w` by `h` room with a solid border, open at each `(side, offset, width, kind)` door.
fn template(
    id: &str,
    tag: &str,
    [w, h]: [u32; 2],
    doors: &[(Side, u32, u32, &str)],
) -> RoomTemplate {
    let mut t = RoomTemplate {
        id: id.into(),
        size: [w, h],
        tags: [tag.to_string()].into(),
        weight: 1 + id.len() as u32 % 3,
        seal_tile: 1,
        tileset: None,
        layers: vec![],
        one_way: Default::default(),
        doors: doors
            .iter()
            .map(|&(side, offset, width, kind)| Door {
                side,
                offset,
                width,
                kind: kind.into(),
            })
            .collect(),
        objects: vec![],
        variant_weights: BTreeMap::new(),
    };
    let mut tiles = vec![0u16; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            if x == 0 || y == 0 || x == w - 1 || y == h - 1 {
                tiles[(y * w + x) as usize] = 1;
            }
        }
    }
    let cells: Vec<[u32; 2]> = t.doors.iter().flat_map(|d| t.door_cells(d)).collect();
    for [x, y] in cells {
        tiles[(y * w + x) as usize] = 0;
    }
    t.layers.push(TemplateLayer {
        name: "solid".into(),
        collision: true,
        variant: None,
        tiles,
    });
    t
}

fn set() -> TemplateSet {
    TemplateSet::new(vec![
        template(
            "start",
            "entrance",
            [8, 6],
            &[(Right, 2, 3, ""), (Bottom, 3, 2, "")],
        ),
        template("end_l", "exit", [6, 6], &[(Left, 2, 3, "")]),
        template("end_t", "exit", [6, 6], &[(Top, 2, 2, "")]),
        template(
            "hall",
            "combat",
            [12, 6],
            &[(Left, 2, 3, ""), (Right, 2, 3, ""), (Top, 4, 2, "")],
        ),
        template(
            "tall",
            "combat",
            [8, 14],
            &[
                (Left, 10, 3, ""),
                (Right, 1, 3, ""),
                (Bottom, 3, 2, ""),
                (Top, 2, 2, ""),
            ],
        ),
        template(
            "wide",
            "combat",
            [16, 8],
            &[
                (Left, 4, 3, ""),
                (Right, 4, 3, ""),
                (Bottom, 6, 2, ""),
                (Top, 9, 2, ""),
            ],
        ),
        template(
            "gate",
            "combat",
            [8, 8],
            &[(Left, 4, 3, "locked"), (Right, 4, 3, "")],
        ),
        template(
            "shop",
            "shop",
            [6, 6],
            &[(Left, 2, 3, ""), (Top, 2, 2, ""), (Bottom, 1, 2, "")],
        ),
    ])
    .unwrap()
}

fn recipe(extra: Value) -> Recipe {
    let mut r = json!({
        "version": 1, "name": "t", "movement": {"mode": "none"},
        "main": [{"tag": "entrance"}, {"tag": "combat", "count": [3, 8]}, {"tag": "exit"}],
        "branches": [{"tag": "shop", "count": [0, 2], "from": ["combat"]}],
    });
    for (k, v) in extra.as_object().unwrap() {
        r[k] = v.clone();
    }
    Recipe::from_json(&r.to_string()).unwrap()
}

fn span(r: TileRect) -> [i64; 4] {
    let [x, y] = [i64::from(r.min.x), i64::from(r.min.y)];
    [x, y, x + i64::from(r.size[0]), y + i64::from(r.size[1])]
}

fn cells(r: TileRect) -> Vec<[i64; 2]> {
    let s = span(r);
    (s[1]..s[3])
        .flat_map(|y| (s[0]..s[2]).map(move |x| [x, y]))
        .collect()
}

/// The level cells of every used door of a placed room.
fn used_door_cells(p: &Placement, set: &TemplateSet) -> Vec<[i64; 2]> {
    let t = &set.templates()[p.template];
    let [ox, oy] = [i64::from(p.rect.min.x), i64::from(p.rect.min.y)];
    t.doors
        .iter()
        .zip(&p.used)
        .filter(|(_, used)| **used)
        .flat_map(|(d, _)| {
            t.door_cells(d)
                .map(move |[x, y]| [ox + i64::from(x), oy + i64::from(y)])
        })
        .collect()
}

fn check_layout(r: &Recipe, s: &TemplateSet, placed: &[Placement], links: &[RoomLink]) {
    for (i, a) in placed.iter().enumerate() {
        for b in &placed[i + 1..] {
            let (p, q) = (span(a.rect), span(b.rect));
            assert!(
                !(p[0] < q[2] && q[0] < p[2] && p[1] < q[3] && q[1] < p[3]),
                "rooms overlap"
            );
        }
        assert_eq!(a.rect.size, s.templates()[a.template].size);
    }
    let bbox = placed.iter().map(|p| span(p.rect)).fold(
        [i64::MAX, i64::MAX, i64::MIN, i64::MIN],
        |b, s| {
            [
                b[0].min(s[0]),
                b[1].min(s[1]),
                b[2].max(s[2]),
                b[3].max(s[3]),
            ]
        },
    );
    assert!(
        bbox[2] - bbox[0] <= i64::from(r.bounds[0]) && bbox[3] - bbox[1] <= i64::from(r.bounds[1])
    );
    assert_eq!(placed[0].rect.min, TileCoord { x: 0, y: 0 });
    let used: usize = placed
        .iter()
        .map(|p| p.used.iter().filter(|u| **u).count())
        .sum();
    assert_eq!(
        used,
        links.len() * 2,
        "each link uses one door on each side"
    );
    for link in links {
        let (parent, child) = (&placed[link.parent as usize], &placed[link.child as usize]);
        let parent_cells = cells(link.cells);
        let out = match link.side {
            Left => [-1, 0],
            Right => [1, 0],
            Top => [0, -1],
            Bottom => [0, 1],
        };
        let child_cells: Vec<[i64; 2]> = parent_cells
            .iter()
            .map(|c| [c[0] + out[0], c[1] + out[1]])
            .collect();
        let pd = used_door_cells(parent, s);
        let cd = used_door_cells(child, s);
        assert!(
            parent_cells.iter().all(|c| pd.contains(c)),
            "link cells are a used parent door"
        );
        assert!(
            child_cells.iter().all(|c| cd.contains(c)),
            "the child's door faces the parent's"
        );
        let pt = &s.templates()[parent.template];
        let door = pt
            .doors
            .iter()
            .find(|d| d.side == link.side && d.width as usize == parent_cells.len())
            .unwrap();
        assert!(door.kind.is_empty(), "only doors of equal kind connect");
    }
    let children: Vec<u32> = links.iter().map(|l| l.child).collect();
    assert!(
        children.windows(2).all(|w| w[0] < w[1]),
        "links are in child order"
    );
}

#[test]
fn placed_rooms_meet_at_matching_doors_without_overlap() {
    let r = recipe(json!({}));
    let s = set();
    let mut ok = 0;
    for seed in 0..300 {
        let g = build_graph(&r, &s, seed).unwrap();
        match place_rooms(&r, &s, &g, seed) {
            Ok((placed, links)) => {
                ok += 1;
                assert_eq!(placed.len(), g.len());
                assert_eq!(links.len(), g.len() - 1);
                for (i, n) in g.iter().enumerate() {
                    assert!(s.templates()[placed[i].template].tags.contains(&n.tag));
                    if let Some(p) = n.parent {
                        assert!(links.iter().any(|l| l.child == i as u32 && l.parent == p));
                    }
                }
                check_layout(&r, &s, &placed, &links);
                assert_eq!(
                    place_rooms(&r, &s, &g, seed).unwrap(),
                    (placed, links),
                    "deterministic"
                );
            }
            Err(Failure::Placement(why)) => assert!(why.contains("fits nowhere"), "{why}"),
            Err(other) => panic!("unexpected {other}"),
        }
    }
    assert!(ok > 150, "{ok} of 300 placed");
}

#[test]
fn bounds_that_are_too_small_are_placement_failures() {
    let r = recipe(
        json!({"bounds": [20, 20], "main": [{"tag": "entrance"}, {"tag": "combat", "count": [6, 6]}, {"tag": "exit"}]}),
    );
    let s = set();
    for seed in 0..20 {
        let g = build_graph(&r, &s, seed).unwrap();
        let failure = place_rooms(&r, &s, &g, seed).unwrap_err();
        assert!(matches!(failure, Failure::Placement(_)), "{failure}");
    }
    let tight = recipe(json!({"bounds": [60, 30]}));
    for seed in 0..100 {
        let g = build_graph(&tight, &s, seed).unwrap();
        if let Ok((placed, links)) = place_rooms(&tight, &s, &g, seed) {
            check_layout(&tight, &s, &placed, &links);
        }
    }
}
