//! Conformance test 25 of the UI toolkit contract: every fixture screen drawn by the UI and captured on the software
//! adapter at 1280 by 720 and 640 by 360, in the default and high contrast themes, at 100 and 200 percent text,
//! matches its golden image within the Near class. The goldens are in `tests/data/goldens`; set `LINTERNA_BLESS=1`
//! to write them after a deliberate change, then look at every changed image.

mod support;

use game::{DrawList, Game, UiTree};
use locale::{Catalog, Locale};
use render::capture::Capturer;
use render::compare::{Class, check};
use render::readback::RgbaImage;
use std::path::{Path, PathBuf};
use support::*;
use ui::{Contrast, Strings, TextScale, Theme, UiEnv, UiView, draw, layout};

const SIZES: [[u32; 2]; 2] = [[1280, 720], [640, 360]];

fn catalog() -> Catalog {
    let en = Locale::parse("en").unwrap();
    let mut c = Catalog::new(en.clone());
    c.load(en, "en.json", STRINGS_EN).unwrap();
    c
}

fn drawn(state: &ShowState, env: &UiEnv, catalog: &Catalog) -> DrawList {
    let tree = UiTree::of::<Showcase>(state);
    let strings = Strings::new(Some(catalog), &env.locale);
    let (theme, view) = (Theme::default(), UiView::new());
    let camera = Showcase::view(state);
    let (out, _) = layout(&tree, &theme, env, &strings, &view, Some(&camera));
    let mut list = DrawList::default();
    draw(&tree, &out, &theme, env, &strings, &view, &mut list);
    list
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
fn every_fixture_screen_matches_its_golden() {
    let catalog = catalog();
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/goldens");
    let bless = std::env::var_os("LINTERNA_BLESS").is_some();
    let mut capturer = Capturer::new().expect("the software adapter");
    let mut wrong = Vec::new();
    for (name, state) in every_screen() {
        let view = Showcase::view(&state);
        for (contrast, c) in [(Contrast::Normal, "normal"), (Contrast::High, "high")] {
            for (text_scale, t) in [(TextScale::P100, "100"), (TextScale::P200, "200")] {
                let env = UiEnv {
                    contrast,
                    text_scale,
                    ..UiEnv::headless()
                };
                let list = drawn(&state, &env, &catalog);
                assert!(!list.items().is_empty(), "{name} draws");
                for size in SIZES {
                    let image = capturer.capture(&list, &view, size).unwrap();
                    let file = format!("{name}_{}_{c}_{t}.png", size[0]);
                    let path = dir.join(&file);
                    if bless {
                        std::fs::create_dir_all(&dir).unwrap();
                        image.write_png(&path).unwrap();
                    }
                    let result = match read_png(&path) {
                        Some(golden) => check(&image, &golden, Class::Near),
                        None => Err("no golden".to_string()),
                    };
                    if let Err(e) = result {
                        wrong.push(format!("{file}: {e}"));
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "differ from their goldens: {wrong:#?}");
}

#[test]
fn the_goldens_show_the_screens() {
    // A blank capture would match a blank golden: the title's Play button is drawn where layout put it.
    let catalog = catalog();
    let (name, state) = every_screen().into_iter().next().unwrap();
    assert_eq!(name, "title");
    let list = drawn(&state, &UiEnv::headless(), &catalog);
    let mut capturer = Capturer::new().expect("the software adapter");
    let image = capturer
        .capture(&list, &Showcase::view(&state), [1280, 720])
        .unwrap();
    let blank = capturer
        .capture(&DrawList::default(), &Showcase::view(&state), [1280, 720])
        .unwrap();
    assert!(check(&image, &blank, Class::Near).is_err());
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/goldens");
    let golden = read_png(&dir.join("title_1280_normal_100.png")).expect("the title's golden");
    check(&golden, &blank, Class::Near).expect_err("the golden is not blank");
}
