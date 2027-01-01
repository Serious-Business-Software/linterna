//! Light goes into a material that says so and comes out at the back of thin parts, from the sun and from lamps, and
//! everything else is drawn with the pipelines and the bytes that it had.

mod support {
    pub mod slab;
}

use assets3d::Subsurface3d;
use game::Color;
use game::d3::{DrawList3d, Lighting3d, Material3d, Shading3d};
use game::render::Detail;
use render::capture::Capturer;
use render::d3::SubsurfaceStats3d;
use render::d3::subsurface::subsurface_depths;
use support::slab::{self, Lamp, Slab, draw, lit_from_behind, middle};

const LAMPS: [Lamp; 3] = [Lamp::Sun, Lamp::Point, Lamp::Spot];

fn back_of(cap: &mut Capturer, slab: Slab, lamp: Lamp, shadows: bool) -> [u8; 3] {
    middle(&draw(cap, &lit_from_behind(slab.item(None), lamp, shadows)).0)
}

#[test]
fn light_comes_through_a_thin_slab_red_first_and_not_through_a_thick_one() {
    let mut cap = Capturer::new().unwrap();
    for lamp in LAMPS {
        for skinned in [false, true] {
            let thin = Slab {
                skinned,
                ..Slab::THIN
            };
            let [r, g, b] = back_of(&mut cap, thin, lamp, true);
            assert!(r > g && g > b && r > 60, "{lamp:?} {skinned}: {r} {g} {b}");
            let thicker = Slab { thick: 0.3, ..thin };
            let less = back_of(&mut cap, thicker, lamp, true);
            assert!(less[0] > 5 && less[0] < r, "{lamp:?} {skinned}: {less:?}");
            let thick = Slab { thick: 1.5, ..thin };
            let none = back_of(&mut cap, thick, lamp, true);
            assert!(none[0] <= 2, "{lamp:?} {skinned}: {none:?}");
            let plain = back_of(&mut cap, thin.plain(), lamp, true);
            assert!(plain[0] <= 2, "{lamp:?} {skinned}: {plain:?}");
        }
    }
}

#[test]
fn a_light_without_shadows_cannot_tell_how_thick_a_part_is_and_stays_outside() {
    let mut cap = Capturer::new().unwrap();
    for lamp in LAMPS {
        let back = back_of(&mut cap, Slab::THIN, lamp, false);
        assert!(back[0] <= 2, "{lamp:?}: {back:?}");
    }
}

#[test]
fn with_less_detail_light_stays_outside_and_the_slab_is_still_drawn() {
    let mut cap = Capturer::new().unwrap();
    let list = lit_from_behind(Slab::THIN.item(None), Lamp::Sun, true);
    for (detail, through) in [
        (Detail::Full, true),
        (Detail::High, true),
        (Detail::Medium, false),
        (Detail::Low, false),
    ] {
        cap.composer().set_detail(detail);
        let (pixels, stats) = draw(&mut cap, &list);
        assert_eq!(middle(&pixels)[0] > 40, through, "{detail:?}");
        assert_eq!(stats.parts, 1, "{detail:?}");
    }
}

#[test]
fn the_side_toward_the_light_keeps_its_brightness() {
    let mut cap = Capturer::new().unwrap();
    for lamp in LAMPS {
        let facing = |slab: Slab| {
            let mut list = lit_from_behind(slab.item(None), lamp, true);
            let camera = game::d3::Camera3d::look_at(
                slab::at([0, 0, -29]),
                slab::at([0; 3]),
                fixed::Vec3Fx::Y,
                list.cameras()[0].projection,
            );
            list.set_camera(camera);
            list
        };
        let wax = middle(&draw(&mut cap, &facing(Slab::THIN)).0);
        let plain = middle(&draw(&mut cap, &facing(Slab::THIN.plain())).0);
        assert!(plain[0] > 100, "{lamp:?}: {plain:?}");
        for (a, b) in wax.iter().zip(plain) {
            assert!(a.abs_diff(b) <= 2, "{lamp:?}: {wax:?} {plain:?}");
        }
    }
}

#[test]
fn without_the_material_nothing_is_made() {
    let mut cap = Capturer::new().unwrap();
    for lamp in LAMPS {
        for skinned in [false, true] {
            let slab = Slab {
                skinned,
                ..Slab::THIN
            }
            .plain();
            let (_, stats) = draw(&mut cap, &lit_from_behind(slab.item(None), lamp, true));
            assert_eq!(stats, SubsurfaceStats3d::default());
        }
    }
}

#[test]
fn another_material_in_its_place_and_a_see_through_one_are_drawn_as_before() {
    let mut cap = Capturer::new().unwrap();
    let toon = Material3d {
        shading: Shading3d::Toon,
        ..Material3d::pbr(Color::White)
    };
    let over = [Some(Material3d::pbr(Color::White)), Some(toon)];
    let cases = over
        .map(|m| ("OPAQUE", m))
        .into_iter()
        .chain([("BLEND", None)]);
    for (alpha, material) in cases {
        for lamp in LAMPS {
            for skinned in [false, true] {
                let slab = Slab {
                    skinned,
                    alpha,
                    ..Slab::THIN
                };
                let item = |s: Slab| lit_from_behind(s.item(material), lamp, true);
                let (wax, stats) = draw(&mut cap, &item(slab));
                let (plain, _) = draw(&mut cap, &item(slab.plain()));
                assert!(wax == plain, "{alpha} {lamp:?} {skinned}");
                assert_eq!(stats, SubsurfaceStats3d::default());
            }
        }
    }
}

#[test]
fn what_stands_beside_it_keeps_its_bytes() {
    let mut cap = Capturer::new().unwrap();
    // The slab is out of the camera's view, and only what it makes could change the picture.
    for lamp in LAMPS {
        let scene = |slab: Slab| {
            let mut list = lit_from_behind(Slab::THIN.plain().item(None), lamp, true);
            let mut aside = slab.item(None);
            if let game::d3::DrawItem3d::Mesh { pose, .. } = &mut aside {
                pose.pos = slab::at([14, 0, 0]);
            }
            list.push(3, aside);
            list
        };
        let (with, stats) = draw(&mut cap, &scene(Slab::THIN));
        let (without, _) = draw(&mut cap, &scene(Slab::THIN.plain()));
        assert_eq!(stats.parts, 1, "{lamp:?}");
        let row = slab::SIZE[0] as usize * 4;
        let left = |pixels: &[u8]| -> Vec<u8> {
            pixels
                .chunks(row)
                .flat_map(|r| &r[..row / 2])
                .copied()
                .collect()
        };
        assert!(left(&with) == left(&without), "{lamp:?}");
        assert!(with != without, "{lamp:?}");
    }
}

#[test]
fn pipelines_are_made_once_for_each_kind_of_scene() {
    let mut cap = Capturer::new().unwrap();
    let mut list = lit_from_behind(Slab::THIN.item(None), Lamp::Sun, true);
    let of = |cap: &mut Capturer, list: &DrawList3d| draw(cap, list).1.pipelines;
    let first = of(&mut cap, &list);
    assert!(first > 0);
    assert_eq!(of(&mut cap, &list), first);
    list.set_lighting(Lighting3d::LIGHTS_ONLY);
    let both = of(&mut cap, &list);
    assert!(both > first);
    assert_eq!(of(&mut cap, &list), both);
}

#[test]
fn a_little_over_a_third_of_the_light_is_left_at_the_depth() {
    let of = |color, distance| {
        subsurface_depths(&Subsurface3d {
            material: 0,
            through: 1,
            tint: [65535; 3],
            color,
            distance,
        })
    };
    let e = (65535.0 * (-1.0f32).exp()).round() as u16;
    let half = (65535.0 * (-2.0f32).exp()).round() as u16;
    let depths = of([e, half, 0], 10_000);
    assert!((depths[0] - 0.01).abs() < 1e-5, "{depths:?}");
    assert!((depths[1] - 0.005).abs() < 1e-5, "{depths:?}");
    assert!(depths[2] > 0.0 && depths[2] < 0.002, "{depths:?}");
    assert!(of([65535; 3], 3_700).iter().all(|d| d.is_finite()));
}
