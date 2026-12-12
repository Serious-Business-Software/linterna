//! E5 conformance test 12: the portrait sample (title menu, a round with a pause button in the top corner, the
//! settings dialog) captured headless at 720 by 1280, at 1179 by 2556 as a phone with insets (the backdrop bleeding
//! into the bar above the bottom-aligned frame) and at 1280 by 720 as a desktop window (centred), each matching its
//! golden within the Near class; and every tap target at least 44 points and 16 points in from the frame's edges.
//! The goldens are in `tests/data/portrait`; set `LINTERNA_BLESS=1` to write them, then look at every image.

use linterna::game::UiAction;
use linterna::prelude::*;
use linterna::screenshot::{RgbaImage, Screenshots};
use linterna::ui::{Strings, Theme, UiEnv, UiView, layout};
use render::compare::{Class, check};
use samples::portrait::{MARGIN, PAUSE, PLAY, Portrait, PortraitConfig, Scene, TARGET};
use std::path::{Path, PathBuf};

/// An iPhone in portrait at 3x: 59 points of status bar and 34 of home indicator, in drawable pixels.
const PHONE_INSETS: [u32; 4] = [0, 177, 0, 102];

/// The three scenes: the title, a round, and the settings dialog over a round.
fn scenes() -> Vec<(&'static str, Session<Portrait>)> {
    let press = |s: &mut Session<Portrait>, id: WidgetId| {
        s.step(&Inputs {
            ui: Some(UiAction::Activate(id)),
            ..Inputs::default()
        });
    };
    let title = Session::<Portrait>::new(PortraitConfig::default(), 1, 60).unwrap();
    let mut round = title.clone();
    press(&mut round, PLAY);
    assert_eq!(round.state().scene, Scene::Round);
    let mut settings = round.clone();
    press(&mut settings, PAUSE);
    assert!(settings.state().settings_open);
    vec![("title", title), ("round", round), ("settings", settings)]
}

fn read_png(path: &Path) -> Option<RgbaImage> {
    let file = std::fs::File::open(path).ok()?;
    let mut reader = png::Decoder::new(std::io::BufReader::new(file))
        .read_info()
        .ok()?;
    let mut pixels = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut pixels).ok()?;
    pixels.truncate(info.buffer_size());
    let rgba = info.color_type == png::ColorType::Rgba && info.bit_depth == png::BitDepth::Eight;
    rgba.then_some(RgbaImage {
        width: info.width,
        height: info.height,
        pixels,
    })
}

#[test]
fn portrait_scenes_match_their_goldens_on_three_devices() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/portrait");
    let bless = std::env::var_os("LINTERNA_BLESS").is_some();
    let mut shots = Screenshots::new().expect("the software adapter");
    let devices: [(&str, [u32; 2], [u32; 4], bool); 3] = [
        ("screen", [720, 1280], [0; 4], false),
        ("phone", [1179, 2556], PHONE_INSETS, true),
        ("desktop", [1280, 720], [0; 4], false),
    ];
    let mut wrong = Vec::new();
    for (scene, session) in scenes() {
        for (device, size, insets, phone) in devices {
            shots.set_device(insets, phone);
            let image = shots.image(&session, size).unwrap();
            assert_eq!([image.width, image.height], size);
            let path = dir.join(format!("{scene}-{device}.png"));
            if bless {
                image.write_png(&path).unwrap();
                continue;
            }
            let Some(golden) = read_png(&path) else {
                wrong.push(format!(
                    "{}: missing (bless with LINTERNA_BLESS=1)",
                    path.display()
                ));
                continue;
            };
            if let Err(e) = check(&image, &golden, Class::Near) {
                let actual = std::env::temp_dir().join(format!("portrait-{scene}-{device}.png"));
                let _ = image.write_png(&actual);
                wrong.push(format!(
                    "{scene}-{device}: {e} (actual at {})",
                    actual.display()
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn the_phone_frame_sits_above_the_home_indicator_with_the_backdrop_above_it() {
    let (_, title) = scenes().remove(0);
    let mut shots = Screenshots::new().expect("the software adapter");
    shots.set_device(PHONE_INSETS, true);
    let image = shots.image(&title, [1179, 2556]).unwrap();
    // The frame is 1179 by 2096 (9:16 at the full width), bottom-aligned above the 102 pixel inset: rows 358 to
    // 2454. Above it, in the bar, the sky bleeds through; it is not the clear colour.
    let sky = |p: [u8; 4]| p[2] > p[0] + 30 && p[2] > 70;
    assert!(
        sky(image.pixel(100, 60)),
        "the bleed fills the top bar: {:?}",
        image.pixel(100, 60)
    );
    assert!(
        sky(image.pixel(100, 300)),
        "and reaches the frame: {:?}",
        image.pixel(100, 300)
    );
    // The desktop window centres the frame (405 by 720 at x 437); bleed belongs to the screen, not the device, so
    // the sky fills the side bars too.
    shots.set_device([0; 4], false);
    let wide = shots.image(&title, [1280, 720]).unwrap();
    assert!(
        sky(wide.pixel(100, 100)),
        "the bleed fills the side bars: {:?}",
        wide.pixel(100, 100)
    );
}

#[test]
fn every_tap_target_is_44_points_and_16_points_in() {
    assert_eq!(
        (TARGET, MARGIN),
        (100, 37),
        "44 and 16 points at 720 / 320 virtual pixels a point, rounded up"
    );
    let env = UiEnv {
        screen: Portrait::SCREEN,
        ..UiEnv::headless()
    };
    let strings = Strings::new(None, &env.locale);
    let [fw, fh] = Portrait::SCREEN.size.map(i32::from);
    let m = i32::from(MARGIN);
    for (scene, session) in scenes() {
        let state = session.state();
        let tree = UiTree::of::<Portrait>(state);
        let camera = Portrait::view(state);
        let (out, warnings) = layout(
            &tree,
            &Theme::default(),
            &env,
            &strings,
            &UiView::new(),
            Some(&camera),
        );
        assert_eq!(warnings, [], "{scene}");
        for id in state.targets() {
            let [x, y, w, h] = out
                .rect(id)
                .unwrap_or_else(|| panic!("{scene}: {id:?} laid out"))
                .to_px();
            let t = i32::from(TARGET);
            assert!(w >= t && h >= t, "{scene}: {id:?} is {w} by {h}");
            assert!(
                x >= m && y >= m && x + w <= fw - m && y + h <= fh - m,
                "{scene}: {id:?} at {x},{y} {w}x{h}"
            );
        }
    }
}
