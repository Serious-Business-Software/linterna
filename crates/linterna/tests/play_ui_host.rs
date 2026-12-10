//! `Play::ui_theme`, `ui_theme_json`, `ui_strings` and `ui_controls` give `run` the UI host it draws the game's
//! widgets with: an embedded theme, a watched theme file that replaces the theme only when it passes, string tables
//! that resolve the widgets' keys, and the controls that drive menus.

use linterna::locale::{Catalog, Locale};
use linterna::prelude::*;
use linterna::ui::{Contrast, Host, Theme, UiControls, UiWarning};
use std::path::PathBuf;

#[derive(Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
struct NoConfig {}

struct Menu;

const PLAY: WidgetId = WidgetId::of("menu.play", 0);

impl Game for Menu {
    type Config = NoConfig;
    type State = u32;
    const NAME: &'static str = "menu";
    const TICK_RATE: u32 = 30;

    fn init(_config: &NoConfig, _seed: u32) -> Result<u32, ConfigError> {
        Ok(0)
    }
    fn tick(_state: &mut u32, _inputs: &Inputs, _ctx: &mut TickCtx) {}
    fn hash(state: &u32, h: &mut StateHasher) {
        h.write_u32(*state);
    }
    fn draw(_state: &u32, _out: &mut DrawList) {}
    fn view(_state: &u32) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(5),
        }
    }
    fn ui(_state: &u32, ui: &mut UiTree) {
        ui.screen(
            WidgetId::of("menu", 0),
            Place::screen(Anchor::Center),
            |n| {
                n.button(PLAY, t("menu.play"));
            },
        );
    }
}

/// The default theme with a different scrim colour.
fn theme() -> &'static str {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../ui/src/theme/default.json");
    let text = std::fs::read_to_string(path).unwrap();
    assert!(text.contains("#000000b3"));
    text.replace("#000000b3", "#10203080").leak()
}

fn warnings(host: &mut Host) -> Vec<UiWarning> {
    let tree = UiTree::of::<Menu>(&0);
    host.draw(&tree, &Menu::view(&0), &mut DrawList::default())
}

fn scrim(host: &Host) -> Option<Rgba> {
    host.theme().color("scrim", Contrast::Normal)
}

#[test]
fn by_default_the_host_has_the_default_theme_and_no_strings() {
    let mut host = linterna::play::<Menu>(NoConfig {}).ui_host();
    assert_eq!(
        scrim(&host),
        Theme::default().color("scrim", Contrast::Normal)
    );
    assert_eq!(host.env.controls, UiControls::default());
    assert!(warnings(&mut host).contains(&UiWarning::MissingKey("menu.play".into())));
}

#[test]
fn strings_controls_and_an_embedded_theme_reach_the_host() {
    let en = Locale::parse("en").unwrap();
    let mut catalog = Catalog::new(en.clone());
    catalog
        .load(en, "en.json", r#"{"menu.play": "Play"}"#)
        .unwrap();
    let controls = UiControls {
        confirm: buttons::INTERACT,
        ..UiControls::default()
    };
    let mut host = linterna::play::<Menu>(NoConfig {})
        .ui_theme_json(theme())
        .ui_strings(catalog)
        .ui_controls(controls)
        .ui_host();
    let expected = Theme::from_json("t", theme(), None).unwrap();
    assert_eq!(scrim(&host), expected.color("scrim", Contrast::Normal));
    assert_ne!(
        scrim(&host),
        Theme::default().color("scrim", Contrast::Normal)
    );
    assert_eq!(host.env.controls, controls);
    assert_eq!(warnings(&mut host), vec![]);
}

#[test]
fn a_bad_embedded_theme_falls_back_to_the_default() {
    let host = linterna::play::<Menu>(NoConfig {})
        .ui_theme_json(r#"{"colours": {}}"#)
        .ui_host();
    assert_eq!(
        scrim(&host),
        Theme::default().color("scrim", Contrast::Normal)
    );
}

#[test]
fn a_theme_file_is_watched_and_kept_when_an_edit_fails() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("play_ui_host");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("theme.json");
    let _ = std::fs::remove_file(&path);
    let mut host = linterna::play::<Menu>(NoConfig {})
        .ui_theme(&path)
        .ui_host();
    assert_eq!(
        scrim(&host),
        Theme::default().color("scrim", Contrast::Normal)
    );
    std::fs::write(&path, theme()).unwrap();
    assert!(matches!(host.poll_theme(), Some(Ok(()))));
    let edited = scrim(&host);
    assert_ne!(edited, Theme::default().color("scrim", Contrast::Normal));
    std::fs::write(&path, "{").unwrap();
    assert!(matches!(host.poll_theme(), Some(Err(_))));
    assert_eq!(scrim(&host), edited);
    assert!(host.poll_theme().is_none());
}
