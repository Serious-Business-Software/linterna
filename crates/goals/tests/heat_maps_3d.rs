use fixed::{Fx, Rng, WorldPos3};
use game::{ConfigError, Game, Inputs, StateHasher, TickCtx};
use goals::metrics::{Extractor, position_at, record_run};
use goals::{
    Bot, BotSlot, EventMatch, GoalSpec, GoalsFile, HeatMapSpec, Intent, MetricSpec, ProfileRef,
    ReportSpec, RunSpec, Stat, StopSpec, Target, Unit, heat::HeatMap, resolve,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Heat3dState {
    #[serde(with = "game::serde_pos3")]
    pos: WorldPos3,
    ticks: u32,
}

struct Heat3dGame;

impl Game for Heat3dGame {
    const NAME: &'static str = "heat_3d_test";
    const TICK_RATE: u32 = 60;
    type Config = ();
    type State = Heat3dState;

    fn init(_: &(), _: u32) -> Result<Self::State, ConfigError> {
        Ok(Heat3dState {
            pos: WorldPos3::from_units(Fx::from_int(10), Fx::from_int(5), Fx::from_int(-20)),
            ticks: 0,
        })
    }

    fn tick(state: &mut Self::State, _: &Inputs, ctx: &mut TickCtx) {
        let p = match state.ticks {
            0 => WorldPos3::from_units(Fx::from_int(10), Fx::from_int(5), Fx::from_int(-20)),
            1 => WorldPos3::from_units(Fx::from_int(10), Fx::from_int(0), Fx::from_int(-20)),
            _ => WorldPos3::from_units(Fx::from_int(10), Fx::from_int(2), Fx::from_int(-20)),
        };
        state.pos = p;
        if state.ticks < 2 {
            ctx.emit_at_3d("ping", state.ticks, 0, p);
        } else {
            ctx.emit("ptr_ping", state.ticks, 0);
        }
        state.ticks += 1;
    }

    fn hash(state: &Self::State, h: &mut StateHasher) {
        h.write_u32(state.ticks);
    }
}

struct NoopBot;

impl Bot<Heat3dGame> for NoopBot {
    fn start(_: &(), _: &Heat3dState, _: u8) -> Self {
        Self
    }

    fn intent(&mut self, _: &Heat3dState, _: u32, _: &mut Rng) -> Intent {
        Intent::default()
    }
}

#[test]
fn heat_map_projects_3d_events_onto_the_ground() {
    let mut metrics = BTreeMap::new();
    metrics.insert(
        "pings".into(),
        MetricSpec::Count(EventMatch {
            kind: "ping".into(),
            id: None,
            value: None,
        }),
    );
    let file = GoalsFile {
        version: 1,
        game: Heat3dGame::NAME.into(),
        config: None,
        seed: 1,
        players: vec![BotSlot {
            slot: 0,
            bot: "noop".into(),
            profile: None,
        }],
        profiles: BTreeMap::from([("average".into(), ProfileRef::Preset("average".into()))]),
        run: RunSpec {
            stops: vec![StopSpec::Event(EventMatch {
                kind: "ptr_ping".into(),
                id: None,
                value: None,
            })],
            max_seconds: 1,
            check_every: 1,
        },
        metrics,
        goals: vec![GoalSpec {
            name: "pings_seen".into(),
            profile: "average".into(),
            metric: "pings".into(),
            stat: Stat::Mean,
            target: Target::AtLeast(1),
            unit: Unit::Count,
            weight: 1,
        }],
        params: Vec::new(),
        budget: Default::default(),
        report: ReportSpec {
            heat_maps: vec![
                HeatMapSpec {
                    name: "pings_ground".into(),
                    event: EventMatch {
                        kind: "ping".into(),
                        id: None,
                        value: None,
                    },
                    pointer: None,
                    cell: "1".into(),
                    bounds: Some([["0".into(), "0".into()], ["25".into(), "25".into()]]),
                    over_capture: false,
                },
                HeatMapSpec {
                    name: "ptr_ground".into(),
                    event: EventMatch {
                        kind: "ptr_ping".into(),
                        id: None,
                        value: None,
                    },
                    pointer: Some("/pos".into()),
                    cell: "1".into(),
                    bounds: Some([["0".into(), "0".into()], ["25".into(), "25".into()]]),
                    over_capture: false,
                },
            ],
        },
    };
    let resolved = resolve(file, 60, serde_json::Value::Null, &|_| Ok(())).unwrap();
    let (rec, _) =
        record_run::<Heat3dGame, NoopBot>(&resolved, &serde_json::Value::Null, 0, 0, 0, false)
            .unwrap();

    let emitted_hm = HeatMap::build(
        &resolved.file.report.heat_maps[0],
        0,
        std::slice::from_ref(&rec),
    )
    .unwrap();
    let ptr_hm = HeatMap::build(&resolved.file.report.heat_maps[1], 1, &[rec]).unwrap();
    assert_eq!(emitted_hm.total, 2);
    assert_eq!(emitted_hm.max, 2);
    assert_eq!(ptr_hm.total, 1);

    let cell_idx = |hm: &HeatMap| hm.counts.iter().position(|&c| c > 0).unwrap();
    assert_eq!(cell_idx(&emitted_hm), cell_idx(&ptr_hm));
    let expected = [10i64 * 65536, 20i64 * 65536];
    let state_val = serde_json::to_value(Heat3dState {
        pos: WorldPos3::from_units(Fx::from_int(10), Fx::from_int(5), Fx::from_int(-20)),
        ticks: 0,
    })
    .unwrap();
    assert_eq!(position_at(&state_val, "/pos"), Some(expected));
    let _ = Extractor::new(&resolved).unwrap();
}
