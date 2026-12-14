//! Soft shadow penumbras on `Quality::Full`, hard-only shadows on `Quality::Reduced`,
//! leak-free wall corners, and deterministic output across repeated captures.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::render::{Quality, RenderPlan};
use game::{Color, DrawItem, DrawList, OccluderShape, View};
use render::capture::Capturer;
use render::compose::GameFrame;
use render::readback::RgbaImage;

const SIZE: [u32; 2] = [320, 180];
const BLACK: [f64; 4] = [0.0, 0.0, 0.0, 1.0];

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn vec2(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn view() -> View {
    View {
        center: pos(0, 0),
        half_height: Fx::from_int(9),
    }
}

fn edge_scene() -> DrawList {
    let mut list = DrawList::default();
    list.push(
        1,
        false,
        DrawItem::Rect {
            center: pos(0, 0),
            half: vec2(20, 10),
            color: Color::White,
        },
    );
    // Vertical wall from (1, -4) up to (1, 0): hard shadow ray from (-1, 0) through (1, 0) runs along y = 0.
    list.push(
        2,
        false,
        DrawItem::Occluder {
            origin: pos(1, 0),
            shape: OccluderShape::Segments(vec![[vec2(0, -4), vec2(0, 0)]]),
        },
    );
    list.push(
        3,
        false,
        DrawItem::LightEx {
            center: pos(-1, 0),
            radius: Fx::from_int(9),
            color: Color::White,
            intensity: 255,
            shadows: true,
        },
    );
    list
}

fn capture_at(list: &DrawList, quality: Quality) -> RgbaImage {
    Capturer::with_shaders(&[], Some(quality))
        .expect("gpu")
        .capture_with_ambient(list, &view(), SIZE, BLACK, 0)
        .unwrap()
}

#[test]
fn full_quality_softens_shadow_edge_while_reduced_stays_hard() {
    let list = edge_scene();
    let full = capture_at(&list, Quality::Full);
    let reduced = capture_at(&list, Quality::Reduced);

    // Deep umbra below y = 0 (world (5, -2) -> pixel (210, 110)) is dark on both tiers.
    assert!(
        full.pixel(210, 110)[0] <= 2,
        "full umbra: {:?}",
        full.pixel(210, 110)
    );
    assert!(
        reduced.pixel(210, 110)[0] <= 2,
        "reduced umbra: {:?}",
        reduced.pixel(210, 110)
    );

    // Open floor well above the shadow edge (world (5, 3) -> pixel (210, 60)) matches on both tiers.
    let open_full = full.pixel(210, 60)[0];
    let open_reduced = reduced.pixel(210, 60)[0];
    assert!(open_full > 100, "open floor must be lit: {open_full}");
    assert_eq!(
        open_full, open_reduced,
        "open floor should match across tiers"
    );

    // Just outside the hard shadow ray at x = 5.55 (pixel x = 215), y = 0.15 (pixel y = 88):
    // Reduced renders a crisp hard edge (full unshadowed light), while Full softens it in the penumbra.
    let penumbra_full = full.pixel(215, 88)[0];
    let penumbra_reduced = reduced.pixel(215, 88)[0];
    assert!(
        penumbra_reduced > 100,
        "reduced should stay fully lit just outside hard shadow edge: {penumbra_reduced}"
    );
    assert!(
        penumbra_full > 10 && penumbra_full + 15 < penumbra_reduced,
        "full should soften the edge (got full={penumbra_full}, reduced={penumbra_reduced})"
    );
    // Moving further from the shadow edge on Full rises monotonically into open light.
    let inner = full.pixel(215, 89)[0];
    let mid = full.pixel(215, 88)[0];
    let outer = full.pixel(215, 85)[0];
    assert!(
        inner < mid && mid < outer,
        "penumbra should rise smoothly outward: inner={inner}, mid={mid}, outer={outer}"
    );

    // Plan quality override to Reduced matches Capturer at Reduced.
    let mut plan = RenderPlan::default();
    plan.quality(Quality::Reduced);
    let frame = GameFrame::still(&list, &plan, view(), Some(Color::Black), 0, 1, 60);
    let (override_img, report) = Capturer::new()
        .expect("gpu")
        .capture_frame(&frame, SIZE)
        .unwrap();
    assert!(report.warnings.is_empty());
    assert_eq!(override_img.pixel(215, 88), reduced.pixel(215, 88));
}

#[test]
fn soft_shadow_corners_have_no_light_leak() {
    let mut list = DrawList::default();
    list.push(
        1,
        false,
        DrawItem::Rect {
            center: pos(0, 0),
            half: vec2(20, 10),
            color: Color::White,
        },
    );
    // Two perpendicular walls meeting at (2, 2): corner behind (2, 2) must remain completely dark.
    list.push(
        2,
        false,
        DrawItem::Occluder {
            origin: pos(0, 0),
            shape: OccluderShape::Segments(vec![
                [vec2(2, -3), vec2(2, 2)],
                [vec2(-3, 2), vec2(2, 2)],
            ]),
        },
    );
    list.push(
        3,
        false,
        DrawItem::LightEx {
            center: pos(0, 0),
            radius: Fx::from_int(8),
            color: Color::White,
            intensity: 255,
            shadows: true,
        },
    );

    let full = capture_at(&list, Quality::Full);
    // Pixels diagonally behind the joined corner at (2, 2): (3, 3) -> (190, 60), (4, 4) -> (200, 50).
    assert!(
        full.pixel(190, 60)[0] <= 2,
        "corner leaked at (3, 3): {:?}",
        full.pixel(190, 60)
    );
    assert!(
        full.pixel(200, 50)[0] <= 2,
        "corner leaked at (4, 4): {:?}",
        full.pixel(200, 50)
    );
}

#[test]
fn shadow_rendering_is_deterministic_across_captures() {
    let list = edge_scene();
    let first = capture_at(&list, Quality::Full);
    let second = capture_at(&list, Quality::Full);
    assert_eq!(first.pixels, second.pixels);
}
