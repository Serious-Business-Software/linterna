//! Drawing reads the device's achievements and high scores through `Game::draw_with` (Q-8), so a game can show its
//! table and its list. A tick never gets the record (`TickCtx` has no way to reach it, and `Session` never holds
//! one), so hashes and replays are the same with a record and without.

use fixed::{Fx, WorldPos};
use game::progress::{Achievement, DrawCtx, NoRecord, Record, ScoreTable};
use game::session::Session;
use game::text::{Align, FontId};
use game::{
    Color, ConfigError, DrawItem, DrawList, Game, Inputs, Shell, ShellPhase, StateHasher, TickCtx,
    View, buttons,
};
use runtime::progress::{MemoryProgress, Progress, ProgressKeeper};

static ACHIEVEMENTS: [Achievement; 2] = [
    Achievement::new("first-win", "First win", "Win a match."),
    Achievement::new("vault", "The vault", "Find the vault.").hidden(),
];
static TABLES: [ScoreTable; 1] = [ScoreTable::new("points", "Points", 3)];

/// Counts ticks, scores every tenth, and draws its high-score table and achievements list from the record.
struct Board;

fn text(out: &mut DrawList, id: u32, text: String) {
    let item = DrawItem::Text {
        pos: WorldPos::from_units(Fx::ZERO, Fx::from_int(id as i32)),
        text,
        font: FontId::DEFAULT,
        px: 16,
        color: Color::White,
        align: Align::Left,
        max_width: None,
        layer: 0,
    };
    out.push(id, false, item);
}

impl Game for Board {
    type Config = u32;
    type State = u32;
    const NAME: &'static str = "board";
    const TICK_RATE: u32 = 60;

    fn init(config: &u32, _seed: u32) -> Result<u32, ConfigError> {
        Ok(*config)
    }

    fn tick(n: &mut u32, inputs: &Inputs, ctx: &mut TickCtx) {
        *n += 1 + u32::from(inputs.players[0].buttons);
        if n.is_multiple_of(10) {
            ctx.submit_score(0, *n as i32);
            ctx.unlock(0);
        }
    }

    fn hash(n: &u32, h: &mut StateHasher) {
        h.write_u32(*n);
    }

    fn draw(n: &u32, out: &mut DrawList) {
        text(out, 0, format!("tick {n}"));
    }

    fn draw_with(n: &u32, ctx: &DrawCtx, out: &mut DrawList) {
        Self::draw(n, out);
        for (i, entry) in ctx.record.scores("points").iter().enumerate() {
            text(out, 10 + i as u32, format!("{}. {}", i + 1, entry.score));
        }
        for (i, a) in ACHIEVEMENTS.iter().enumerate() {
            let mark = if ctx.record.is_unlocked(a.id) {
                "x"
            } else {
                " "
            };
            text(
                out,
                20 + i as u32,
                format!("[{mark}] {}", ctx.record.shown_title(a)),
            );
        }
    }

    fn view(_: &u32) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(10),
        }
    }

    fn achievements() -> &'static [Achievement] {
        &ACHIEVEMENTS
    }

    fn score_tables() -> &'static [ScoreTable] {
        &TABLES
    }
}

fn texts(out: &DrawList) -> Vec<String> {
    out.items()
        .iter()
        .filter_map(|(_, _, item)| match item {
            DrawItem::Text { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn drawn<G: Game>(state: &G::State, record: &dyn Record) -> Vec<String> {
    let mut out = DrawList::default();
    let ctx = DrawCtx {
        record,
        ..DrawCtx::plain()
    };
    G::draw_with(state, &ctx, &mut out);
    texts(&out)
}

fn saved() -> Progress {
    let mut ctx = TickCtx::new(1, 0);
    ctx.submit_score(0, 300);
    ctx.submit_score(0, 1200);
    ctx.unlock(1);
    let mut progress = Progress::default();
    progress.record(&ACHIEVEMENTS, &TABLES, ctx.events());
    progress
}

#[test]
fn draw_reads_the_scores_and_unlocks() {
    assert_eq!(
        drawn::<Board>(&7, &saved()),
        [
            "tick 7",
            "1. 1200",
            "2. 300",
            "[ ] First win",
            "[x] The vault"
        ]
    );
    assert_eq!(
        drawn::<Board>(&7, &NoRecord),
        ["tick 7", "[ ] First win", "[ ] ???"],
        "no record: no scores, and a hidden achievement stays hidden"
    );
}

#[test]
fn a_replays_keeper_gives_draw_the_record_as_loaded() {
    let store = MemoryProgress {
        text: Some(saved().to_json()),
        ..MemoryProgress::default()
    };
    let (mut replay, _) = ProgressKeeper::for_run(store, &ACHIEVEMENTS, &TABLES, true);
    let mut session = Session::<Board>::new(0, 1, 60).unwrap();
    for _ in 0..20 {
        session.step(&Inputs::default());
        replay.after_tick(session.events()).unwrap();
    }
    assert_eq!(replay.progress(), &saved(), "read-only");
    assert_eq!(
        drawn::<Board>(session.state(), replay.progress())[1..3],
        ["1. 1200", "2. 300"]
    );
}

#[test]
fn hashes_and_replays_are_the_same_with_a_record_and_without() {
    let record = saved();
    let mut runs = Vec::new();
    for with_record in [true, false] {
        let mut session = Session::<Board>::new(0, 9, 60).unwrap();
        let mut hashes = Vec::new();
        let mut drawn_lines = 0;
        for t in 0..40u32 {
            let mut inputs = Inputs::default();
            inputs.players[0].buttons = (t % 3) as u16;
            hashes.push(session.step(&inputs));
            let lines = if with_record {
                drawn::<Board>(session.state(), &record)
            } else {
                drawn::<Board>(session.state(), &NoRecord)
            };
            drawn_lines += lines.len();
        }
        let replay = session.record();
        assert_eq!(game::replay::verify::<Board>(&replay).unwrap(), None);
        runs.push((hashes, replay, drawn_lines));
    }
    assert_eq!(runs[0].0, runs[1].0, "the same hash every tick");
    assert_eq!(runs[0].1, runs[1].1, "the same replay");
    assert!(runs[0].2 > runs[1].2, "while the draws differ");
}

#[test]
fn the_shell_passes_the_record_to_the_game_while_playing() {
    let mut session = Session::<Shell<Board>>::new(0, 1, 60).unwrap();
    let title = drawn::<Shell<Board>>(session.state(), &saved());
    assert!(!title.iter().any(|t| t.contains("1200")), "{title:?}");
    let mut start = Inputs::default();
    start.players[0].buttons = buttons::START;
    session.step(&start);
    assert_eq!(session.state().phase(), ShellPhase::Playing);
    let playing = drawn::<Shell<Board>>(session.state(), &saved());
    assert!(playing.contains(&"1. 1200".to_string()), "{playing:?}");

    let state = pong::Pong::init(&Default::default(), 1).unwrap();
    let mut plain = DrawList::default();
    pong::Pong::draw(&state, &mut plain);
    let mut with = DrawList::default();
    pong::Pong::draw_with(&state, &DrawCtx::plain(), &mut with);
    assert_eq!(
        format!("{plain:?}"),
        format!("{with:?}"),
        "a game that ignores the record draws as before"
    );
}
