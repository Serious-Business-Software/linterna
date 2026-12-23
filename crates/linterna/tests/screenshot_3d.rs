#![cfg(feature = "d3")]

use linterna::prelude::*;
use linterna::screenshot::Screenshots;

struct ThreeDTestGame;

impl Game for ThreeDTestGame {
    type Config = ();
    type State = ();
    const NAME: &'static str = "screenshot_3d";
    const TICK_RATE: u32 = 60;

    fn init(_config: &(), _seed: u32) -> Result<(), ConfigError> {
        Ok(())
    }

    fn tick(_state: &mut (), _inputs: &Inputs, _ctx: &mut TickCtx) {}

    fn hash(_state: &(), _h: &mut StateHasher) {}

    fn pointer_3d(_state: &()) -> Option<PointerMode3d> {
        Some(PointerMode3d::LockedLook)
    }

    fn draw(_state: &(), out: &mut DrawList) {
        out.push_in(
            Space::Screen,
            10,
            false,
            DrawItem::Text {
                pos: WorldPos::from_units(Fx::from_int(24), Fx::from_int(24)),
                text: "HUD".to_string(),
                font: FontId::DEFAULT,
                px: 48,
                color: Color::White,
                align: Default::default(),
                max_width: None,
                layer: 1,
            },
        );
    }

    fn draw_3d(_state: &(), out: &mut DrawList3d) {
        let proj = Projection3d::Perspective {
            fov_y: Angle::from_degrees(60),
            near: Fx::ratio(1, 10),
            far: Fx::from_int(100),
        };
        out.set_camera(Camera3d::look_at(
            WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(5)),
            WorldPos3::default(),
            Vec3Fx::Y,
            proj,
        ));
        out.push(
            1,
            DrawItem3d::Primitive {
                pose: Pose3d {
                    pos: WorldPos3::default(),
                    rot: QuatFx::IDENTITY,
                },
                scale: Vec3Fx::splat(Fx::from_int(2)),
                shape: Primitive3d::Sphere,
                material: Material3d::pbr(Color::Rgba(Rgba::new(240, 90, 40, 255))),
                cast_shadows: true,
            },
        );
        out.push(
            2,
            DrawItem3d::Light {
                kind: linterna::d3::Light3dKind::Directional {
                    direction: Vec3Fx::new(Fx::ratio(1, 2), Fx::ratio(-1, 2), Fx::from_int(-1)),
                },
                color: Color::White,
                intensity: Fx::from_int(2),
                shadows: false,
            },
        );
    }
}

fn pixel(img: &linterna::screenshot::RgbaImage, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * img.width + x) * 4) as usize;
    [
        img.pixels[i],
        img.pixels[i + 1],
        img.pixels[i + 2],
        img.pixels[i + 3],
    ]
}

#[test]
fn screenshot_captures_lit_3d_scene_under_2d_screen_label() {
    let _tracker = LookTracker::default();
    static PACK: ModelPack = ModelPack { blobs: &[] };
    let _mesh = Mesh3dId {
        pack: &PACK,
        index: 0,
    };

    let session = Session::<ThreeDTestGame>::new((), 1, 1).expect("init 3d game");
    let mut shots = Screenshots::new().expect("headless gpu");
    let img = shots.image(&session, [320, 180]).expect("capture 3d shot");

    let center = pixel(&img, 160, 90);
    let corner = pixel(&img, 310, 170);
    assert!(
        center[0] > corner[0].saturating_add(40) && center[0] > center[2].saturating_add(30),
        "expected warm lit 3D sphere at center, got center={center:?} corner={corner:?}"
    );

    let mut label_bright = 0u32;
    for y in 4..28 {
        for x in 4..60 {
            let p = pixel(&img, x, y);
            if p[0] > 200 && p[1] > 200 && p[2] > 200 {
                label_bright += 1;
            }
        }
    }
    assert!(
        label_bright >= 6,
        "expected 2D Space::Screen HUD label pixels composited over 3D, found {label_bright}"
    );
}
