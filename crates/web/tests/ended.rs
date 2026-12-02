//! `status` reports the game's end, read from the events a step emits, and forgets it when Space restarts the game.

use app::game_cmd::{Common, session_at};
use game::{Event, Inputs, buttons};
use web::{EndWatch, Ended};

const LANTERN: &str = include_str!("../../lantern/lantern.json");

fn start_pressed() -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0].buttons |= buttons::START;
    inputs
}

#[test]
fn the_status_json_reports_no_end_as_null_and_an_end_as_kind_id_and_tick() {
    assert_eq!(
        web::status_json_with_end(12, "0123456789abcdef", None, None),
        r#"{"tick":12,"hash":"0123456789abcdef","checkpoint":null,"ended":null}"#
    );
    let ended = Ended {
        kind: "escaped",
        id: 0,
        tick: 450,
    };
    assert_eq!(
        web::status_json_with_end(
            700,
            "ffffffffffffffff",
            Some("e8aecd14507a9b7f"),
            Some(ended)
        ),
        r#"{"tick":700,"hash":"ffffffffffffffff","checkpoint":"e8aecd14507a9b7f","ended":{"kind":"escaped","id":0,"tick":450}}"#
    );
    assert!(web::status().contains("\"ended\":null"));
}

#[test]
fn only_end_events_end_the_game() {
    let mut watch = EndWatch::default();
    let noise = Event {
        kind: "noise",
        id: 3,
        value: 0,
    };
    watch.after_step(&Inputs::default(), &[noise], 5);
    assert_eq!(watch.ended(), None);
    for kind in ["caught", "escaped", "win"] {
        let mut watch = EndWatch::default();
        let end = Event {
            kind,
            id: 1,
            value: 7,
        };
        watch.after_step(&Inputs::default(), &[noise, end], 9);
        assert_eq!(
            watch.ended(),
            Some(Ended {
                kind,
                id: 1,
                tick: 9
            })
        );
    }
}

#[test]
fn space_after_the_end_clears_it_and_the_next_round_counts_its_own_ticks() {
    let common = Common {
        sets: vec!["/bot=true".into()],
        ..Common::default()
    };
    let mut session = session_at::<lantern::Lantern>(LANTERN, &common, 0).unwrap();
    let mut watch = EndWatch::default();
    // Space while still playing restarts nothing and clears nothing.
    let inputs = start_pressed();
    session.step(&inputs);
    watch.after_step(&inputs, session.events(), session.tick_index());
    assert_eq!(watch.ended(), None);
    for round in 0..2 {
        let mut end_event = None;
        while end_event.is_none() {
            assert!(session.tick_index() < 5000, "round {round} never ended");
            session.step(&Inputs::default());
            watch.after_step(&Inputs::default(), session.events(), session.tick_index());
            end_event = session
                .events()
                .iter()
                .copied()
                .find(|e| e.kind == "caught" || e.kind == "escaped");
        }
        let e = end_event.unwrap();
        // Lantern's end event carries the round's own tick count, which the watch counts the same way.
        let tick = u32::try_from(e.value).unwrap();
        let ended = Ended {
            kind: e.kind,
            id: e.id,
            tick,
        };
        assert_eq!(watch.ended(), Some(ended), "round {round}");
        // Ended stays while the game waits.
        session.step(&Inputs::default());
        watch.after_step(&Inputs::default(), session.events(), session.tick_index());
        assert_eq!(watch.ended(), Some(ended), "round {round}");
        session.step(&inputs);
        watch.after_step(&inputs, session.events(), session.tick_index());
        assert_eq!(watch.ended(), None, "round {round}");
    }
}
