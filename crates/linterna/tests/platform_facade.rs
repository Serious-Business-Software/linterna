//! The device API reaches games through the facade (F-160): what the device is and rumble. (`linterna::data_dir`,
//! with the `window` feature, forwards to `runtime::platform::data_dir`, tested in the runtime.)

use linterna::prelude::*;

#[test]
fn the_prelude_names_the_device_api() {
    let p = Platform::default();
    assert_eq!(p.last_input, InputKind::KeyboardMouse);
    assert_eq!(p.safe_area, SafeArea::default());
    let mut ctx = TickCtx::new(1, 0);
    ctx.rumble(0, Rumble::new(50, 80));
    assert_eq!(
        Rumble::from_event(&ctx.events()[0]),
        Some((0, Rumble::new(50, 80)))
    );
}
