use fixed::Fx;
use game::a11y::{Announcement, Politeness, SoundSide};
use game::widget::{Anchor, Place, UiState, UiTree};
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View, WidgetId, WorldPos};
use runtime::captions::{CAPTION_NS, CaptionBuffer};
use runtime::runner_ui::{RunnerUi, merge_announcements};
use serde::Serialize;
use ui::a11y::{A11yAction, A11yId, AnnouncementSpec};
use ui::{Host, Theme, UiEnv};

const SCR: WidgetId = WidgetId::of("scr", 0);
const TABS: WidgetId = WidgetId::of("tabs", 0);
const BTN: WidgetId = WidgetId::of("btn", 0);

#[derive(Clone, Debug, Default, Serialize)]
struct State {
    ui: UiState,
}

struct SampleGame;

impl Game for SampleGame {
    type Config = ();
    type State = State;
    const NAME: &'static str = "runner_ui_a11y";
    const TICK_RATE: u32 = 30;
    fn init(_: &(), _: u32) -> Result<State, ConfigError> {
        Ok(State::default())
    }
    fn tick(_: &mut State, _: &Inputs, _: &mut TickCtx) {}
    fn hash(_: &State, _: &mut StateHasher) {}
    fn draw(_: &State, _: &mut DrawList) {}
    fn view(_: &State) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(4),
        }
    }
    fn ui(state: &State, ui: &mut UiTree) {
        ui.begin(&state.ui);
        ui.screen(SCR, Place::screen(Anchor::TopLeft), |n| {
            n.tabs(TABS, &["One".into(), "Two".into()], 0);
            n.button(BTN, "Go");
        });
    }
}

#[test]
fn caption_buffer_dedupes_formats_sides_caps_and_expires() {
    let mut buf = CaptionBuffer::default();
    assert!(buf.is_empty());
    buf.push_line("Steps".into(), Some(SoundSide::Left));
    buf.push_line("Door".into(), Some(SoundSide::Right));
    buf.push_line("Bell".into(), None);
    assert_eq!(buf.lines(), vec!["< Steps", "Door >", "Bell"]);

    // Dedupe refreshes TTL and moves line to newest position.
    buf.advance(CAPTION_NS / 2);
    buf.push_line("Steps".into(), Some(SoundSide::Left));
    assert_eq!(buf.lines(), vec!["Door >", "Bell", "< Steps"]);

    // Pushing a 4th line drops the oldest ("Door >").
    buf.push_line("Wind".into(), None);
    assert_eq!(buf.lines(), vec!["Bell", "< Steps", "Wind"]);

    // Half TTL expires "Bell" (which wasn't refreshed) while refreshed lines stay.
    buf.advance(CAPTION_NS / 2);
    assert_eq!(buf.lines(), vec!["< Steps", "Wind"]);
    buf.advance(CAPTION_NS / 2);
    assert!(buf.is_empty());
}

#[test]
fn runner_ui_a11y_tree_tab_focus_and_merge_precedence() {
    let host = Host::new(Theme::default(), None, UiEnv::headless(), 30);
    let mut rui = RunnerUi::new(host, [1280, 720]);
    let state = State::default();
    let tree = rui.a11y_tree::<SampleGame>(&state, &[]);
    let tab1 = tree.node(A11yId::tab(TABS, 1)).unwrap().clone();
    assert_eq!(rui.tab_focus(), None);
    assert_eq!(
        rui.queue_a11y::<SampleGame>(&state, &tab1, &A11yAction::Focus),
        None
    );
    assert_eq!(rui.tab_focus(), Some((TABS, 1)));
    assert_eq!(rui.new_session(), None);
    assert_eq!(rui.tab_focus(), None);

    let audio_rules = vec![AnnouncementSpec {
        event: "door".into(),
        politeness: Politeness::Polite,
        key: "sfx.door".into(),
        key_left: None,
        key_right: None,
        fallback_text: Some("Door".into()),
        cooldown_ms: None,
        range: None,
        emit_caption: true,
    }];
    let game_rules = [
        Announcement::assertive("door", "game.door"),
        Announcement::polite("ko", "game.ko"),
    ];
    let play_rules = vec![AnnouncementSpec {
        event: "ko".into(),
        politeness: Politeness::Assertive,
        key: "play.ko".into(),
        key_left: None,
        key_right: None,
        fallback_text: None,
        cooldown_ms: Some(0),
        range: None,
        emit_caption: false,
    }];
    let (merged, audio_owned) = merge_announcements(&audio_rules, &game_rules, &play_rules);
    assert!(audio_owned.is_empty());
    let door = merged.iter().find(|r| r.event == "door").unwrap();
    assert_eq!(door.key, "game.door");
    assert_eq!(door.politeness, Politeness::Assertive);
    // Overriding a captioned AudioConfig sound keeps emit_caption = true.
    assert!(door.emit_caption);
    let ko = merged.iter().find(|r| r.event == "ko").unwrap();
    assert_eq!(ko.key, "play.ko");
    assert_eq!(ko.cooldown_ms, Some(0));
}
