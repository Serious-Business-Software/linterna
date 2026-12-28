//! The diagnostic pictures leave out what their camera does not see, and that changes no byte of them.

mod support {
    pub mod cameras;
    pub mod every_kind;
    pub mod posed;
}

use fixed::Fx;
use game::DrawList;
use game::d3::AlphaMode3d;
use render::capture::{CapturePass3d, Capturer};
use support::cameras::cameras;
use support::every_kind::Things;
use support::posed::{Shot, band, list, moved, tenths};

#[test]
fn the_diagnostic_pictures_are_the_same_from_everywhere() {
    let mut cap = Capturer::new().unwrap();
    let things = Things::new();
    let mut hidden = 0;
    for (i, &camera) in cameras().iter().enumerate() {
        let mut list = things.scene(None, None);
        list.set_camera(camera);
        for pass in [
            CapturePass3d::Depth,
            CapturePass3d::WorldNormal,
            CapturePass3d::ObjectId,
            CapturePass3d::Wireframe,
        ] {
            let [skipped, whole] = [false, true].map(|unseen| {
                cap.composer().d3_mut().draw_unseen(unseen);
                let picture =
                    cap.capture_pass_3d(&list, &DrawList::default(), support::cameras::SIZE, pass);
                hidden += cap.composer().d3().view_stats().hidden;
                picture.unwrap().pixels
            });
            assert!(skipped == whole, "camera {i}, {pass:?}");
        }
    }
    assert!(hidden > 200, "only {hidden} things were left out");
}

#[test]
fn a_posed_part_is_whole_in_the_diagnostic_pictures() {
    let mut cap = Capturer::new().unwrap();
    let mesh = band();
    let bones = [
        moved(tenths(-40, 10, 0), 200),
        moved(tenths(0, -40, 5), -30),
    ];
    let mut hidden = 0;
    for at in (0..63).map(|i| [i % 9 * 20 - 80, i / 9 * 20 - 60]) {
        let list = list(&Shot {
            mesh,
            bones: &bones,
            lift: Fx::ONE,
            alpha_mode: AlphaMode3d::Opaque,
            at,
        });
        for pass in [CapturePass3d::ObjectId, CapturePass3d::Wireframe] {
            let [skipped, whole] = [false, true].map(|unseen| {
                cap.composer().d3_mut().draw_unseen(unseen);
                let picture =
                    cap.capture_pass_3d(&list, &DrawList::default(), support::posed::SIZE, pass);
                hidden += cap.composer().d3().view_stats().hidden;
                picture.unwrap().pixels
            });
            assert!(skipped == whole, "{pass:?} at {at:?}");
        }
    }
    assert!(hidden > 40, "left out only {hidden} times");
}
