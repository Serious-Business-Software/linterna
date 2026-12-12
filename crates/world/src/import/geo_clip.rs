//! Clipping of imported areas larger than one shape (shapes and maps contract, fixed rule 9): an
//! area is cut into cells `MAX_SHAPE_EXTENT` across from its own minimum corner, column strips
//! first and then rows, with `geom::subtract_convex` and `geom::repair_with_report`, so abutting
//! pieces share exactly reversed seam edges and stitch (rule 15).

use fixed::{Fx, Vec2Fx};
use geom::{GeomError, Polygon, repair_with_report, ring_area2, subtract_convex};

use crate::shapes::MAX_SHAPE_EXTENT;

type Raw = [i64; 2];

/// The widest span, relative to the area's minimum corner, that `Vec2Fx` holds with a one raw
/// unit margin for the strips: 32,767 units.
const MAX_CLIP_SPAN: i64 = 32_767 << 16;

/// The pieces of one clipped area in raw world units (outer, holes), and how many rings repair
/// dropped along the way.
pub(crate) struct Clipped {
    pub pieces: Vec<(Vec<Raw>, Vec<Vec<Raw>>)>,
    pub dropped: u32,
}

fn coord(p: &Vec2Fx, axis: usize) -> i64 {
    i64::from(if axis == 0 { p.x } else { p.y }.raw())
}

fn invalid(_: GeomError) -> &'static str {
    "invalid_geometry"
}

/// Splits an area over `MAX_SHAPE_EXTENT` into pieces that each fit one shape. An area spanning
/// more than `MAX_CLIP_SPAN` is `oversized`; one that is not a valid polygon (simple rings, holes
/// strictly inside, nothing touching) is `invalid_geometry`.
pub(crate) fn clip_area(outer: &[Raw], holes: &[Vec<Raw>]) -> Result<Clipped, &'static str> {
    let all = || outer.iter().chain(holes.iter().flatten());
    let min = [0, 1].map(|axis| all().map(|p| p[axis]).min().unwrap_or(0));
    let max = [0, 1].map(|axis| all().map(|p| p[axis]).max().unwrap_or(0));
    let span = [0, 1].map(|axis| max[axis] - min[axis]);
    if span.iter().any(|&s| s > MAX_CLIP_SPAN) {
        return Err("oversized");
    }
    let local = |ring: &[Raw], ccw: bool| {
        let at = |p: &Raw| Vec2Fx::new(Fx((p[0] - min[0]) as i32), Fx((p[1] - min[1]) as i32));
        let mut ring: Vec<Vec2Fx> = ring.iter().map(at).collect();
        if (ring_area2(&ring) > 0) != ccw {
            ring.reverse();
        }
        ring
    };
    let rings: Vec<Vec<Vec2Fx>> = std::iter::once(local(outer, true))
        .chain(holes.iter().map(|h| local(h, false)))
        .collect();
    let points: usize = rings.iter().map(Vec::len).sum();
    // Repair leaves a valid polygon unchanged; anything it would split, drop or move is invalid.
    let (whole, report) = repair_with_report(rings, 0).map_err(invalid)?;
    let kept: usize = whole
        .iter()
        .map(|p| p.outer.len() + p.holes.iter().map(Vec::len).sum::<usize>())
        .sum();
    if whole.len() != 1 || report.dropped_rings != 0 || kept != points {
        return Err("invalid_geometry");
    }
    let mut dropped = 0;
    let mut pieces = Vec::new();
    for column in keep_cells(whole, 0, span, &mut dropped)? {
        for piece in keep_cells(vec![column], 1, span, &mut dropped)? {
            let back = |ring: Vec<Vec2Fx>| -> Vec<Raw> {
                let raw = |p: Vec2Fx| [0, 1].map(|axis| coord(&p, axis) + min[axis]);
                ring.into_iter().map(raw).collect()
            };
            pieces.push((
                back(piece.outer),
                piece.holes.into_iter().map(back).collect(),
            ));
        }
    }
    Ok(Clipped { pieces, dropped })
}

/// Every polygon cut into the cells `MAX_SHAPE_EXTENT` wide along `axis`, in ascending cell order.
fn keep_cells(
    polygons: Vec<Polygon>,
    axis: usize,
    span: [i64; 2],
    dropped: &mut u32,
) -> Result<Vec<Polygon>, &'static str> {
    let extent = i64::from(MAX_SHAPE_EXTENT.raw());
    let mut out = Vec::new();
    for polygon in polygons {
        let mut low = 0;
        while low < span[axis] {
            let high = (low + extent).min(span[axis]);
            let mut cell = vec![polygon.clone()];
            if low > 0 {
                cell = remove(cell, axis, [-1, low], span, dropped)?;
            }
            if high < span[axis] {
                cell = remove(cell, axis, [high, span[axis] + 1], span, dropped)?;
            }
            out.extend(cell);
            low = high;
        }
    }
    Ok(out)
}

/// Every polygon minus the strip `range` along `axis` (the whole span, plus one raw unit, across).
fn remove(
    polygons: Vec<Polygon>,
    axis: usize,
    range: [i64; 2],
    span: [i64; 2],
    dropped: &mut u32,
) -> Result<Vec<Polygon>, &'static str> {
    let other = [-1, span[1 - axis] + 1];
    let corner = |a: i64, b: i64| {
        let (x, y) = if axis == 0 { (a, b) } else { (b, a) };
        Vec2Fx::new(Fx(x as i32), Fx(y as i32))
    };
    let mut strip = vec![
        corner(range[0], other[0]),
        corner(range[1], other[0]),
        corner(range[1], other[1]),
        corner(range[0], other[1]),
    ];
    if axis == 1 {
        strip.reverse();
    }
    let mut out = Vec::new();
    for polygon in polygons {
        let along = polygon.outer.iter().map(|p| coord(p, axis));
        let (lo, hi) = along.fold((i64::MAX, i64::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)));
        if hi <= range[0] || lo >= range[1] {
            out.push(polygon);
        } else if lo < range[0] || hi > range[1] {
            let rings = subtract_convex(&polygon, &strip).map_err(invalid)?;
            let (kept, report) = repair_with_report(rings, 0).map_err(invalid)?;
            *dropped += report.dropped_rings;
            out.extend(kept);
        }
    }
    Ok(out)
}
