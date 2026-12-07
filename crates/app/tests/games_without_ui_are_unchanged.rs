//! Conformance test 8 of the UI toolkit contract: every registered game declares no UI, so its hashes, events,
//! replays and draw lists match the parent commit exactly, and a UI action sent to it is rejected as `NoTree` and
//! recorded as nothing.

use app::registry::agent_registry_with_previews;
use game::widget::Rejection;
use game::{DrawList, Inputs, UiAction, UiText, WidgetId};

/// FNV-1a 64 digests of 240 scripted ticks (seed 7, default config): every hash, every tick's events and the
/// final draw list, computed on the commit below the UI toolkit (Garland's last step); every game is unchanged by the UI steps.
const PARENT: [(&str, u64); 11] = [
    ("pong", 0x3d89e2d2299a0d41),
    ("lantern", 0xe5a50715a704431b),
    ("survival", 0x72dced792804e743),
    ("particles", 0x3d6e68256f52a825),
    ("physics-fixture", 0x465fa88d40ac02a8),
    ("dodge", 0x42d1eeac30b3c593),
    ("platformer", 0x9133500cc3006514),
    ("popfall", 0x2fbfde3874e17d75),
    ("warren", 0xc6b33b7ae329310a),
    // Wickwood's backgrounds cover every screen shape since F-158, which adds tiles to its draw list.
    ("wickwood", 0xa7276de130ddcaad),
    ("garland", 0x795e8c86f070873b),
];

fn fnv(h: &mut u64, s: &str) {
    for b in s.bytes() {
        *h = (*h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
    }
}

fn script(tick: u32) -> Inputs {
    let mut i = Inputs::default();
    i.players[0].axis = [
        [1, 0, -1, 0][(tick / 15 % 4) as usize],
        [0, 1, 0, -1][(tick / 20 % 4) as usize],
    ];
    i.players[0].buttons = [0, 1, 0, 2, 0, 4, 1, 0][(tick / 10 % 8) as usize];
    i
}

/// A different UI action each tick, none of which any of these games can take.
fn with_ui(tick: u32) -> Inputs {
    let id = WidgetId::of("menu.play", tick);
    let action = match tick % 5 {
        0 => UiAction::Activate(id),
        1 => UiAction::Back,
        2 => UiAction::Set(id, tick as i32),
        3 => UiAction::Move {
            from: id,
            to: WidgetId(0),
        },
        _ => UiAction::Text {
            field: id,
            chunk: UiText::new("hi").unwrap(),
            last: true,
        },
    };
    Inputs {
        ui: Some(action),
        ..script(tick)
    }
}

#[test]
fn games_match_the_parent_and_reject_every_ui_action() {
    let registry = agent_registry_with_previews();
    let names: Vec<&str> = registry.entries.iter().map(|e| e.name).collect();
    let parent: Vec<&str> = PARENT.iter().map(|(n, _)| *n).collect();
    assert_eq!(names, parent, "the registered games changed");
    for (entry, (name, want)) in registry.entries.iter().zip(PARENT) {
        let config: serde_json::Value = serde_json::from_str(entry.default_config).unwrap();
        let mut plain = (entry.open)(config.clone(), 7).unwrap();
        let mut acted = (entry.open)(config, 7).unwrap();
        assert!(plain.ui_tree().is_empty(), "{name} declares a UI");
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        for tick in 0..240 {
            let hash = plain.step(&script(tick));
            fnv(&mut h, &hash.to_hex());
            fnv(&mut h, &format!("{:?}", plain.last_events()));
            assert_eq!(plain.ui_rejection(), None, "{name} tick {tick}");
            assert_eq!(acted.step(&with_ui(tick)), hash, "{name} tick {tick}");
            assert_eq!(
                acted.last_events(),
                plain.last_events(),
                "{name} tick {tick}"
            );
            assert_eq!(
                acted.ui_rejection(),
                Some(Rejection::NoTree),
                "{name} tick {tick}"
            );
        }
        let (mut a, mut b) = (DrawList::default(), DrawList::default());
        plain.draw(&mut a);
        acted.draw(&mut b);
        fnv(&mut h, &format!("{a:?}"));
        assert_eq!(
            format!("{a:?}"),
            format!("{b:?}"),
            "{name} draws differently"
        );
        assert_eq!(h, want, "{name} differs from the parent commit");
        let replay = serde_json::to_string(&plain.record()).unwrap();
        assert_eq!(
            serde_json::to_string(&acted.record()).unwrap(),
            replay,
            "{name}"
        );
        assert!(!replay.contains("\"ui\""), "{name} records a ui field");
    }
}
