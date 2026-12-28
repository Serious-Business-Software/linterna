//! Every place of a mesh is drawn once, no error is larger than allowed, and little is drawn of what is far away.

use render_core::clusters3d::{Cluster, ClusterTree, DetailView};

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

fn orthographic(height: f32) -> Matrix {
    let mut m = camera(height);
    (m[2][2], m[2][3], m[3][2], m[3][3]) = (-0.001, 0.0, 0.0, 1.0);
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

/// The place in the picture, in pixels, and the depth.
fn seen(camera: &Matrix, p: [f32; 3]) -> ([f32; 2], f32) {
    let clip = [0, 1, 3].map(|r| (0..3).map(|k| camera[k][r] * p[k]).sum::<f32>() + camera[3][r]);
    ([0, 1].map(|k| clip[k] / clip[2] * SIZE[k] * 0.5), clip[2])
}

fn pick(wall: &Wall, view: &Matrix, model: &Matrix) -> Vec<u32> {
    let mut picked = Vec::new();
    wall.tree
        .pick(&DetailView::new(view, SIZE, 1.0), model, &mut picked);
    picked
}

#[test]
fn every_place_is_drawn_once_with_an_error_below_a_pixel() {
    let wall = wall(256);
    let mut dice = Dice(3);
    let (mut fewest, mut most, mut checked) = (usize::MAX, 0, 0);
    for turn in 0..3000 {
        let away = 2.0f32.powf(dice.within(-2.0, 14.0));
        let height = dice.within(0.3, 2.5);
        let view = if turn % 5 == 0 {
            orthographic(away)
        } else {
            camera(height)
        };
        let at = [dice.within(-300.0, 50.0), dice.within(-2.0, 2.0), -away];
        let scale = dice.within(0.1, 4.0);
        let model = placed(dice.within(-3.0, 3.0), scale, at);
        let picked = pick(&wall, &view, &model);
        assert!(picked.is_sorted());
        (fewest, most) = (fewest.min(picked.len()), most.max(picked.len()));
        let mut spans: Vec<_> = picked.iter().map(|&c| wall.spans[c as usize]).collect();
        spans.sort_by(|a, b| a[0].total_cmp(&b[0]));
        assert_eq!((spans[0][0], spans[spans.len() - 1][1]), (0.0, 256.0));
        assert!(
            spans.windows(2).all(|w| w[0][1] == w[1][0]),
            "turn {turn}: {spans:?}"
        );
        for &c in &picked {
            let Some(g) = wall.clusters[c as usize].made_by else {
                continue;
            };
            let error = wall.errors[g as usize] * scale;
            let [from, to] = wall.spans[c as usize];
            for x in [from, (from + to) / 2.0, to] {
                let p = [0, 1, 2].map(|r| model[0][r] * x + model[1][r] * 0.5 + model[3][r]);
                let (here, depth) = seen(&view, p);
                if depth <= 0.0 || (0..2).any(|k| here[k].abs() > SIZE[k] * 0.5) {
                    continue;
                }
                for way in 0..3 {
                    let mut moved = p;
                    moved[way] += error;
                    let (there, _) = seen(&view, moved);
                    let off = (here[0] - there[0]).hypot(here[1] - there[1]);
                    assert!(
                        off <= 1.02,
                        "turn {turn}: {off} pixels off, error {error} at {p:?}"
                    );
                    checked += 1;
                }
            }
        }
    }
    assert!(fewest <= 4 && most > 100, "{fewest} to {most}");
    assert!(checked > 10_000, "{checked}");
}

#[test]
fn detail_falls_along_a_long_wall() {
    let wall = wall(1024);
    // The camera stands at one end and looks along the wall.
    let picked = pick(&wall, &camera(1.15), &placed(1.57, 1.0, [0.5, -0.5, -1.0]));
    let long = |c: &u32| wall.spans[*c as usize][1] - wall.spans[*c as usize][0];
    let near = picked.iter().filter(|&&c| wall.spans[c as usize][0] < 2.0);
    let far = picked
        .iter()
        .filter(|&&c| wall.spans[c as usize][1] > 512.0);
    let [near, far] = [
        near.map(long).fold(0.0, f32::max),
        far.map(long).fold(f32::MAX, f32::min),
    ];
    assert!(near <= 4.0 && far >= 32.0, "{near} and {far}");
    assert!(picked.len() < 100, "{}", picked.len());
}

#[test]
fn a_place_that_is_not_a_number_gets_the_full_mesh() {
    let wall = wall(64);
    let picked = pick(
        &wall,
        &camera(1.0),
        &placed(0.0, 1.0, [f32::NAN, 0.0, -500.0]),
    );
    assert_eq!(picked, (0..64).collect::<Vec<u32>>());
}

#[test]
fn a_camera_inside_the_mesh_gets_the_full_detail_there() {
    let wall = wall(256);
    let picked = pick(
        &wall,
        &camera(1.0),
        &placed(0.0, 1.0, [-100.5, -0.5, -0.01]),
    );
    assert!(picked.contains(&100));
}

#[test]
fn ranges_hold_what_shows_and_nothing_that_was_not_picked() {
    let wall = wall(256);
    let mut dice = Dice(8);
    for turn in 0..300 {
        let model = placed(
            dice.within(0.0, 1.5),
            1.0,
            [-20.0, 0.0, -dice.within(0.1, 900.0)],
        );
        let picked = pick(&wall, &camera(1.0), &model);
        let [low, high] = [dice.within(-50.0, 250.0), dice.within(0.0, 300.0)];
        // What an earlier mesh left in the list stays as it is.
        let mut ranges = Vec::from([0..6, 6..9]);
        let shows = |b: &render_core::view3d::Box3| b.middle[0] > low && b.middle[0] < high;
        wall.tree.ranges(&picked, shows, &mut ranges);
        assert_eq!(ranges.drain(..2).collect::<Vec<_>>(), [0..6, 6..9]);
        assert!(ranges.windows(2).all(|w| w[0].end <= w[1].start));
        let inside = |c: u32| ranges.iter().any(|r| r.contains(&(c * 6)));
        for c in 0..wall.clusters.len() as u32 {
            let [from, to] = wall.spans[c as usize];
            let shown = picked.contains(&c) && (from + to) / 2.0 > low && (from + to) / 2.0 < high;
            assert!(inside(c) || !shown, "turn {turn}: {c} is missing");
            assert!(
                !inside(c) || picked.contains(&c),
                "turn {turn}: {c} was not picked"
            );
        }
    }
    let mut ranges = Vec::new();
    wall.tree
        .ranges(&(0..256).collect::<Vec<_>>(), |_| true, &mut ranges);
    assert!(ranges.len() == 1 && ranges[0] == (0..256 * 6));
}

#[test]
fn clusters_in_a_wrong_order_are_refused() {
    let make = |errors: &[f32], made_by, used_by, count| {
        let clusters = vec![
            Cluster {
                made_by: None,
                used_by: Some(0),
                first: 0,
                count: 3,
            },
            Cluster {
                made_by,
                used_by,
                first: 3,
                count,
            },
        ];
        ClusterTree::new(errors, clusters, &[0, 1, 2, 0, 1, 2], |v| [v as f32; 3])
    };
    assert!(make(&[0.1], Some(0), None, 3).is_some());
    for (errors, made_by, used_by, count) in [
        (&[0.1][..], Some(0), Some(0), 3),
        (&[0.1], Some(1), None, 3),
        (&[0.1], Some(0), Some(1), 3),
        (&[0.1], Some(0), None, 6),
        (&[0.1], Some(0), None, u32::MAX),
        (&[0.2, 0.1], Some(0), Some(1), 3),
        (&[0.1, 0.2], Some(0), None, 3),
    ] {
        assert!(make(errors, made_by, used_by, count).is_none());
    }
}
