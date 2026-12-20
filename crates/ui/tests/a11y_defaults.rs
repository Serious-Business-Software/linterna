use game::a11y::A11yRole;
use game::widget::{Role, Widget};
use locale::{Catalog, Locale};
use ui::Strings;
use ui::a11y::{default_role, fallback_text};

#[test]
fn default_role_maps_every_widget_role_and_honors_overrides() {
    assert_eq!(
        default_role(&Widget::new(Role::Screen)),
        Some(A11yRole::Region)
    );
    assert_eq!(
        default_role(&Widget::new(Role::Modal)),
        Some(A11yRole::Dialog)
    );
    assert_eq!(default_role(&Widget::new(Role::Row)), Some(A11yRole::Group));
    assert_eq!(
        default_role(&Widget::new(Role::Column)),
        Some(A11yRole::Group)
    );
    assert_eq!(
        default_role(&Widget::new(Role::Stack)),
        Some(A11yRole::Group)
    );
    assert_eq!(default_role(&Widget::new(Role::Grid)), Some(A11yRole::Grid));
    assert_eq!(
        default_role(&Widget::new(Role::Scroll)),
        Some(A11yRole::ScrollView)
    );
    assert_eq!(default_role(&Widget::new(Role::List)), Some(A11yRole::List));
    assert_eq!(
        default_role(&Widget::new(Role::Label)),
        Some(A11yRole::Label)
    );
    let mut heading = Widget::new(Role::Label);
    heading.class = Some("heading");
    assert_eq!(default_role(&heading), Some(A11yRole::Heading));
    heading.class = Some("title");
    assert_eq!(default_role(&heading), Some(A11yRole::Heading));
    assert_eq!(
        default_role(&Widget::new(Role::Rich)),
        Some(A11yRole::Label)
    );
    assert_eq!(
        default_role(&Widget::new(Role::Image)),
        Some(A11yRole::Image)
    );
    assert_eq!(default_role(&Widget::new(Role::Spacer)), None);
    assert_eq!(
        default_role(&Widget::new(Role::Button)),
        Some(A11yRole::Button)
    );
    assert_eq!(
        default_role(&Widget::new(Role::Toggle)),
        Some(A11yRole::CheckBox)
    );
    assert_eq!(
        default_role(&Widget::new(Role::Slider)),
        Some(A11yRole::Slider)
    );
    assert_eq!(
        default_role(&Widget::new(Role::Progress)),
        Some(A11yRole::ProgressIndicator)
    );
    assert_eq!(
        default_role(&Widget::new(Role::Tabs)),
        Some(A11yRole::TabList)
    );
    assert_eq!(
        default_role(&Widget::new(Role::Slot)),
        Some(A11yRole::GridCell)
    );
    assert_eq!(
        default_role(&Widget::new(Role::TextField)),
        Some(A11yRole::TextInput)
    );
    assert_eq!(
        default_role(&Widget::new(Role::Element)),
        Some(A11yRole::Button)
    );

    let mut custom = Widget::new(Role::Element);
    custom.a11y_role = Some(A11yRole::GridCell);
    assert_eq!(default_role(&custom), Some(A11yRole::GridCell));
}

#[test]
fn fallback_text_uses_catalog_or_english_without_missing_warnings() {
    let en = Locale::parse("en").unwrap();
    let strings = Strings::new(None, &en);
    assert_eq!(fallback_text(&strings, "a11y.default.dialog"), "Dialog");
    assert_eq!(fallback_text(&strings, "a11y.default.button"), "Button");
    assert_eq!(fallback_text(&strings, "a11y.default.toggle"), "Toggle");
    assert_eq!(fallback_text(&strings, "a11y.default.slider"), "Slider");
    assert_eq!(fallback_text(&strings, "a11y.default.progress"), "Progress");
    assert_eq!(fallback_text(&strings, "a11y.default.tabs"), "Tabs");
    assert_eq!(fallback_text(&strings, "a11y.default.slot"), "Slot");
    assert_eq!(
        fallback_text(&strings, "a11y.default.empty_slot"),
        "Empty slot"
    );
    assert_eq!(
        fallback_text(&strings, "a11y.default.text_field"),
        "Text field"
    );
    assert_eq!(fallback_text(&strings, "a11y.default.element"), "Element");
    assert_eq!(fallback_text(&strings, "a11y.state.held"), "Held");
    assert!(strings.missing().is_empty());

    let es = Locale::parse("es").unwrap();
    let mut cat = Catalog::new(es.clone());
    cat.load(es.clone(), "es.json", r#"{"a11y.default.button": "Boton"}"#)
        .unwrap();
    let strings_es = Strings::new(Some(&cat), &es);
    assert_eq!(fallback_text(&strings_es, "a11y.default.button"), "Boton");
    assert_eq!(fallback_text(&strings_es, "a11y.default.dialog"), "Dialog");
    assert!(strings_es.missing().is_empty());
}
