//! The shaders for materials that light goes into are made from the ordinary ones, which stay as they are, and run on WebGL2.

use render::d3::lit::{Of, derive};
use render::d3::subsurface::{subsurface_lookups, subsurface_wgsl};

#[test]
fn all_four_run_on_webgl2() {
    for of in [Of::Models, Of::Skins] {
        for more_light in [false, true] {
            let text = subsurface_wgsl(of, more_light);
            let found = render::shader::portable_violations(&text);
            assert!(found.is_empty(), "{of:?} {more_light}: {found:?}");
            assert!(!text.contains("var<storage"));
        }
    }
}

#[test]
fn the_ordinary_shaders_know_nothing_of_it() {
    for of in [Of::Models, Of::Skins] {
        for text in [of.source().to_owned(), derive(of, of.source())] {
            assert!(!text.contains("inside"), "{of:?}");
        }
    }
}

#[test]
fn lamps_shine_in_only_in_a_scene_with_more_light() {
    for of in [Of::Models, Of::Skins] {
        let [plain, lit] = [false, true].map(|more| subsurface_wgsl(of, more));
        assert!(plain.contains("fn sun_inside(") && !plain.contains("fn lamp_inside("));
        assert!(lit.contains("fn sun_inside(") && lit.contains("fn lamp_inside("));
        // The highlight is that of every other material.
        assert_eq!(plain.matches("fn eval_light(").count(), 1);
    }
}

#[test]
fn less_detail_looks_up_less() {
    use game::render::Detail;
    let of = |detail| subsurface_lookups(detail, false);
    assert!(of(Detail::Full) > of(Detail::High) && of(Detail::High) > 0);
    assert_eq!((of(Detail::Medium), of(Detail::Low)), (0, 0));
    assert_eq!(subsurface_lookups(Detail::Full, true), 0);
}
