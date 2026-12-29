//! An agent's cameras frame ground that can be dug by the box it is in.

use agent::spatial3d::scene_bounds;
use fixed::{Fx, WorldPos3};
use game::Color;
use game::d3::{
    CellSize3, DrawItem3d, DrawList3d, Field3, FieldDef3, FieldLook3d, Shape3, SpatialWorld3d,
};

#[test]
fn ground_is_framed_whole() {
    let m = Fx::from_int;
    let field = Field3::new(FieldDef3 {
        cell: CellSize3::One,
        samples: [32, 16, 48],
        origin: WorldPos3::from_units(m(10), m(-4), m(0)),
        base: Shape3::ground(m(3)),
        edited_chunks: 8,
    })
    .unwrap();
    let mut list = DrawList3d::new();
    list.push(
        1,
        DrawItem3d::Field {
            field,
            look: FieldLook3d::colors(&[Color::White]),
            cast_shadows: false,
        },
    );
    // From the first sample to the last: 31 by 15 by 47 metres.
    let (middle, radius) = scene_bounds(&list, &SpatialWorld3d::new(), None);
    assert_eq!(middle, [25.5, 3.5, 23.5]);
    assert!((29.1..29.2).contains(&radius), "{radius}");
}
