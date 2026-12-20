use fixed::Fx;
use game::a11y::Politeness;
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View, WorldPos};
use locale::{Catalog, Locale};
use ui::a11y::AnnouncementSpec;
use web::GameEntry;

struct DummyGame;

impl Game for DummyGame {
    type Config = ();
    type State = ();
    const NAME: &'static str = "dummy_web_entry";
    const TICK_RATE: u32 = 30;
    fn init(_: &(), _: u32) -> Result<(), ConfigError> {
        Ok(())
    }
    fn tick(_: &mut (), _: &Inputs, _: &mut TickCtx) {}
    fn hash(_: &(), _: &mut StateHasher) {}
    fn draw(_: &(), _: &mut DrawList) {}
    fn view(_: &()) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(4),
        }
    }
}

fn make_catalog() -> Catalog {
    Catalog::new(Locale::parse("en").unwrap())
}

fn make_rules() -> Vec<AnnouncementSpec> {
    vec![AnnouncementSpec {
        event: "ping".into(),
        politeness: Politeness::Polite,
        key: "sfx.ping".into(),
        key_left: None,
        key_right: None,
        fallback_text: Some("Ping".into()),
        cooldown_ms: None,
        range: None,
        emit_caption: true,
    }]
}

#[test]
fn game_entry_keeps_ui_strings_and_announcements_fn_pointers() {
    let entry = GameEntry::new::<DummyGame>("dummy", "{}")
        .ui_strings(make_catalog)
        .announcements(make_rules);
    assert_eq!(
        entry.own_ui_strings().unwrap()()
            .default_locale()
            .to_string(),
        "en"
    );
    let rules = entry.own_announcements().unwrap()();
    assert_eq!(rules.len(), 1);
    assert_eq!(rules[0].event, "ping");
    let plain = GameEntry::new::<DummyGame>("plain", "{}");
    assert!(plain.own_ui_strings().is_none());
    assert!(plain.own_announcements().is_none());
}
