//! What the screen that adjusts the touch controls draws (TC-6).

use game::platform::TouchMode;
use game::touch_controls::TouchLayout;
use game::{DrawItem, DrawList, FillShape, Screen, Space};
use runtime::input::{TouchEditor, TouchPhase};

fn editor(mode: TouchMode, screen: Screen) -> TouchEditor {
    TouchEditor::new(mode, TouchLayout::default(), screen, screen.frame_view())
}

fn drawn(editor: &TouchEditor, word: &dyn Fn(&str) -> Option<String>) -> DrawList {
    let mut out = DrawList::default();
    editor.draw(word, &mut out);
    out
}

fn texts(list: &DrawList) -> Vec<String> {
    let text = |item: &DrawItem| match item {
        DrawItem::Text { text, .. } => Some(text.clone()),
        _ => None,
    };
    list.items()
        .iter()
        .filter_map(|(_, _, i)| text(i))
        .collect()
}

fn discs(list: &DrawList) -> usize {
    let disc = |item: &DrawItem| {
        let ellipse = FillShape::Ellipse;
        matches!(item, DrawItem::Fill { shape, .. } if *shape == ellipse)
    };
    list.items().iter().filter(|(_, _, i)| disc(i)).count()
}

const BUTTONS: [&str; 8] = [
    "Touch controls",
    "Smaller",
    "Bigger",
    "Swap sides",
    "Fainter",
    "Clearer",
    "Reset",
    "Done",
];

#[test]
fn every_control_of_a_mode_has_a_disc_with_its_name() {
    let cases = [
        (TouchMode::Controls, vec!["Move 100%", "Action", "Start"]),
        (
            TouchMode::DualControls,
            vec!["Move 100%", "Action", "Second", "Pause"],
        ),
        (TouchMode::Pinball, vec!["Pause 100%", "Launch", "Nudge"]),
    ];
    for (mode, names) in cases {
        let list = drawn(&editor(mode, Screen::LANDSCAPE), &|_| None);
        assert_eq!(discs(&list), names.len(), "{mode:?}");
        assert_eq!(texts(&list), [names, BUTTONS.to_vec()].concat(), "{mode:?}");
        let spaces = (0..list.items().len()).map(|i| list.space(i));
        assert!(spaces.into_iter().all(|space| space == Space::Screen));
        assert!(list.duplicate_ids().is_empty());
    }
}

#[test]
fn a_games_own_words_are_used_where_it_has_them() {
    let word = |key: &str| (key == "linterna.touch.done").then(|| "Fertig".to_owned());
    let mut editor = editor(TouchMode::Controls, Screen::LANDSCAPE);
    editor.contact(1, TouchPhase::Start, [1160., 600.]);
    let shown = texts(&drawn(&editor, &word));
    assert_eq!(shown.last().map(String::as_str), Some("Fertig"));
    assert_eq!(shown[..3], ["Move", "Action 100%", "Start"]);
}

#[test]
fn long_words_shrink_to_stay_in_their_button() {
    let long = "Bedienelemente vertauschen";
    let word = |key: &str| (key == "linterna.touch.swap").then(|| long.to_owned());
    for screen in [Screen::LANDSCAPE, Screen::PORTRAIT, Screen::new(640, 360)] {
        let list = drawn(&editor(TouchMode::Controls, screen), &word);
        let width = list.items().iter().find_map(|(_, _, item)| match item {
            DrawItem::Text { text, font, px, .. } if text == long => {
                font.measure_scaled(*px, text).map(|[w, _]| w)
            }
            _ => None,
        });
        assert!(width.is_some_and(|w| w <= fixed::Fx::from_int(200)));
    }
}
