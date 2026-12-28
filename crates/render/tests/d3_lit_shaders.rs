//! The shaders for scenes with more light are made from those without, so that a change to one reaches the other.

use render::d3::lit::{Of, derive};

const ALL: [Of; 5] = [
    Of::Shapes,
    Of::Models,
    Of::Skins,
    Of::Billboards,
    Of::Particles,
];

#[test]
fn every_lit_shader_runs_on_webgl2_and_reads_the_lists() {
    for of in ALL {
        let (text, lit) = (of.source(), derive(of, of.source()));
        let found = render::shader::portable_violations(&lit);
        assert!(found.is_empty(), "{of:?}: {found:?}");
        assert!(!lit.contains("var<storage"));
        for old in ["env.point_", "env.spot_", "i < 8u"] {
            assert!(text.contains(old), "{of:?} without more light has {old}");
            assert!(!lit.contains(old), "{of:?} still has {old}");
        }
    }
}

#[test]
fn surfaces_can_be_surveyed_and_the_rest_cannot() {
    for of in ALL {
        let lit = derive(of, of.source());
        let surface = matches!(of, Of::Shapes | Of::Models | Of::Skins);
        for entry in ["fn fs_lit(", "fn fs_near(", "fn fs_survey("] {
            assert_eq!(lit.contains(entry), surface, "{of:?} {entry}");
        }
        assert_eq!(lit.contains("fn fs_main("), !surface, "{of:?}");
    }
}

#[test]
#[should_panic(expected = "the shader of Shapes has 0 of the 1 places with `+ ibl +`")]
fn a_shader_that_changed_too_much_stops_the_tests_and_not_a_game() {
    derive(Of::Shapes, &Of::Shapes.source().replace("+ ibl +", "+"));
}
