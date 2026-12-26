//! Where a touch reaches a text field (HG-6), so that the page can focus its own field while the browser still reports
//! the touch: iOS brings up its keyboard at no other time.

use game::widget::{Anchor, Place, Size};
use game::{ConfigError, Game, Inputs, StateHasher, TickCtx, UiTree, WidgetId};
use runtime::runner_ui::RunnerUi;
use web::text::on_text_area;

/// Its state is whether a dialog without a field covers the form.
struct Form;

impl Game for Form {
    type Config = ();
    type State = bool;
    const NAME: &'static str = "Form";
    const TICK_RATE: u32 = 60;
    fn init(_: &(), _: u32) -> Result<bool, ConfigError> {
        Ok(false)
    }
    fn tick(_: &mut bool, _: &Inputs, _: &mut TickCtx) {}
    fn hash(state: &bool, h: &mut StateHasher) {
        h.write_i32(i32::from(*state));
    }
    fn ui(covered: &bool, ui: &mut UiTree) {
        let place = Place::screen(Anchor::TopLeft).offset(100, 200);
        ui.screen(WidgetId::of("form", 0), place, |n| {
            n.text_field(WidgetId::of("name", 0), "", 12)
                .width(Size::Px(400))
                .height(Size::Px(100));
        });
        if *covered {
            let place = Place::screen(Anchor::Center);
            ui.modal(WidgetId::of("sure", 0), place, |n| {
                n.button(WidgetId::of("yes", 0), "Yes");
            });
        }
    }
}

fn areas(covered: bool) -> Vec<[f32; 4]> {
    let env = ui::UiEnv::headless();
    // The drawable is as wide as the screen and has a bar of 90 pixels above and below it.
    let drawable = [1280, 900];
    let mut ui = RunnerUi::new(ui::Host::new(ui::Theme::default(), None, env, 60), drawable);
    ui.ingest(&[], drawable);
    ui.frame::<Form>(&covered, 16);
    ui.text_areas::<Form>(&covered)
}

#[test]
fn the_area_is_the_fields_on_the_drawable_unless_a_dialog_covers_it() {
    assert_eq!(areas(false), [[100., 290., 500., 390.]]);
    assert_eq!(areas(true), [[0.; 4]; 0]);
}

#[test]
fn a_finger_is_measured_on_the_page() {
    let areas = areas(false);
    // The canvas takes half as many page pixels as it draws.
    let on = |at| on_text_area(at, [640., 450.], [1280, 900], &areas);
    assert!(on([51., 146.]) && on([249., 194.]));
    assert!(!on([49., 146.]) && !on([251., 150.]) && !on([100., 196.]));
    assert!(!on_text_area([51., 146.], [640., 450.], [1280, 900], &[]));
}
