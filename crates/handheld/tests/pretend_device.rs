//! The pretend device behaves as a device does, so a test on it means something.

use handheld::pretend::Pretend;
use handheld::{Buttons, Device, RowSpans, keys};
use render_mono::Frame;

#[test]
fn it_keeps_the_rows_it_is_shown() {
    let mut device = Pretend::default();
    let frame = Frame::new([16, 4]);
    device.show(&frame, RowSpans::new(&[true, true, false, false]));
    assert_eq!(device.shown, vec![0..2; 1]);
    assert!(device.white(15, 1) && !device.shows_all_of(&frame));
    assert_eq!(device.display[2], None);
    device.show(&frame, RowSpans::new(&[false, false, true, true]));
    assert!(device.shows_all_of(&frame));
    assert_eq!(device.shows, 2);
}

#[test]
fn a_press_is_told_once() {
    let mut device = Pretend {
        buttons: Buttons {
            held: keys::B,
            pressed: keys::A,
        },
        ..Pretend::default()
    };
    assert_eq!(device.buttons().pressed, keys::A);
    let now = device.buttons();
    assert_eq!((now.held, now.pressed), (keys::B, 0));
}

#[test]
fn files_come_and_go_and_break() {
    let mut device = Pretend {
        file_time: 1_000,
        ..Pretend::default()
    };
    let files = device.files();
    assert_eq!(files.read("a"), Ok(None));
    files.write("a", b"one").unwrap();
    files.write("b", b"two").unwrap();
    files.rename("b", "a").unwrap();
    assert_eq!(files.read("a"), Ok(Some(b"two".to_vec())));
    assert_eq!(files.list(), Ok(vec!["a".to_string()]));
    assert!(files.rename("b", "a").is_err());
    assert_eq!(
        (files.remove("a"), files.remove("a")),
        (Ok(true), Ok(false))
    );
    assert_eq!(device.now_micros(), 8_000, "files take time");

    device.folder.breaks_after = Some(1);
    device.files().write("c", b"whole").unwrap();
    assert!(device.files().write("d", b"half").is_err());
    assert!(device.files().rename("c", "d").is_err());
    assert!(device.files().remove("c").is_err());
    assert_eq!(device.folder.files["d"], b"ha");
}
