//! A game can draw its own title screen behind the shell's menu; a game that does not still gets its name as the
//! heading, and the pause screen keeps the shell's own heading.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::{
    Color, ConfigError, DrawItem, DrawList, Game, Inputs, Shell, ShellPhase, Space, StateHasher,
    TickCtx, View, buttons,
};

fn at(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

struct Plain;

impl Game for Plain {
    type Config = u32;
    type State = u32;
    const NAME: &'static str = "Plain";
    const TICK_RATE: u32 = 60;

    fn init(config: &u32, _seed: u32) -> Result<u32, ConfigError> {
        Ok(*config)
    }

    fn tick(state: &mut u32, _inputs: &Inputs, _ctx: &mut TickCtx) {
        *state += 1;
    }

    fn hash(state: &u32, h: &mut StateHasher) {
        h.write_u32(*state);
    }

    fn draw(_: &u32, _: &mut DrawList) {}

    fn view(_: &u32) -> View {
        View {
            center: at(0, 0),
            half_height: Fx::from_int(10),
        }
    }
}

struct Fancy;

impl Game for Fancy {
    type Config = u32;
    type State = u32;
    const NAME: &'static str = "Fancy";
    const TICK_RATE: u32 = 60;

    fn init(config: &u32, seed: u32) -> Result<u32, ConfigError> {
        Plain::init(config, seed)
    }

    fn tick(state: &mut u32, inputs: &Inputs, ctx: &mut TickCtx) {
        Plain::tick(state, inputs, ctx)
    }

    fn hash(state: &u32, h: &mut StateHasher) {
        Plain::hash(state, h)
    }

    fn draw(_: &u32, _: &mut DrawList) {}

    fn view(state: &u32) -> View {
        Plain::view(state)
    }

    fn draw_title(state: &u32, out: &mut DrawList) {
        out.push(
            500,
            true,
            DrawItem::Rect {
                center: at(0, 0),
                half: Vec2Fx::new(Fx::ONE, Fx::ONE),
                color: Color::Orange,
            },
        );
        game::shell::draw_heading(out, &format!("Fancy number {state}"));
    }
}

fn texts(list: &DrawList) -> Vec<String> {
    list.items()
        .iter()
        .filter_map(|(_, _, item)| match item {
            DrawItem::Text { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn drawn<G: Game>(shell: &Shell<G>) -> DrawList {
    let mut out = DrawList::default();
    Shell::<G>::draw(shell, &mut out);
    out
}

#[test]
fn a_game_draws_its_own_title_behind_the_menu() {
    let shell = Shell::<Fancy>::init(&7, 1).unwrap();
    assert_eq!(shell.phase(), ShellPhase::Title);
    let list = drawn(&shell);
    let words = texts(&list);
    assert!(words.contains(&"Fancy number 7".to_string()));
    assert!(!words.contains(&"Fancy".to_string()));
    assert!(words.contains(&"Play".to_string()));
    assert!(words.contains(&"Settings".to_string()));
    let art = list
        .items()
        .iter()
        .position(|(id, _, item)| *id == 500 && matches!(item, DrawItem::Rect { .. }))
        .expect("the title's own art");
    assert_eq!(list.space(art), Space::World);
}

#[test]
fn the_default_title_is_the_games_name() {
    let list = drawn(&Shell::<Plain>::init(&0, 1).unwrap());
    assert_eq!(texts(&list)[0], "Plain");
    let (id, _, _) = &list.items()[0];
    assert_eq!(*id, 0);
    assert_eq!(list.space(0), Space::Screen);
}

#[test]
fn the_pause_screen_keeps_the_shells_heading() {
    let mut shell = Shell::<Fancy>::init(&7, 1).unwrap();
    let mut ctx = TickCtx::new(1, 0);
    let mut confirm = Inputs::default();
    confirm.players[0].buttons = buttons::START;
    Shell::<Fancy>::tick(&mut shell, &confirm, &mut ctx);
    Shell::<Fancy>::tick(&mut shell, &Inputs::default(), &mut ctx);
    assert_eq!(shell.phase(), ShellPhase::Playing);
    let mut back = Inputs::default();
    back.players[0].buttons = buttons::BACK;
    Shell::<Fancy>::tick(&mut shell, &back, &mut ctx);
    assert_eq!(shell.phase(), ShellPhase::Paused);
    let words = texts(&drawn(&shell));
    assert!(words.contains(&"Paused".to_string()));
    assert!(!words.iter().any(|w| w.starts_with("Fancy number")));
}
