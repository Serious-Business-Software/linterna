//! DG-3b1: metrics and heat-map positions are extracted during the run as contract rule 10 says (test 9).

use goals::conformance::{Corridor, CorridorBot, CorridorConfig};
use goals::metrics::{UNMAPPED, category_name, position_at, record_run};
use goals::{GoalsFile, ResolvedFile, play, resolve};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn file() -> ResolvedFile {
    let v = json!({
        "version": 1,
        "game": "corridor",
        "seed": 7,
        "players": [{ "slot": 0, "bot": "corridor-runner" }],
        "profiles": { "novice": "novice" },
        "run": { "stops": [{ "event": { "kind": "died" } }, { "event": { "kind": "cleared" } }],
                 "max_seconds": 30, "check_every": 10 },
        "metrics": {
            "a_clear": { "time_to": { "event": { "kind": "cleared" } } },
            "b_death": { "time_to": { "event": { "kind": "died" } } },
            "c_far": { "time_to": { "condition": "/x >= 101" } },
            "d_jumps": { "count": { "kind": "jumped" } },
            "e_x": { "final": "/x" },
            "f_missing": { "final": "/nope" },
            "g_stop": "stopped_by",
            "h_cause": { "category": { "event": "died", "field": "value", "names": { "pit": 1 } } },
            "i_last_jump": { "category": { "event": "jumped", "field": "id", "names": { "first": 0 } } },
            "j_progress": { "progress": "/x" }
        },
        "goals": [
            { "name": "g", "profile": "novice", "metric": "a_clear", "stat": { "percentile": 50 },
              "target": { "at_most": 20 }, "unit": "seconds" }
        ],
        "report": { "heat_maps": [
            { "name": "deaths", "event": { "kind": "died" }, "cell": "25" },
            { "name": "clears", "event": { "kind": "cleared" }, "pointer": "/pos", "cell": "25" },
            { "name": "clears_unmapped", "event": { "kind": "cleared" }, "cell": "25" }
        ] }
    });
    let f: GoalsFile = serde_json::from_value(v).unwrap();
    let config = serde_json::to_value(CorridorConfig::default()).unwrap();
    resolve(f, 60, config, &|_| Ok(())).unwrap()
}

/// One tick as an observer saw it: the tick index, its events (kind, id, value), `x` and `pos`.
type Tick = (u32, Vec<(&'static str, u32, i32)>, i32, [i32; 2]);

/// What a plain observer of the same run saw, tick by tick.
struct Seen {
    ticks: Vec<Tick>,
    hazards: Vec<(i32, i32)>,
}

fn watch(f: &ResolvedFile, config: &Value, run: u32) -> Seen {
    let mut seen = Seen {
        ticks: Vec::new(),
        hazards: Vec::new(),
    };
    play::<Corridor, CorridorBot>(f, config, 0, run, false, &mut |s, _| {
        let events = s.events().iter().map(|e| (e.kind, e.id, e.value)).collect();
        let st = s.state();
        seen.hazards = st.hazards.clone();
        seen.ticks.push((s.tick_index(), events, st.x, st.pos));
        Ok(())
    })
    .unwrap();
    seen
}

fn first(seen: &Seen, kind: &str) -> Option<i64> {
    seen.ticks
        .iter()
        .find(|t| t.1.iter().any(|e| e.0 == kind))
        .map(|t| i64::from(t.0))
}

fn last(seen: &Seen, kind: &str, id: bool) -> Option<i64> {
    let all = seen.ticks.iter().flat_map(|t| t.1.iter());
    let mut all = all.filter(|e| e.0 == kind);
    all.next_back()
        .map(|e| if id { i64::from(e.1) } else { i64::from(e.2) })
}

#[test]
fn metrics_extract_as_specified() {
    let f = file();
    let config = json!({ "window": 40, "length": 400, "panic_seeds": [] });
    let (mut died, mut cleared) = (0, 0);
    for run in 0..40 {
        let seen = watch(&f, &config, run);
        let (record, replay) =
            record_run::<Corridor, CorridorBot>(&f, &config, 3, 0, run, false).unwrap();
        assert!(replay.is_none());
        assert_eq!(record.candidate, 3);
        assert_eq!(record.run, run);
        let end = seen.ticks.last().unwrap();
        assert_eq!(record.ticks, end.0);
        let far = seen
            .ticks
            .iter()
            .find(|t| t.0 % 10 == 0 && t.2 >= 101)
            .map(|t| i64::from(t.0));
        let x = Some(i64::from(end.2));
        let expected = vec![
            first(&seen, "cleared"),
            first(&seen, "died"),
            far,
            Some(
                seen.ticks
                    .iter()
                    .flat_map(|t| t.1.iter())
                    .filter(|e| e.0 == "jumped")
                    .count() as i64,
            ),
            x,
            None,
            Some(i64::from(record.stopped_by)),
            last(&seen, "died", false),
            last(&seen, "jumped", true),
            x,
        ];
        assert_eq!(record.metrics, expected, "run {run}");
        assert_eq!(record.progress, x);
        let mut positions = Vec::new();
        for (_, events, _, pos) in &seen.ticks {
            for e in events {
                match e.0 {
                    "died" => {
                        let place = i64::from(seen.hazards[e.1 as usize].0);
                        positions.push((0, [place * 65536, 0]));
                    }
                    "cleared" => {
                        positions.push((1, [i64::from(pos[0]) * 65536, i64::from(pos[1]) * 65536]));
                        positions.push((2, UNMAPPED));
                    }
                    _ => {}
                }
            }
        }
        assert_eq!(record.positions, positions, "run {run}");
        match record.stopped_by {
            0 => {
                died += 1;
                assert_eq!(
                    record.metrics[0], None,
                    "a death leaves time-to-clear censored"
                );
            }
            1 => cleared += 1,
            _ => {}
        }
        assert!(
            far.is_none_or(|t| t % 10 == 0),
            "conditions are checked every 10 ticks"
        );
    }
    assert!(died > 0 && cleared > 0, "died {died}, cleared {cleared}");
    let again = record_run::<Corridor, CorridorBot>(&f, &config, 3, 0, 5, true).unwrap();
    assert_eq!(
        again.0,
        record_run::<Corridor, CorridorBot>(&f, &config, 3, 0, 5, false)
            .unwrap()
            .0
    );
    assert!(again.1.is_some(), "a recorded run returns its replay");
}

#[test]
fn categories_and_pointer_positions() {
    let names: BTreeMap<String, i64> = [("pit".to_string(), 1), ("spike".to_string(), 2)].into();
    assert_eq!(category_name(&names, 2), "spike");
    assert_eq!(category_name(&names, 9), "other:9");
    assert_eq!(category_name(&names, -3), "other:-3");
    let state = json!({
        "p": { "chunk": [1, -1], "local": [5, 6] },
        "q": [3, -4],
        "r": [1.5, 2],
        "s": [1],
        "t": "x"
    });
    assert_eq!(
        position_at(&state, "/p"),
        Some([(1 << 26) + 5, (-1 << 26) + 6])
    );
    assert_eq!(position_at(&state, "/q"), Some([3 * 65536, -4 * 65536]));
    for missing in ["/r", "/s", "/t", "/nope"] {
        assert_eq!(position_at(&state, missing), None, "{missing}");
    }
}
