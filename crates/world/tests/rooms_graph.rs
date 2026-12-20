use std::collections::BTreeMap;

use fixed::{Fx, Rng};
use serde_json::{Value, json};
use world::import::PropertyMap;
use world::rooms::{
    Door, Failure, GraphNode, ObjectKind, Recipe, RoomError, RoomTemplate, Side, TemplateLayer,
    TemplateObject, TemplateSet, build_graph, draw_range, pick_weighted,
};

/// An 8 by 8 room with a solid border, open at each door (3 wide, offset 2).
fn template(id: &str, tags: &[&str], sides: &[Side]) -> RoomTemplate {
    let doors: Vec<Door> = sides
        .iter()
        .map(|&side| Door {
            side,
            offset: 2,
            width: 3,
            kind: String::new(),
        })
        .collect();
    let mut t = RoomTemplate {
        id: id.into(),
        size: [8, 8],
        tags: tags.iter().map(|s| s.to_string()).collect(),
        weight: 1,
        seal_tile: 1,
        tileset: None,
        layers: vec![],
        one_way: Default::default(),
        doors,
        objects: vec![],
        variant_weights: BTreeMap::new(),
    };
    let mut tiles = vec![0u16; 64];
    for i in 0..8 {
        for cell in [[i, 0], [i, 7], [0, i], [7, i]] {
            tiles[(cell[1] * 8 + cell[0]) as usize] = 1;
        }
    }
    let cells: Vec<[u32; 2]> = t.doors.iter().flat_map(|d| t.door_cells(d)).collect();
    for [x, y] in cells {
        tiles[(y * 8 + x) as usize] = 0;
    }
    t.layers.push(TemplateLayer {
        name: "solid".into(),
        collision: true,
        variant: None,
        tiles,
    });
    t
}

use Side::{Bottom, Left, Right, Top};

fn set(extra: Vec<RoomTemplate>) -> TemplateSet {
    let mut all = vec![
        template("entrance", &["entrance"], &[Right]),
        template("exit", &["exit"], &[Left]),
        template("hall", &["combat"], &[Left, Right]),
        template("cross", &["combat"], &[Left, Right, Bottom, Top]),
        template("corridor", &["corridor"], &[Left, Right]),
        template("shop", &["shop"], &[Top]),
        template("vault", &["treasure"], &[Left]),
    ];
    all.extend(extra);
    TemplateSet::new(all).unwrap()
}

fn recipe(extra: Value) -> Recipe {
    let mut r = json!({
        "version": 1, "name": "t", "movement": {"mode": "none"},
        "main": [{"tag": "entrance"}, {"tag": "combat", "count": [2, 4]}, {"tag": "exit"}],
    });
    for (k, v) in extra.as_object().unwrap() {
        r[k] = v.clone();
    }
    Recipe::from_json(&r.to_string()).unwrap()
}

fn tags(nodes: &[GraphNode]) -> Vec<&str> {
    nodes.iter().map(|n| n.tag.as_str()).collect()
}

#[test]
fn the_main_path_is_a_chain_in_creation_order() {
    let r = recipe(json!({}));
    let s = set(vec![]);
    let mut seen = [0u32; 5];
    for seed in 0..200 {
        let g = build_graph(&r, &s, seed).unwrap();
        assert_eq!(
            g,
            build_graph(&r, &s, seed).unwrap(),
            "same sub-seed, same graph"
        );
        let combat = g.len() - 2;
        assert!((2..=4).contains(&combat));
        seen[combat] += 1;
        assert_eq!(g[0].tag, "entrance");
        assert_eq!(g[0].parent, None);
        assert_eq!(g.last().unwrap().tag, "exit");
        for (i, n) in g.iter().enumerate().skip(1) {
            assert_eq!(n.parent, Some(i as u32 - 1));
            assert_eq!(n.depth, i as u32);
            assert!(n.required && n.main_path);
        }
    }
    assert!(seen[2] > 0 && seen[3] > 0 && seen[4] > 0, "{seen:?}");
}

#[test]
fn the_main_path_follows_the_documented_draws() {
    let r = recipe(json!({}));
    let g = build_graph(&r, &set(vec![]), 77).unwrap();
    let mut rng = Rng::with_stream(77, 1);
    assert_eq!(draw_range(&mut rng, [1, 1]), 1);
    let combat = draw_range(&mut rng, [2, 4]);
    assert_eq!(g.len() as u32, combat + 2);
}

#[test]
fn corridors_sit_only_on_main_edges() {
    let always = recipe(json!({"corridors": {"tag": "corridor", "chance": [1, 1], "max_run": 2}}));
    for seed in 0..50 {
        let g = build_graph(&always, &set(vec![]), seed).unwrap();
        let main: Vec<usize> = (0..g.len()).filter(|&i| g[i].tag != "corridor").collect();
        for pair in main.windows(2) {
            let mut at = g[pair[1]].parent.unwrap() as usize;
            let mut run = 0;
            while g[at].tag == "corridor" {
                assert!(g[at].main_path && g[at].required);
                run += 1;
                at = g[at].parent.unwrap() as usize;
            }
            assert!(
                (1..=2).contains(&run),
                "every main edge gets 1 to 2 corridors"
            );
            assert_eq!(at, pair[0]);
        }
        let exit = g.iter().position(|n| n.tag == "exit").unwrap();
        assert_eq!(g[exit].depth as usize, g.len() - 1);
    }
    let never = recipe(json!({"corridors": {"tag": "corridor", "chance": [0, 1]}}));
    let g = build_graph(&never, &set(vec![]), 3).unwrap();
    assert!(!tags(&g).contains(&"corridor"));
}

#[test]
fn branches_hang_off_from_tags_with_spare_doors() {
    let r = recipe(json!({"branches": [
        {"tag": "treasure", "count": [2, 2], "from": ["combat"], "depth": [3, 3], "filler": "corridor", "required": false}
    ]}));
    for seed in 0..100 {
        let g = build_graph(&r, &set(vec![]), seed).unwrap();
        let mut children = vec![0u32; g.len()];
        for n in &g {
            if let Some(p) = n.parent {
                children[p as usize] += 1;
            }
        }
        let ends: Vec<usize> = (0..g.len()).filter(|&i| g[i].tag == "treasure").collect();
        assert_eq!(ends.len(), 2);
        for end in ends {
            let f2 = g[end].parent.unwrap() as usize;
            let f1 = g[f2].parent.unwrap() as usize;
            let root = g[f1].parent.unwrap() as usize;
            assert_eq!(tags(&g[f1..=f1]), ["corridor"]);
            assert_eq!(g[f2].tag, "corridor");
            assert_eq!(g[root].tag, "combat");
            assert_eq!(
                (f1 + 1, f2 + 1),
                (f2, end),
                "a branch is a chain in creation order"
            );
            for i in [f1, f2, end] {
                assert!(!g[i].required && !g[i].main_path);
                assert_eq!(g[i].depth, g[g[i].parent.unwrap() as usize].depth + 1);
            }
            // The hall has only its two main doors, so a branch can only hang off the cross.
            assert!(
                children[root] <= 3,
                "a combat room has at most 4 doors, one to its parent"
            );
        }
    }
}

#[test]
fn a_branch_with_nowhere_to_attach_and_a_require_miss_are_graph_failures() {
    let r = recipe(json!({"branches": [{"tag": "shop", "count": [1, 1], "from": ["exit"]}]}));
    let failure = build_graph(&r, &set(vec![]), 1).unwrap_err();
    assert!(
        matches!(&failure, Failure::Graph(why) if why.contains("branch 0")),
        "{failure}"
    );
    let r = recipe(json!({"require": [{"tag": "combat", "count": [5, 9]}]}));
    let failure = build_graph(&r, &set(vec![]), 1).unwrap_err();
    assert!(
        matches!(&failure, Failure::Graph(why) if why.contains("\"combat\"")),
        "{failure}"
    );
}

#[test]
fn templates_are_checked_against_the_recipe() {
    let r = recipe(json!({"require_tags": ["ice"]}));
    let refused = r.check_templates(&set(vec![])).unwrap_err();
    assert!(
        matches!(refused, RoomError::Recipe { message, .. } if message.contains("no usable template has the tag \"combat\""))
    );
    assert!(recipe(json!({})).check_templates(&set(vec![])).is_ok());
    let mut haunted = template("haunted", &["combat"], &[Left, Right]);
    haunted.objects.push(TemplateObject {
        kind: ObjectKind::Spawn,
        class: "spawn".into(),
        name: "ghost".into(),
        x: Fx::ONE,
        y: Fx::ONE,
        width: Fx::ZERO,
        height: Fx::ZERO,
        table: Some("ghosts".into()),
        variant: None,
        properties: PropertyMap::new(),
    });
    let refused = recipe(json!({}))
        .check_templates(&set(vec![haunted.clone()]))
        .unwrap_err();
    assert!(
        matches!(refused, RoomError::Recipe { field, message } if field == "tables" && message.contains("ghosts"))
    );
    let with_table = recipe(json!({"tables": {"ghosts": [{"value": "boo", "weight": 1}]}}));
    assert!(with_table.check_templates(&set(vec![haunted])).is_ok());
    let usable: Vec<_> = recipe(json!({}))
        .usable(&set(vec![]), "combat")
        .map(|t| t.id.clone())
        .collect();
    assert_eq!(usable, ["cross", "hall"]);
}

#[test]
fn weighted_picks_scan_running_totals() {
    let mut a = Rng::new(5);
    let mut b = Rng::new(5);
    for _ in 0..500 {
        let r = b.below(10);
        let want = if r < 1 {
            0
        } else if r < 4 {
            1
        } else {
            2
        };
        assert_eq!(pick_weighted(&mut a, &[1, 3, 6]), want);
    }
    let mut rng = Rng::new(9);
    let counts = (0..1000).fold([0; 2], |mut c, _| {
        c[pick_weighted(&mut rng, &[1, 1])] += 1;
        c
    });
    assert!((400..=600).contains(&counts[0]), "{counts:?}");
    let mut rng = Rng::new(1);
    assert!((0..100).all(|_| (2..=4).contains(&draw_range(&mut rng, [2, 4]))));
    assert_eq!(draw_range(&mut rng, [3, 3]), 3);
}
