//! Parallax layers place a background at a fixed fraction of the camera's movement and
//! repeat it so a view is covered without gaps.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::Camera;
use game::Parallax;

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn camera(center: WorldPos) -> Camera {
    let mut camera = Camera::new(center, Fx::from_int(9));
    camera.set_viewport([320, 180]);
    camera
}

fn origin(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

/// A single, untiled layer position in world units.
fn one(camera: &Camera, factor: i32, at: Vec2Fx) -> Vec2Fx {
    let layer = Parallax::new(Fx(factor), at);
    let list = layer.positions(camera, origin(8, 8));
    assert_eq!(list.len(), 1);
    pos(0, 0).delta_to(list[0])
}

#[test]
fn factor_zero_fixes_the_layer_to_the_camera() {
    assert_eq!(
        one(&camera(pos(10, -4)), 0, origin(100, 20)),
        origin(10, -4)
    );
    let moved = camera(pos(-30, 12));
    assert_eq!(one(&moved, 0, origin(100, 20)), origin(-30, 12));
}

#[test]
fn factor_half_moves_at_half_the_camera_speed() {
    assert_eq!(
        one(&camera(pos(10, -4)), 32_768, origin(0, 0)),
        origin(5, -2)
    );
    assert_eq!(
        one(&camera(pos(-20, 8)), 32_768, origin(40, 0)),
        origin(10, 4)
    );
}

#[test]
fn factor_one_is_world_fixed() {
    let cam = camera(pos(10, -4));
    assert_eq!(one(&cam, 65_536, origin(100, 20)), origin(100, 20));
    let moved = camera(pos(-30, 12));
    assert_eq!(one(&moved, 65_536, origin(100, 20)), origin(100, 20));
}

/// The visible half extents of a 320x180 view at half height 9: 16 by 9 units.
fn extents() -> Vec2Fx {
    origin(16, 9)
}

fn tiled(camera: &Camera, size: Vec2Fx) -> Vec<Vec2Fx> {
    let layer = Parallax::new(Fx::ONE, Vec2Fx::ZERO).tiled([true, true]);
    layer
        .positions(camera, size)
        .into_iter()
        .map(|p| pos(0, 0).delta_to(p))
        .collect()
}

/// Whether the tiles on `axis` overlap or touch from one end to the other.
fn covered(axis: usize, tiles: &[Vec2Fx], half: Fx) -> bool {
    let get = |v: &Vec2Fx| if axis == 0 { v.x } else { v.y };
    let mut edges: Vec<(Fx, Fx)> = tiles
        .iter()
        .map(|t| (get(t).sub(half), get(t).add(half)))
        .collect();
    edges.sort();
    edges.windows(2).all(|w| w[1].0 <= w[0].1)
}

#[test]
fn a_tile_the_size_of_the_view_covers_it_exactly_with_one_copy() {
    let full = origin(32, 18);
    assert_eq!(tiled(&camera(pos(0, 0)), full), vec![origin(0, 0)]);
}

#[test]
fn tiling_repeats_without_gaps_and_reaches_both_view_edges() {
    let camera = camera(pos(3, -2));
    let size = origin(8, 4);
    let tiles = tiled(&camera, size);
    assert!(tiles.len() > 1);
    let half = origin(4, 2);
    assert!(covered(0, &tiles, half.x));
    assert!(covered(1, &tiles, half.y));
    let view = extents();
    let min_x = tiles.iter().map(|t| t.x).min().unwrap();
    let max_x = tiles.iter().map(|t| t.x).max().unwrap();
    let min_y = tiles.iter().map(|t| t.y).min().unwrap();
    let max_y = tiles.iter().map(|t| t.y).max().unwrap();
    assert!(min_x.sub(half.x) <= Fx::ZERO.sub(view.x));
    assert!(max_x.add(half.x) >= view.x);
    assert!(min_y.sub(half.y) <= Fx::ZERO.sub(view.y));
    assert!(max_y.add(half.y) >= view.y);
}

#[test]
fn a_tiled_layer_keeps_the_same_step_between_copies() {
    let camera = camera(pos(5, 1));
    let size = origin(4, 3);
    let tiles = tiled(&camera, size);
    let mut xs: Vec<Fx> = tiles.iter().map(|t| t.x).collect();
    xs.sort();
    xs.dedup();
    assert!(xs.windows(2).all(|w| w[1].sub(w[0]) == size.x));
    let mut ys: Vec<Fx> = tiles.iter().map(|t| t.y).collect();
    ys.sort();
    ys.dedup();
    assert!(ys.windows(2).all(|w| w[1].sub(w[0]) == size.y));
}
