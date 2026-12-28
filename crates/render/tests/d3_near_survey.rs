//! What light between surfaces needs is made for the scenes that ask for it, at the size of their picture, and let go.

use fixed::{Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Lighting3d, Material3d, Pose3d, Primitive3d, Projection3d,
};
use game::{Color, DrawList};
use render::capture::Capturer;
use render::d3::LightingStats3d;

fn scene(lighting: Option<Lighting3d>) -> DrawList3d {
    let mut list = DrawList3d::new();
    let at = |z| WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(z));
    list.set_camera(Camera3d::look_at(
        at(5),
        at(0),
        Vec3Fx::Y,
        Projection3d::Orthographic {
            half_height: Fx::ONE,
            near: Fx::ONE,
            far: Fx::from_int(20),
        },
    ));
    list.push(
        1,
        DrawItem3d::Primitive {
            pose: Pose3d {
                pos: at(0),
                rot: QuatFx::IDENTITY,
            },
            scale: Vec3Fx::ONE,
            shape: Primitive3d::Box,
            material: Material3d::pbr(Color::White),
            cast_shadows: false,
        },
    );
    if let Some(lighting) = lighting {
        list.set_lighting(lighting);
    }
    list
}

fn after(cap: &mut Capturer, lighting: Option<Lighting3d>, size: [u32; 2]) -> LightingStats3d {
    cap.capture_3d(&scene(lighting), &DrawList::default(), size)
        .unwrap();
    cap.composer().d3().lighting_stats()
}

#[test]
fn only_scenes_with_light_between_surfaces_make_a_survey() {
    let mut cap = Capturer::new().unwrap();
    let size = [128, 96];
    let off = after(&mut cap, None, size);
    assert_eq!((off.pipelines, off.texture_bytes), (0, 0));
    let lights = after(&mut cap, Some(Lighting3d::LIGHTS_ONLY), size);
    let without = [
        (Fx::ZERO, Fx::ZERO, Fx::ONE),
        (Fx::ONE, Fx::ONE, Fx::ZERO),
        (Fx::from_int(-1), Fx::ZERO, Fx::ONE),
    ];
    for (contact, bounce, reach) in without {
        let setting = Lighting3d {
            contact,
            bounce,
            reach,
        };
        assert_eq!(after(&mut cap, Some(setting), size), lights);
    }
    let both = after(&mut cap, Some(Lighting3d::default()), size);
    assert!(both.pipelines > lights.pipelines);
    let halves = 64 * 48;
    let extra = both.texture_bytes - lights.texture_bytes;
    assert!(extra >= halves * 20 && extra <= halves * 64, "{extra}");
}

#[test]
fn a_survey_follows_the_size_of_the_picture_and_goes_with_the_setting() {
    let mut cap = Capturer::new().unwrap();
    let on = Some(Lighting3d::default());
    let small = after(&mut cap, on, [128, 96]);
    let odd = after(&mut cap, on, [255, 191]);
    let large = after(&mut cap, on, [256, 192]);
    assert_eq!(odd, large);
    let lights = after(&mut cap, Some(Lighting3d::LIGHTS_ONLY), [128, 96]).texture_bytes;
    assert_eq!(
        large.texture_bytes - lights,
        4 * (small.texture_bytes - lights)
    );
    assert_eq!(after(&mut cap, on, [128, 96]), small);
    assert_eq!(after(&mut cap, None, [128, 96]).texture_bytes, 0);
    // The pipelines stay, since a scene that had them once is likely to ask again.
    assert_eq!(after(&mut cap, on, [128, 96]), small);
}
