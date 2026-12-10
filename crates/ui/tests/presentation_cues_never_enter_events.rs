//! Conformance test 37 of the UI toolkit contract (Fixed rule 20): the resolver's presentation cues (hover, a drag
//! starting, a rejected drop, scrolling) go to the host's audio through the theme's cue table, here a test sink,
//! and never into `Session::events`; accepted actions emit exactly rule 5's simulation events, the same as a run
//! of the recorded input with no host at all.

mod support;

use fixed::{Fx, Vec2Fx};
use game::mouse_buttons::LEFT;
use game::session::Session;
use game::{Event, Inputs, UiAction, UiTree, WidgetId};
use locale::{Catalog, Locale};
use support::*;
use ui::{CueSink, Resolver, Strings, Theme, UiCue, UiEnv, UiPointer, UiView, layout, play_cues};

/// A test audio sink: the sounds played, in order.
#[derive(Default)]
struct Heard(Vec<String>);

impl CueSink for Heard {
    fn play(&mut self, sound: &str) {
        self.0.push(sound.to_string());
    }
}

struct Host {
    session: Session<Showcase>,
    resolver: Resolver,
    view: UiView,
    catalog: Catalog,
    theme: Theme,
    heard: Heard,
    cues: Vec<UiCue>,
    /// Each tick's simulation events.
    events: Vec<Vec<Event>>,
}

impl Host {
    fn new(theme: Theme) -> Host {
        let en = Locale::parse("en").unwrap();
        let mut catalog = Catalog::new(en.clone());
        catalog.load(en, "en.json", STRINGS_EN).unwrap();
        Host {
            session: new_session(),
            resolver: Resolver::new(),
            view: UiView::new(),
            catalog,
            theme,
            heard: Heard::default(),
            cues: Vec::new(),
            events: Vec::new(),
        }
    }

    fn laid(&self) -> (UiTree, ui::Layout) {
        let tree = UiTree::of::<Showcase>(self.session.state());
        let env = UiEnv::headless();
        let strings = Strings::new(Some(&self.catalog), &env.locale);
        let (out, _) = layout(&tree, &self.theme, &env, &strings, &self.view, None);
        (tree, out)
    }

    fn centre(&self, id: WidgetId) -> [i32; 2] {
        let [x, y, w, h] = self.laid().1.rect(id).unwrap().to_px();
        [x + w / 2, y + h / 2]
    }

    fn mouse(&mut self, p: [i32; 2], buttons: u8, wheel: i16) {
        let pointer = UiPointer {
            pos: Some(Vec2Fx::new(Fx(p[0] << 16), Fx(p[1] << 16))),
            buttons,
            wheel,
        };
        self.tick(pointer, None);
    }

    /// One tick with an agent's action and no pointer.
    fn act(&mut self, action: UiAction) {
        self.tick(UiPointer::default(), Some(action));
    }

    fn tick(&mut self, pointer: UiPointer, ui: Option<UiAction>) {
        let (tree, out) = self.laid();
        let mut inputs = Inputs {
            ui,
            ..Inputs::default()
        };
        let env = UiEnv::headless();
        let cues = self.resolver.resolve(
            &tree,
            &out,
            &env,
            &mut self.view,
            pointer,
            &[],
            &[],
            &mut inputs,
        );
        play_cues(&self.theme, &cues, &mut self.heard);
        self.cues.extend(cues);
        self.session.step(&inputs);
        self.events.push(self.session.events().to_vec());
    }

    fn click(&mut self, id: WidgetId) {
        let p = self.centre(id);
        self.mouse(p, 0, 0);
        self.mouse(p, LEFT, 0);
        self.mouse(p, 0, 0);
    }

    fn drag(&mut self, from: WidgetId, to: WidgetId) {
        let (a, b) = (self.centre(from), self.centre(to));
        self.mouse(a, LEFT, 0);
        self.mouse([a[0] + 10, a[1]], LEFT, 0);
        self.mouse(b, LEFT, 0);
        self.mouse(b, 0, 0);
    }
}

/// Every simulation event kind rule 5 names.
const RULE_5: [&str; 10] = [
    "ui.focus",
    "ui.activate",
    "ui.alternate",
    "ui.change",
    "ui.pick",
    "ui.move",
    "ui.put_down",
    "ui.edit",
    "ui.text",
    "ui.back",
];

fn walk(theme: Theme) -> Host {
    let mut host = Host::new(theme);
    host.click(INVENTORY);
    host.drag(bag_slot(0), HAND);
    host.drag(bag_slot(2), HAND);
    let gem = host.centre(bag_slot(5));
    host.mouse(gem, 0, 0);
    host.act(UiAction::Back);
    host.act(UiAction::Activate(SETTINGS));
    host.act(UiAction::Set(TABS, 2));
    let list = host.centre(CONTROLS);
    host.mouse(list, 0, -1);
    host.mouse(list, 0, 2);
    host
}

#[test]
fn cues_reach_the_sink_by_the_theme_and_never_the_events() {
    let host = walk(Theme::default());
    let kinds = |c: &UiCue| match c {
        UiCue::Hover(_) => 0,
        UiCue::DragStart(_) => 1,
        UiCue::DropRejected(_) => 2,
        UiCue::Scroll(_) => 3,
    };
    let mut seen = [0; 4];
    for c in &host.cues {
        seen[kinds(c)] += 1;
    }
    assert!(
        seen.iter().all(|&n| n > 0),
        "every kind of cue happened: {seen:?}"
    );
    assert!(host.cues.contains(&UiCue::DropRejected(bag_slot(2))));
    let names = ["ui.hover", "ui.drag_start", "ui.drop_rejected", "ui.scroll"];
    let want: Vec<&str> = host.cues.iter().map(|c| names[kinds(c)]).collect();
    assert_eq!(host.heard.0, want);
    for c in &host.cues {
        assert_eq!(Theme::default().cue_sound(*c), Some(names[kinds(c)]));
    }

    let all: Vec<&Event> = host.events.iter().flatten().collect();
    assert!(all.iter().all(|e| RULE_5.contains(&e.kind)), "{all:?}");
    assert!(all.iter().all(|e| !names.contains(&e.kind)));
    let activate = |id: WidgetId| Event {
        kind: "ui.activate",
        id: id.0,
        value: 0,
    };
    assert!(all.contains(&&activate(INVENTORY)) && all.contains(&&activate(SETTINGS)));
    let change = Event {
        kind: "ui.change",
        id: TABS.0,
        value: 2,
    };
    assert!(all.contains(&&change));
    let moved = Event {
        kind: "ui.move",
        id: HAND.0,
        value: 0,
    };
    assert_eq!(
        all.iter().filter(|e| ***e == moved).count(),
        1,
        "one drop was taken"
    );
    for (tick, events) in host.events.iter().enumerate() {
        assert!(
            events.len() <= 1,
            "tick {tick}: one event per action: {events:?}"
        );
    }
}

#[test]
fn the_recorded_input_alone_gives_the_same_events() {
    let host = walk(Theme::default());
    let record = host.session.record();
    let mut plain = new_session();
    let mut events = Vec::new();
    for inputs in &record.inputs {
        plain.step(inputs);
        events.push(plain.events().to_vec());
    }
    assert_eq!(events, host.events);
    assert_eq!(plain.hash(), host.session.hash());
}

#[test]
fn a_theme_names_its_own_cue_sounds() {
    let json = r#"{ "cues": { "hover": "tick", "drop_rejected": "buzz" } }"#;
    let theme = Theme::from_json("cues.json", json, None).unwrap();
    let id = WidgetId::of("x", 0);
    assert_eq!(theme.cue_sound(UiCue::Hover(id)), Some("tick"));
    assert_eq!(theme.cue_sound(UiCue::DropRejected(id)), Some("buzz"));
    assert_eq!(theme.cue_sound(UiCue::Scroll(id)), None);
    let mut heard = Heard::default();
    play_cues(
        &theme,
        &[UiCue::Scroll(id), UiCue::Hover(id), UiCue::DragStart(id)],
        &mut heard,
    );
    assert_eq!(heard.0, ["tick"]);

    let bad = r#"{ "cues": { "hum": "x" } }"#;
    let e = Theme::from_json("bad.json", bad, None).unwrap_err();
    assert_eq!(e.pointer, "/cues/hum");
    assert_eq!((e.line, e.column), (Some(1), Some(13)));
}
