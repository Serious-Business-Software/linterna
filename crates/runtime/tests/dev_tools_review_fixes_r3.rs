//! Regression test for Round 3 adversarial review fix: repeatedly calling `RunnerUi::clear_pointer`
//! while the cursor rests over a UI widget must not spam `UiCue::Hover` or strobe `view.hover`,
//! and hover must resume cleanly once `clear_pointer` is no longer called.

use fixed::Fx;
use game::widget::{Place, UiTree};
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View, WidgetId};
use runtime::input::{DeviceEvent as D, HostEvent};
use runtime::runner_ui::RunnerUi;
use serde::Serialize;

#[derive(Clone, Debug, Default, Serialize)]
struct HoverState;

struct HoverGame;

impl Game for HoverGame {
    type Config = ();
    type State = HoverState;
    const NAME: &'static str = "ui-hover-suppress-test";
    const TICK_RATE: u32 = 60;

    fn init(_config: &Self::Config, _seed: u32) -> Result<Self::State, ConfigError> {
        Ok(HoverState)
    }
    fn tick(_state: &mut Self::State, _inputs: &Inputs, _ctx: &mut TickCtx) {}
    fn hash(_state: &Self::State, _h: &mut StateHasher) {}
    fn draw(_state: &Self::State, _out: &mut DrawList) {}
    fn view(_state: &Self::State) -> View {
        View {
            center: fixed::WorldPos::default(),
            half_height: Fx::from_int(10),
        }
    }
    fn ui(_state: &Self::State, tree: &mut UiTree) {
        tree.screen(
            WidgetId::of("root", 0),
            Place::screen(Default::default()),
            |n| {
                n.button(WidgetId::of("go", 0), "Go");
            },
        );
    }
}

#[test]
fn runner_ui_clear_pointer_does_not_spam_hover_cues_while_console_open() {
    let viewport = [1280, 720];
    let host = ui::Host::new(
        ui::Theme::default(),
        None,
        ui::UiEnv::headless(),
        HoverGame::TICK_RATE,
    );
    let mut ui = RunnerUi::new(host, viewport);
    let state = HoverState;
    let btn_px = [24.0, 24.0];
    let btn_id = WidgetId::of("go", 0);
    let _ = ui.frame::<HoverGame>(&state, 16);

    // Move cursor over the button while console is closed: widget hovers and emits one Hover cue.
    ui.ingest(&[HostEvent::Device(D::Pointer(btn_px))], viewport);
    let mut inputs = Inputs::default();
    let cues = ui.tick::<HoverGame>(&state, &mut inputs);
    assert_eq!(cues, vec![ui::UiCue::Hover(btn_id)]);
    assert_eq!(ui.host().view().hover(), Some(btn_id));

    // Console opens and stays open across multiple frames: clear_pointer must suppress hover so
    // neither UiCue::Hover spam nor view.hover strobing occurs.
    for frame in 0..5 {
        ui.ingest(&[], viewport);
        ui.clear_pointer();
        let mut tick_inputs = Inputs::default();
        let open_cues = ui.tick::<HoverGame>(&state, &mut tick_inputs);
        assert!(
            open_cues.is_empty(),
            "frame {frame} emitted hover cues while pointer was suppressed: {open_cues:?}"
        );
        assert_eq!(
            ui.host().view().hover(),
            None,
            "frame {frame} must keep view.hover cleared while pointer is suppressed"
        );
    }

    // Console closes: next frame's ingest without clear_pointer resumes hover cleanly.
    ui.ingest(&[], viewport);
    let mut after_inputs = Inputs::default();
    let resumed_cues = ui.tick::<HoverGame>(&state, &mut after_inputs);
    assert_eq!(resumed_cues, vec![ui::UiCue::Hover(btn_id)]);
    assert_eq!(ui.host().view().hover(), Some(btn_id));
}
