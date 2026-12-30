//! What an edit would change, before it is made: as much as the edit then reports, and exactly on the ground.

use field3d::{CellSize3, Field3, FieldDef3, FieldEdit3, FieldError3, FieldPreview3, Shape3};
use fixed::{Fx, Vec3Fx, WorldPos3};

fn m(v: i32) -> Fx {
    Fx::from_int(v)
}

fn v(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(m(x), m(y), m(z))
}

/// Soil up to a height of 1/8, with a hill on it.
fn field() -> Field3 {
    let hill = Shape3::ball(m(4)).at(v(3, -1, 2));
    Field3::new(FieldDef3 {
        cell: CellSize3::Quarter,
        samples: [96, 48, 96],
        origin: WorldPos3::from_units(m(-12), m(-6), m(-12)),
        base: Shape3::ground(Fx::ratio(1, 8)).union(hill, m(1)),
        edited_chunks: 500,
    })
    .unwrap()
}

/// How much the surface encloses. It is only right when the surface is closed and faces outward.
fn volume(preview: &FieldPreview3) -> f64 {
    let place = |i: u32| {
        let p = preview.points[i as usize];
        [p.x, p.y, p.z].map(|c| f64::from(c.0) / 65536.0)
    };
    let each = preview.triangles.iter().map(|t| {
        let [a, b, c] = t.map(place);
        let cross = [
            b[1] * c[2] - b[2] * c[1],
            b[2] * c[0] - b[0] * c[2],
            b[0] * c[1] - b[1] * c[0],
        ];
        (0..3).map(|k| a[k] * cross[k]).sum::<f64>() / 6.0
    });
    each.sum()
}

fn brushes() -> [Shape3; 4] {
    let (half, eighth) = (Fx::ratio(1, 2), Fx::ratio(1, 8));
    [
        Shape3::ball(m(2)).at(v(0, 1, 0)),
        Shape3::capsule(v(-4, 3, 3), v(5, 1, 2), Fx::ratio(5, 4)),
        Shape3::block(v(2, 1, 1), half).at(Vec3Fx::splat(eighth).add_sat(v(4, 0, 4))),
        // Across the corner of eight chunks.
        Shape3::ball(m(3)).at(v(-4, 0, -4)),
    ]
}

#[test]
fn a_preview_holds_as_much_as_the_edit_then_moves() {
    for shape in brushes() {
        for edit in [FieldEdit3::carve, FieldEdit3::fill, FieldEdit3::paint] {
            let mut ground = field();
            let edit = edit(shape.clone().made_of(7));
            let (before, preview) = (ground.hash(), ground.preview(&edit).unwrap());
            assert_eq!(ground.hash(), before);
            let done = ground.edit(&edit).unwrap();
            // An edit can also repaint, and paint repaints alone.
            let cubic = |v: Fx| f64::from(v.0) / 65536.0;
            let [taken, added] = [cubic(done.taken(0)), cubic(done.added(7))];
            let moved = if taken == added {
                added
            } else {
                (added - taken).abs()
            };
            let held = volume(&preview);
            assert!(
                (held - moved).abs() < 0.1 * moved + 0.2,
                "{edit:?}: {held} for {moved}"
            );
        }
    }
}

#[test]
fn a_preview_lies_on_the_ground_as_it_is_or_as_it_would_be() {
    let mut seen = [0; 4];
    for shape in brushes() {
        for edit in [FieldEdit3::carve(shape.clone()), FieldEdit3::fill(shape)] {
            let (was, mut now) = (field(), field());
            now.edit(&edit).unwrap();
            let preview = was.preview(&edit).unwrap();
            let on = |ground: &Field3, p: &Vec3Fx| ground.distance(*p).abs() < Fx::ratio(1, 50);
            let count = |ground| preview.points.iter().filter(|p| on(ground, p)).count();
            let either = preview
                .points
                .iter()
                .filter(|p| on(&was, p) || on(&now, p))
                .count();
            let here = [count(&was), count(&now), either, preview.points.len()];
            seen = [0, 1, 2, 3].map(|i| seen[i] + here[i]);
        }
    }
    assert!(seen[0] > 500 && seen[1] > 500, "{seen:?}");
    // The rest are along the rim, where the two meet in one cell.
    assert!(seen[2] * 10 > seen[3] * 9, "{seen:?}");
}

#[test]
fn what_would_change_nothing_shows_nothing() {
    let ground = field();
    let empty = FieldPreview3::default();
    let (above, below) = (
        Shape3::ball(m(1)).at(v(-6, 4, -6)),
        Shape3::ball(m(1)).at(v(3, -3, 2)),
    );
    assert_eq!(
        ground.preview(&FieldEdit3::carve(above.clone())),
        Ok(empty.clone())
    );
    assert_eq!(ground.preview(&FieldEdit3::paint(above)), Ok(empty.clone()));
    assert_eq!(ground.preview(&FieldEdit3::fill(below)), Ok(empty.clone()));
    let mut dug = field();
    let hole = FieldEdit3::carve(Shape3::ball(m(2)).at(v(0, 0, 0)));
    dug.edit(&hole).unwrap();
    assert_eq!(dug.preview(&hole), Ok(empty.clone()));
    let paint = FieldEdit3::paint(Shape3::ball(m(2)).at(v(5, 1, 5)).made_of(7));
    assert_ne!(dug.preview(&paint), Ok(empty.clone()));
    dug.edit(&paint).unwrap();
    assert_eq!(dug.preview(&paint), Ok(empty));
}

#[test]
fn a_bad_brush_is_refused_as_the_edit_refuses_it() {
    let mut ground = field();
    let many = (0..20).fold(Shape3::ball(m(1)), |s, i| {
        s.union(Shape3::ball(m(1)).at(v(i, 0, 0)), m(0))
    });
    let huge = Shape3::ball(m(12));
    let soft = FieldEdit3::carve(Shape3::ball(m(1))).blended(m(3));
    for edit in [FieldEdit3::carve(many), FieldEdit3::fill(huge), soft] {
        let error = ground.preview(&edit).unwrap_err();
        assert_eq!(ground.edit(&edit).unwrap_err(), error);
        assert_ne!(error, FieldError3::Full);
    }
}
