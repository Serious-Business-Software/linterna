//! What is picked when only some clusters are loaded shows every place once, and what is needed comes in a useful order.

use render_core::clusters3d::{Cluster, ClusterTree, DetailView, Need};
use render_core::view3d::Box3;
use std::collections::BTreeMap;

type Matrix = [[f32; 4]; 4];

/// The same numbers in every run.
struct Dice(u64);

impl Dice {
    fn within(&mut self, low: f32, high: f32) -> f32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        low + (high - low) * ((self.0 >> 40) as f32 / 16_777_216.0)
    }
}

/// A wall along x, cut into pieces of 1 unit. Each round joins four neighbours, two further along than the last time, and
/// makes two pieces of them.
struct Wall {
    errors: Vec<f32>,
    clusters: Vec<Cluster>,
    /// The part of the wall that each cluster shows.
    spans: Vec<[f32; 2]>,
    tree: ClusterTree,
}

fn wall(pieces: u32) -> Wall {
    let (mut errors, mut clusters) = (Vec::new(), Vec::<Cluster>::new());
    let mut spans: Vec<[f32; 2]> = Vec::new();
    let add = |clusters: &mut Vec<Cluster>, spans: &mut Vec<[f32; 2]>, made_by, span| {
        clusters.push(Cluster {
            made_by,
            used_by: None,
            first: spans.len() as u32 * 6,
            count: 6,
        });
        spans.push(span);
        spans.len() - 1
    };
    let mut live: Vec<usize> = (0..pieces)
        .map(|i| add(&mut clusters, &mut spans, None, [i as f32, i as f32 + 1.0]))
        .collect();
    for round in 0..14 {
        let (head, rest) = live.split_at(round % 2 * 2);
        let mut next = head.to_vec();
        for four in rest.chunks(4) {
            let [a, b, c, d] = *four else {
                next.extend(four);
                continue;
            };
            let g = errors.len() as u32;
            errors.push(0.001 * (1 << round) as f32);
            for used in [a, b, c, d] {
                clusters[used].used_by = Some(g);
            }
            let (from, to) = (spans[a][0], spans[d][1]);
            let half = (from + to) / 2.0;
            for span in [[from, half], [half, to]] {
                next.push(add(&mut clusters, &mut spans, Some(g), span));
            }
        }
        live = next;
    }
    // Four corners for each piece.
    let corner = |v: u32| {
        let [from, to] = spans[v as usize / 4];
        [
            if v.is_multiple_of(2) { from } else { to },
            (v / 2 % 2) as f32,
            0.0,
        ]
    };
    let quads = 0..spans.len() as u32;
    let indices: Vec<u32> = quads
        .flat_map(|q| [0, 1, 2, 2, 1, 3].map(|v| q * 4 + v))
        .collect();
    let tree = ClusterTree::new(&errors, clusters.clone(), &indices, corner).unwrap();
    Wall {
        errors,
        clusters,
        spans,
        tree,
    }
}

const SIZE: [f32; 2] = [1280.0, 720.0];

/// A camera that looks along -z, with this height of the picture at distance 1.
fn camera(height: f32) -> Matrix {
    let f = 2.0 / height;
    let mut m = [[0.0; 4]; 4];
    (m[0][0], m[1][1]) = (f * SIZE[1] / SIZE[0], f);
    (m[2][2], m[2][3], m[3][2]) = (-1.0, -1.0, -0.1);
    m
}

/// Turned about y, resized and moved.
fn placed(turn: f32, scale: f32, at: [f32; 3]) -> Matrix {
    let (s, c) = (turn.sin() * scale, turn.cos() * scale);
    [
        [c, 0.0, -s, 0.0],
        [0.0, scale, 0.0, 0.0],
        [s, 0.0, c, 0.0],
        [at[0], at[1], at[2], 1.0],
    ]
}

fn view(camera: &Matrix) -> DetailView {
    DetailView::new(camera, SIZE, 1.0)
}

fn pick(wall: &Wall, model: &Matrix, loaded: impl Fn(u32) -> bool) -> Vec<u32> {
    let (mut picked, view) = (Vec::new(), view(&camera(1.0)));
    wall.tree.pick_loaded(&view, model, loaded, &mut picked);
    picked
}

fn wants(wall: &Wall, view: &DetailView, model: &Matrix, seen: [f32; 2]) -> BTreeMap<u32, Need> {
    let mut out = BTreeMap::new();
    let shows = |b: &Box3| b.middle[0] > seen[0] && b.middle[0] < seen[1];
    let once = |g, need| assert!(out.insert(g, need).is_none());
    wall.tree.wants(view, model, shows, once);
    out
}

fn some_place(dice: &mut Dice) -> Matrix {
    placed(
        dice.within(-0.5, 1.5),
        1.0,
        [dice.within(-256.0, 0.0), 0.0, -dice.within(0.1, 300.0)],
    )
}

#[test]
fn every_place_is_drawn_once_whatever_is_loaded() {
    let wall = wall(256);
    let mut dice = Dice(5);
    let mut coarser = 0;
    for turn in 0..2000 {
        let share = dice.within(0.0, 1.0);
        let loaded: Vec<bool> = wall
            .errors
            .iter()
            .map(|_| dice.within(0.0, 1.0) < share)
            .collect();
        let model = some_place(&mut dice);
        let picked = pick(&wall, &model, |g| loaded[g as usize]);
        let mut spans: Vec<_> = picked.iter().map(|&c| wall.spans[c as usize]).collect();
        spans.sort_by(|a, b| a[0].total_cmp(&b[0]));
        assert_eq!((spans[0][0], spans[spans.len() - 1][1]), (0.0, 256.0));
        assert!(spans.windows(2).all(|w| w[0][1] == w[1][0]), "turn {turn}");
        for &c in &picked {
            let own = wall.clusters[c as usize].used_by;
            assert!(own.is_none_or(|g| loaded[g as usize]), "turn {turn}: {c}");
        }
        coarser += usize::from(picked != pick(&wall, &model, |_| true));
    }
    assert!(coarser > 1000, "{coarser}");
}

#[test]
fn with_nothing_loaded_only_the_simplest_is_drawn() {
    let wall = wall(256);
    let near = placed(0.0, 1.0, [-128.0, 0.0, -0.1]);
    let simplest = |c: &u32| wall.clusters[*c as usize].used_by.is_none();
    let all = 0..wall.clusters.len() as u32;
    assert_eq!(
        pick(&wall, &near, |_| false),
        all.filter(simplest).collect::<Vec<_>>()
    );
}

#[test]
fn what_is_wanted_is_what_the_best_picture_needs_in_an_order_that_can_be_loaded() {
    let wall = wall(256);
    let mut dice = Dice(11);
    for turn in 0..500 {
        let model = some_place(&mut dice);
        let best = pick(&wall, &model, |_| true);
        let wants = wants(&wall, &view(&camera(1.0)), &model, [40.0, 90.0]);
        assert_eq!(pick(&wall, &model, |g| wants.contains_key(&g)), best);
        // Nothing is wanted that the picture does without.
        for &g in wants.keys() {
            let picked = pick(&wall, &model, |other| other != g);
            assert!(picked != best, "turn {turn}: {g}");
        }
        for c in &wall.clusters {
            if let (Some(maker), Some(user)) = (c.made_by, c.used_by)
                && let Some(need) = wants.get(&maker)
            {
                assert!(wants[&user] >= *need, "turn {turn}: {user} before {maker}");
            }
        }
    }
}

#[test]
fn what_is_in_view_and_what_looks_worst_is_needed_most() {
    let wall = wall(256);
    let side = placed(0.0, 1.0, [-10.0, 0.0, -1.0]);
    let wants = wants(&wall, &view(&camera(0.002)), &side, [100.0, 256.0]);
    let of = |piece: usize| wants[&wall.clusters[piece].used_by.unwrap()];
    // Out of view, but near, and in view, but far.
    assert!(!of(10).seen && of(110).seen && of(110) > of(10));
    assert!(of(110).error > of(130).error && of(110) > of(130));
    assert!(wants.values().all(|n| n.error > 1.0));
}

#[test]
fn a_place_that_is_not_a_number_needs_everything_without_end() {
    let wall = wall(64);
    let nowhere = placed(0.0, 1.0, [f32::NAN, 0.0, -500.0]);
    let wants = wants(&wall, &view(&camera(1.0)), &nowhere, [0.0, 64.0]);
    assert_eq!(wants.len(), wall.errors.len());
    assert!(wants.values().all(|n| n.error == f64::INFINITY));
}

#[test]
fn a_tree_can_be_made_from_boxes_and_says_where_it_is() {
    let wall = wall(16);
    let boxes = |some: &[[f32; 2]]| -> Vec<Box3> {
        let corners = |s: &[f32; 2]| Box3::around([[s[0], 0.0, 0.0], [s[1], 1.0, 0.0]]);
        some.iter().filter_map(corners).collect()
    };
    let tree = |boxes| ClusterTree::with_boxes(&wall.errors, wall.clusters.clone(), boxes);
    let same = tree(boxes(&wall.spans)).unwrap();
    let model = placed(0.0, 1.0, [-8.0, 0.0, -40.0]);
    let (mut a, mut b) = (Vec::new(), Vec::new());
    same.pick(&view(&camera(1.0)), &model, &mut a);
    wall.tree.pick(&view(&camera(1.0)), &model, &mut b);
    assert_eq!(a, b);
    assert_eq!(same.around(), Box3::around([[0.0; 3], [16.0, 1.0, 0.0]]));
    assert!(tree(boxes(&wall.spans[1..])).is_none());
}
