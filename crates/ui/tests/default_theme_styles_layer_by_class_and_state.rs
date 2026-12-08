//! The default theme's styles (Clarifications, default theme metrics): leaf controls carry the frozen padding and
//! containers none, and a role's style, its class, the role with the class and the state layer in that order, in
//! both contrasts.

use game::Rgba;
use game::widget::Role;
use ui::{Contrast, Theme, WidgetState};

#[test]
fn default_control_padding_is_the_frozen_metrics() {
    let theme = Theme::default();
    let pad = |role: Role| {
        theme
            .style(role, None, WidgetState::Normal, Contrast::Normal)
            .padding
    };
    assert_eq!(pad(Role::Button), [12, 24, 12, 24]);
    assert_eq!(pad(Role::Toggle), [8, 8, 8, 8]);
    assert_eq!(pad(Role::Slider), [8, 8, 8, 8]);
    assert_eq!(pad(Role::TextField), [12, 12, 12, 12]);
    for role in [
        Role::Label,
        Role::Rich,
        Role::Image,
        Role::Progress,
        Role::Tabs,
        Role::Slot,
    ] {
        assert_eq!(pad(role), [0; 4], "{role:?}");
    }
    for role in [
        Role::Screen,
        Role::Row,
        Role::Column,
        Role::Grid,
        Role::List,
        Role::Modal,
    ] {
        assert_eq!(
            pad(role),
            [0; 4],
            "{role:?} takes padding only from the widget"
        );
    }
    let tip = theme.style_for("tooltip", None, WidgetState::Normal, Contrast::Normal);
    assert_eq!(tip.padding, [8, 12, 8, 12]);
    for contrast in [Contrast::Normal, Contrast::High] {
        for state in WidgetState::ALL {
            let s = theme.style(Role::Button, Some("danger"), state, contrast);
            assert_eq!(s.padding, [12, 24, 12, 24], "{state:?} {contrast:?}");
        }
    }
}

#[test]
fn classes_and_states_layer_over_the_role() {
    let theme = Theme::default();
    let c = |name: &str, contrast| theme.color(name, contrast).unwrap();
    let n = Contrast::Normal;
    let button = theme.style(Role::Button, None, WidgetState::Normal, n);
    assert_eq!(button.fill, Some(c("control", n)));
    assert_eq!(
        (button.border, button.border_width),
        (Some(c("edge", n)), 2)
    );
    let danger = theme.style(Role::Button, Some("danger"), WidgetState::Normal, n);
    assert_eq!(danger.fill, Some(c("danger", n)));
    let focused = theme.style(Role::Button, Some("danger"), WidgetState::Focused, n);
    assert_eq!(
        (focused.fill, focused.border_width),
        (Some(c("danger_hover", n)), 3)
    );
    let off = theme.style(Role::Button, None, WidgetState::Disabled, n);
    assert_eq!(off.text, c("disabled_text", n));
    let panel = theme.style(Role::Column, Some("panel"), WidgetState::Normal, n);
    assert_eq!(panel.fill, Some(c("panel", n)));
    let high = theme.style(
        Role::Column,
        Some("panel"),
        WidgetState::Normal,
        Contrast::High,
    );
    assert_eq!(high.fill, Some(Rgba::new(0, 0, 0, 255)));
    assert_eq!(high.border, Some(Rgba::new(255, 255, 255, 255)));
    assert_eq!(
        theme.focus_color(Contrast::High),
        Rgba::new(255, 255, 0, 255)
    );
    assert_eq!(
        theme.color("#11223380", n),
        Some(Rgba::new(0x11, 0x22, 0x33, 0x80))
    );
    assert_eq!(theme.color("nope", n), None);
}
