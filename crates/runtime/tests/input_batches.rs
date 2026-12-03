//! Scripted registrations for input delivery and projection.

mod input_batches_cases;
#[allow(dead_code)]
mod input_fixture;
#[allow(dead_code)]
mod input_resolver;
#[allow(dead_code)]
mod input_script;

use input_batches_cases::assert_ordered_batches;
use input_fixture::fixture;
use input_script::{Script, Snapshot};
use runtime::input::{DeviceEvent as D, HostEvent as H, KeyCode, MouseButton, PadAxis, PadButton};

pub fn normalized_batches() -> [Vec<H>; 3] {
    [
        vec![
            H::Device(D::Key(KeyCode::KeyD, true)),
            H::Device(D::Pointer([640., 360.])),
            H::Device(D::MouseButton(MouseButton::Left, true)),
            H::Device(D::PadConnected(3)),
            H::Device(D::PadAxis(3, PadAxis::LeftX, 1.)),
            H::Device(D::PadConnected(9)),
            H::Device(D::PadButton(9, PadButton::South, true)),
        ],
        vec![
            H::Device(D::WheelLines(1.5)),
            H::Device(D::PadDisconnected(3)),
        ],
        vec![
            H::Device(D::WheelPixels(8.)),
            H::Device(D::Key(KeyCode::KeyD, false)),
        ],
    ]
}

#[test]
fn same_batches_yield_same_inputs() {
    let native = || Script::from_frames(normalized_batches());
    for mut source in [native(), native()] {
        assert_ordered_batches(&mut fixture(), &mut source);
    }

    let mut web = Script::new();
    let [first, second, third] = normalized_batches();
    let pad3 = Snapshot {
        id: 3,
        x: 1.,
        south: false,
    };
    let pad9 = || Snapshot {
        id: 9,
        x: 0.,
        south: true,
    };
    web.snapshot(first[..3].to_vec(), &[pad9(), pad3]);
    web.snapshot(second[..1].to_vec(), &[pad9()]);
    web.snapshot(third, &[pad9()]);
    assert_ordered_batches(&mut fixture(), &mut web);
}
