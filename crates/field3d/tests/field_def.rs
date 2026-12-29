//! What a field can be made from: the limits, and its form in a file.

use field3d::{CellSize3, FieldDef3, FieldError3, Shape3};
use fixed::{Fx, WorldPos3};

fn m(v: i32) -> Fx {
    Fx::from_int(v)
}

fn def(base: Shape3) -> FieldDef3 {
    FieldDef3 {
        cell: CellSize3::Quarter,
        samples: [64, 32, 48],
        origin: WorldPos3::from_units(m(-8), m(-4), m(-6)),
        base,
        edited_chunks: 100,
    }
}

#[test]
fn each_limit_is_an_error_that_says_so() {
    let ok = def(Shape3::ground(Fx::ZERO));
    assert_eq!(ok.check(), Ok(()));
    let most = FieldDef3 {
        samples: FieldDef3::MOST_SAMPLES,
        edited_chunks: 2_048,
        ..ok.clone()
    };
    assert_eq!(most.check(), Ok(()));
    let refused = |def: FieldDef3| def.check().unwrap_err();
    for samples in [[0, 16, 16], [24, 16, 16], [16, 272, 16], [528, 16, 16]] {
        let error = refused(FieldDef3 {
            samples,
            ..ok.clone()
        });
        assert_eq!(error, FieldError3::Samples(samples));
        assert!(error.to_string().contains("multiples of 16"));
    }
    let edited = refused(FieldDef3 {
        edited_chunks: 2_049,
        ..ok.clone()
    });
    assert_eq!(edited, FieldError3::EditedChunks(2_049));
    for origin in [
        WorldPos3::from_units(m(-16_385), m(0), m(0)),
        WorldPos3 {
            chunk: [0, i32::MAX, 0],
            ..WorldPos3::ORIGIN
        },
    ] {
        assert_eq!(
            refused(FieldDef3 {
                origin,
                ..ok.clone()
            }),
            FieldError3::TooFar
        );
    }
    let many = (0..512).fold(Shape3::ball(m(1)), |s, _| {
        s.union(Shape3::ball(m(1)), Fx::ZERO)
    });
    assert_eq!(refused(def(many)), FieldError3::BaseNodes(1_025));
}

#[test]
fn a_definition_can_be_written_down() {
    let def = def(Shape3::ball(m(3)));
    let text = serde_json::to_string(&def).unwrap();
    assert_eq!(serde_json::from_str::<FieldDef3>(&text).unwrap(), def);
    assert!(
        text.starts_with(r#"{"cell":"quarter","samples":[64,32,48],"origin":{"chunk":[-1,-1,-1],"#),
        "{text}"
    );
    let sizes = [
        CellSize3::Eighth,
        CellSize3::Quarter,
        CellSize3::Half,
        CellSize3::One,
    ];
    assert_eq!(
        sizes.map(|c| c.size()),
        [8, 4, 2, 1].map(|d| Fx::ratio(1, d))
    );
}
