//! Digging, filling and painting: an edited field is the formula with the edits in it.

use field3d::{CellSize3, Field3, FieldDef3, FieldEdit3, FieldError3, Shape3};
use fixed::{Fx, Rng, Vec3Fx, WorldPos3};

fn m(v: i32) -> Fx {
    Fx::from_int(v)
}

fn v(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(m(x), m(y), m(z))
}

const SAMPLES: [i32; 3] = [64, 32, 48];

fn field(base: Shape3, edited_chunks: u32) -> Field3 {
    Field3::new(FieldDef3 {
        cell: CellSize3::Quarter,
        samples: SAMPLES.map(|n| n as u32),
        origin: WorldPos3::from_units(m(-8), m(-4), m(-6)),
        base,
        edited_chunks,
    })
    .unwrap()
}

fn soil() -> Shape3 {
    let hill = Shape3::ball(m(5)).at(v(2, -3, 0)).made_of(2);
    Shape3::ground(Fx::ZERO).made_of(1).union(hill, m(1))
}

fn all_samples() -> impl Iterator<Item = [i32; 3]> {
    let [nx, ny, nz] = SAMPLES;
    (0..nz).flat_map(move |z| (0..ny).flat_map(move |y| (0..nx).map(move |x| [x, y, z])))
}

fn at_the_end(at: [i32; 3]) -> bool {
    (0..3).any(|i| at[i] == 0 || at[i] == SAMPLES[i] - 1)
}

#[test]
fn an_edited_field_is_the_combined_formula() {
    let mut r = Rng::new(4);
    let (mut shape, mut dug) = (soil(), field(soil(), 500));
    let point = |r: &mut Rng| {
        Vec3Fx::new(
            Fx(r.range(-8 << 16, 8 << 16)),
            Fx(r.range(-4 << 16, 3 << 16)),
            Fx(r.range(-6 << 16, 6 << 16)),
        )
    };
    for i in 0..24 {
        let (a, b, size) = (point(&mut r), point(&mut r), Fx(r.range(1 << 14, 3 << 15)));
        let part = match i % 3 {
            0 => Shape3::ball(size).at(a),
            1 => Shape3::capsule(a, b, Fx(size.0 / 2)),
            _ => Shape3::block(Vec3Fx::new(size, size, Fx::ONE), Fx(size.0 / 4)).at(a),
        };
        let part = part.made_of(3 + i as u8 % 3);
        if i % 4 == 1 {
            shape = shape.union(part.clone(), Fx::ZERO);
            dug.edit(&FieldEdit3::fill(part)).unwrap();
        } else {
            shape = shape.subtract(part.clone(), Fx::ZERO);
            dug.edit(&FieldEdit3::carve(part)).unwrap();
        }
    }
    let want = field(shape, 500);
    for at in all_samples().filter(|at| !at_the_end(*at)) {
        let (got, want) = (dug.sample(at).unwrap(), want.sample(at).unwrap());
        assert_eq!(got.0, want.0, "{at:?}");
        // Far inside, a stored distance no longer tells which part was nearer.
        assert!(
            want.0 == -127 || got.1 == want.1,
            "{at:?}: {got:?} {want:?}"
        );
    }
}

#[test]
fn a_blended_edit_is_the_blended_formula_at_the_surface() {
    let blend = Fx::ratio(3, 8);
    let hole = Shape3::ball(m(2)).at(v(1, 1, 1));
    let mut dug = field(soil(), 500);
    dug.edit(&FieldEdit3::carve(hole.clone()).blended(blend))
        .unwrap();
    let want = field(soil().subtract(hole, blend), 500);
    for at in all_samples().filter(|at| !at_the_end(*at)) {
        let (got, want) = (dug.sample(at).unwrap().0, want.sample(at).unwrap().0);
        assert!(
            (got - want).abs() <= 1 || got.abs().min(want.abs()) > 32,
            "{at:?}: {got} {want}"
        );
    }
    let wide = FieldEdit3::carve(Shape3::ball(m(1))).blended(Fx(blend.0 + 1));
    assert_eq!(dug.edit(&wide), Err(FieldError3::Blend));
}

#[test]
fn the_same_edit_twice_changes_nothing_more() {
    let mut dug = field(soil(), 500);
    for edit in [
        FieldEdit3::carve(Shape3::capsule(v(-3, 0, 0), v(3, 1, 2), m(1))),
        FieldEdit3::fill(Shape3::ball(m(1)).at(v(-2, 1, 0)).made_of(9)),
        FieldEdit3::paint(Shape3::ball(m(2)).at(v(3, 0, 0)).made_of(8)),
    ] {
        assert!(dug.edit(&edit).unwrap().chunks > 0);
        let once = dug.clone();
        let again = dug.edit(&edit).unwrap();
        assert_eq!(again.chunks, 0);
        assert_eq!(dug, once);
    }
}

#[test]
fn a_clone_does_not_feel_later_edits() {
    let mut dug = field(soil(), 500);
    dug.edit(&FieldEdit3::carve(Shape3::ball(m(1)))).unwrap();
    let before = dug.clone();
    let numbers: Vec<_> = all_samples().map(|at| before.sample(at)).collect();
    dug.edit(&FieldEdit3::carve(Shape3::ball(m(2)))).unwrap();
    assert_ne!(dug, before);
    assert!(all_samples().map(|at| before.sample(at)).eq(numbers));
}

#[test]
fn filling_deep_ground_changes_nothing_there() {
    let mut dug = field(Shape3::ground(m(3)).made_of(1), 500);
    dug.edit(&FieldEdit3::carve(Shape3::ball(m(1)).at(v(0, 2, 0))))
        .unwrap();
    let before = dug.clone();
    dug.edit(&FieldEdit3::fill(
        Shape3::ball(m(1)).at(v(0, -1, 0)).made_of(7),
    ))
    .unwrap();
    assert_eq!(dug, before);
}

#[test]
fn painting_moves_no_surface_and_painting_back_is_no_edit() {
    let mut dug = field(Shape3::ground(m(1)).made_of(1), 500);
    let ball = Shape3::ball(m(2));
    let before = dug.clone();
    dug.edit(&FieldEdit3::paint(ball.clone().made_of(5)))
        .unwrap();
    assert_eq!(dug.material_at(Vec3Fx::ZERO), Some(5));
    assert!(all_samples().all(|at| dug.sample(at).unwrap().0 == before.sample(at).unwrap().0));
    assert!(dug.edited_chunks() > 0);
    dug.edit(&FieldEdit3::paint(ball.made_of(1))).unwrap();
    assert_eq!((dug.edited_chunks(), &dug), (0, &before));
}

#[test]
fn a_refused_edit_leaves_everything_as_it_was() {
    let mut dug = field(soil(), 3);
    dug.edit(&FieldEdit3::carve(Shape3::ball(m(1)).at(v(-6, 0, -4))))
        .unwrap();
    let before = dug.clone();
    let mut refused = |shape: Shape3| dug.edit(&FieldEdit3::carve(shape)).unwrap_err();
    assert_eq!(
        refused(Shape3::ball(m(3)).at(v(2, 0, 2))),
        FieldError3::Full
    );
    let many = (0..8).fold(Shape3::ball(m(1)), |s, _| {
        s.union(Shape3::ball(m(1)), Fx::ZERO)
    });
    assert_eq!(refused(many), FieldError3::EditNodes(17));
    assert_eq!(dug, before);
    let large = FieldDef3 {
        samples: [128, 32, 128],
        ..before.def().clone()
    };
    let mut large = Field3::new(large).unwrap();
    let error = large
        .edit(&FieldEdit3::carve(Shape3::ground(m(3))))
        .unwrap_err();
    assert_eq!(error, FieldError3::TooLarge(128));
    assert!(error.to_string().contains("split it"));
}

#[test]
fn no_tunnel_opens_into_nothing() {
    let mut dug = field(Shape3::ground(m(100)).made_of(1), 500);
    dug.edit(&FieldEdit3::carve(Shape3::ball(m(20)))).unwrap();
    for at in all_samples() {
        assert_eq!(dug.sample(at).unwrap().0 < 0, at_the_end(at), "{at:?}");
    }
}

#[test]
fn an_edit_can_be_written_down() {
    let edit = FieldEdit3::fill(Shape3::ball(m(1)).made_of(2)).blended(Fx::ratio(1, 4));
    let text = serde_json::to_string(&edit).unwrap();
    assert_eq!(serde_json::from_str::<FieldEdit3>(&text).unwrap(), edit);
    assert!(text.starts_with(r#"{"action":"fill","shape":["#), "{text}");
}
