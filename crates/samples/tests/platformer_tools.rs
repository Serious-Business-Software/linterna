//! Conformance test 11 of the on-demand tools contract: the whole loop on the real platformer with its saved jump tool,
//! an agent on one side and a window without the window on the other, and every way to leave a tool that has edits.

use agent::{Engine, NoProgress, Registry, parse_command};
use linterna::game::{View, WidgetId, WorldPos};
use linterna::prelude::*;
use linterna::runtime::config::{Common, ConfigWatch};
use linterna::runtime::input::{DeviceEvent, HostEvent, KeyCode, MouseButton};
use linterna::runtime::launch::{LiveSession, MemoryProfile, ScriptedClock};
use linterna::runtime::tool_panel::{CANCEL, DISCARD, DONE, UNDO, control};
use linterna::runtime::tool_window::mail::Mailman;
use linterna::runtime::tool_window::{TOOLS_KEY, ToolWindow, WindowFrame};
use samples::platformer::{Platformer, PlatformerConfig};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

/// The default config as its file is written, but for the spacing of one line, which has to stay.
const CONFIG: &str = "{\n  \"gravity\": 1310,\n  \"jump_speed\":   27525,\n  \"run_speed\": 7864,\n  \"max_fall\": 32768,\n  \"start\": [-10, 1]\n}\n";
/// The drawable, as large as the virtual screen, so a pixel is a virtual pixel.
const VIEWPORT: [u32; 2] = [1280, 720];
const NOW: Duration = Duration::from_secs(1_000);
/// The jump speed's block.
const SPEED: usize = 0;

/// The project's own jump tool.
fn jump() -> String {
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/tools/jump.tool.json");
    std::fs::read_to_string(file).unwrap()
}

/// A repository of its own for each call, with the sample's folder where the real one has it, removed when dropped.
struct Repo(PathBuf);

impl Repo {
    fn new() -> Repo {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("platformer-tools-{}-{n}", std::process::id());
        let repo = Repo(std::env::temp_dir().join(name));
        std::fs::create_dir_all(repo.dir().join("tools")).unwrap();
        std::fs::write(repo.dir().join("platformer.json"), CONFIG).unwrap();
        for name in ["jump", "other"] {
            std::fs::write(repo.tool(name), jump()).unwrap();
        }
        repo
    }

    fn dir(&self) -> PathBuf {
        self.0.join("crates/samples")
    }

    fn tool(&self, name: &str) -> PathBuf {
        self.dir().join(format!("tools/{name}.tool.json"))
    }

    fn config(&self) -> String {
        std::fs::read_to_string(self.dir().join("platformer.json")).unwrap()
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn agent(root: &Path) -> Engine {
    let engine = Engine::with_root(Registry { entries: vec![] }, root).unwrap();
    engine.with_unix_time(|| NOW)
}

/// The platformer being played with its tools, everything but the window, and an agent at the repository's root.
struct Player {
    live: LiveSession<Platformer, MemoryProfile, ScriptedClock>,
    watch: ConfigWatch,
    window: ToolWindow<Platformer>,
    man: Mailman,
    engine: Engine,
    frames: u64,
    /// Last, so that the folder outlives what uses it.
    repo: Repo,
}

impl Player {
    /// In the middle of a jump to the right.
    fn new() -> Player {
        let repo = Repo::new();
        let config = serde_json::from_str(CONFIG).unwrap();
        let session = Session::from_json(config, 1, 60).unwrap();
        let (mail, man) = Mailman::new(&repo.dir(), "platformer");
        let common = Common {
            config: Some(repo.dir().join("platformer.json")),
            ..Common::default()
        };
        let mut player = Player {
            live: LiveSession::from_session(session, None, 60).unwrap(),
            watch: ConfigWatch::new("{}", common),
            window: ToolWindow::new(&repo.dir(), mail),
            man,
            engine: agent(&repo.0),
            frames: 0,
            repo,
        };
        let mut inputs = Inputs::default();
        inputs.players[0].axis[0] = 1;
        inputs.players[0].buttons = buttons::ACTION;
        (0..40).for_each(|_| _ = player.live.step(&inputs));
        assert!(!player.live.session().state().on_ground);
        // The platformer leaves Escape to the window.
        assert_eq!(Platformer::ESCAPE, EscapeKey::Quits);
        player.window.set_escape_quits(true);
        player.settle();
        player
    }

    /// One frame with `events`, in which the game runs no tick: only the tool can change it.
    fn frame(&mut self, events: &[DeviceEvent]) -> WindowFrame {
        self.frames += 1;
        let time = Duration::from_micros(self.frames * 16_667);
        let events: Vec<_> = events.iter().cloned().map(HostEvent::Device).collect();
        let (live, watch) = (&mut self.live, Some(&mut self.watch));
        let frame = self.window.frame(live, watch, &events, VIEWPORT, || time);
        assert!(self.man.turn(NOW));
        assert_eq!(frame.notes, Vec::<[String; 2]>::new());
        frame
    }

    /// Enough frames for a letter to come and its answer to go. `true` if the window is to close.
    fn settle(&mut self) -> bool {
        (0..5).fold(false, |quit, _| self.frame(&[]).quit | quit)
    }

    /// The box of `id`, if the panel shows it.
    fn rect(&self, id: WidgetId) -> Option<[i32; 4]> {
        let panel = self.window.panel().expect("no tool is open");
        let view = View {
            center: WorldPos::default(),
            half_height: Fx::ONE,
        };
        let (layout, _) = panel.host().layout(panel.tree(), &view);
        Some(layout.rect(id)?.to_px())
    }

    fn middle(&self, id: WidgetId) -> [i32; 2] {
        let [x, y, w, h] = self.rect(id).unwrap();
        [x + w / 2, y + h / 2]
    }

    /// `true` if the window is to close.
    fn click(&mut self, id: WidgetId) -> bool {
        let [x, y] = self.middle(id);
        let left = |down| DeviceEvent::MouseButton(MouseButton::Left, down);
        let events = [
            DeviceEvent::Pointer([x as f32, y as f32]),
            left(true),
            left(false),
        ];
        self.frame(&events).quit | self.settle()
    }

    /// Drags the jump speed from the middle of its bar to `n` pixels from there, and gives the speeds tried on the way.
    fn drag(&mut self, n: i32) -> Vec<Fx> {
        let [x, y] = self.middle(control(SPEED));
        // The bar is below the label.
        let at = |dx: i32| DeviceEvent::Pointer([(x + dx) as f32, (y + 10) as f32]);
        self.frame(&[at(0), DeviceEvent::MouseButton(MouseButton::Left, true)]);
        let mut tried = Vec::new();
        for k in 1..=8 {
            assert_eq!(
                self.frame(&[at(n * k / 8)]).events,
                [],
                "the game sees no drag"
            );
            tried.push(self.live.session().state().config.jump_speed);
        }
        self.frame(&[DeviceEvent::MouseButton(MouseButton::Left, false)]);
        self.settle();
        tried
    }

    fn f7(&mut self) -> bool {
        assert!(self.window.handle_key(TOOLS_KEY, true, false));
        assert!(self.window.handle_key(TOOLS_KEY, false, false));
        self.settle()
    }

    /// The agent asks from the root of the repository, with the plain folder.
    fn ask(&mut self, action: &str, name: &str) -> Value {
        let command =
            json!({"command": "tool", "action": action, "name": name, "dir": "crates/samples"});
        let command = parse_command(&command.to_string()).unwrap();
        let answer = self.engine.execute(command, &NoProgress).unwrap();
        serde_json::to_value(answer).unwrap()
    }

    fn open(&mut self, name: &str) {
        assert_eq!(self.ask("open", name)["status"], "requested");
        assert!(!self.settle());
        assert_eq!(self.ask("result", name)["status"], "open");
    }

    /// Whether the panel asks about unapplied edits.
    fn asks(&self) -> bool {
        self.window.panel().is_some() && self.rect(DISCARD).is_some()
    }

    fn speed(&self) -> i32 {
        self.live.session().state().config.jump_speed.raw()
    }
}

/// The config file with another jump speed, and nothing else changed.
fn file_with(speed: i32) -> String {
    CONFIG.replace("27525", &speed.to_string())
}

#[test]
fn one_loop_from_the_agents_request_to_its_answer() {
    let mut player = Player::new();
    let before = player.live.session().state().clone();
    let tick = player.live.session().tick_index();
    player.open("jump");
    // Each value is felt as it comes, and nothing is written.
    let tried = player.drag(40);
    assert!(tried.is_sorted() && tried[0] < tried[7], "{tried:?}");
    let first = player.speed();
    assert!(first > 27525);
    player.click(UNDO);
    assert_eq!(player.speed(), 27525);
    player.drag(80);
    let speed = player.speed();
    assert!(speed > first);
    assert_eq!(player.repo.config(), CONFIG);

    player.click(DONE);
    assert!(player.window.panel().is_none());
    assert_eq!(player.repo.config(), file_with(speed));
    let answer = player.ask("result", "jump");
    let edit = json!([{"path": "/jump_speed", "old": 27525, "new": speed}]);
    assert_eq!(
        (&answer["status"], &answer["edits"], &answer["applied"]),
        (&json!("done"), &edit, &json!(true))
    );
    // Nobody moved, and the file is no news to the window.
    let after = player.live.session().state();
    let motion = |state: &samples::platformer::PlatformerState| {
        (
            state.pos,
            state.vel,
            state.on_ground,
            state.ticks,
            state.coins,
            state.falls,
        )
    };
    assert_eq!(motion(after), motion(&before));
    assert_eq!(player.live.session().tick_index(), tick);
    let config = player.live.config().clone();
    assert!(
        player
            .watch
            .poll_new_config::<Platformer>(&config)
            .is_none()
    );
    // The next run starts on it.
    let next: PlatformerConfig = serde_json::from_str(&player.repo.config()).unwrap();
    assert_eq!(next.jump_speed, Fx(speed));
}

/// A way of leaving the open jump tool. `true` if it closes the window at once.
type Leave = fn(&mut Player) -> bool;

/// Every way of rule 9 that reaches the panel, and whether it ends in the window closing.
const WAYS: [(&str, Leave, bool); 5] = [
    ("F7", |player| player.f7(), false),
    ("another tool", |player| ask(player, "open", "other"), false),
    ("the agent", |player| ask(player, "close", "jump"), false),
    (
        "the close button",
        |player| player.window.ask_quit() | player.settle(),
        true,
    ),
    ("Escape", escape, true),
];

fn ask(player: &mut Player, action: &str, name: &str) -> bool {
    player.ask(action, name);
    player.settle()
}

fn escape(player: &mut Player) -> bool {
    let key = |down| DeviceEvent::Key(KeyCode::Escape, down);
    player.frame(&[key(true), key(false)]).quit | player.settle()
}

/// A window with the jump tool open and one unapplied edit, and the jump speed of it.
fn edited() -> (Player, i32) {
    let mut player = Player::new();
    player.open("jump");
    player.drag(60);
    let speed = player.speed();
    assert_ne!(speed, 27525);
    (player, speed)
}

#[test]
fn every_way_of_leaving_asks_about_an_unapplied_edit() {
    for (way, leave, quits) in WAYS {
        // Cancel changes nothing, and the next try asks again.
        let (mut player, speed) = edited();
        for _ in 0..2 {
            assert!(!leave(&mut player), "{way}");
            assert!(player.asks(), "{way}");
            assert!(!player.click(CANCEL), "{way}");
            assert!(player.window.panel().is_some() && !player.asks(), "{way}");
            assert_eq!(
                (player.speed(), player.repo.config()),
                (speed, CONFIG.into())
            );
            assert_eq!(player.ask("result", "jump")["status"], "open", "{way}");
        }
        // Discard puts the game back.
        leave(&mut player);
        assert_eq!(player.click(DISCARD), quits, "{way}");
        assert_eq!(
            (player.speed(), player.repo.config()),
            (27525, CONFIG.into())
        );
        left(&mut player, way, "closed");
        // Apply writes the file first.
        let (mut player, speed) = edited();
        leave(&mut player);
        assert_eq!(player.click(DONE), quits, "{way}");
        assert_eq!(
            (player.speed(), player.repo.config()),
            (speed, file_with(speed))
        );
        let edits = &player.ask("result", "jump")["edits"];
        assert_eq!(edits[0]["new"], speed, "{way}");
        assert!(edits.as_array().unwrap().len() == 1, "{way}");
        left(&mut player, way, "done");
    }
}

/// The jump tool is gone, and the agent hears `status`. The other tool is there if it was asked for.
fn left(player: &mut Player, way: &str, status: &str) {
    assert_eq!(player.window.panel().is_some(), way == "another tool");
    if way == "another tool" {
        assert_eq!(player.ask("result", "other")["status"], "open");
    }
    assert_eq!(player.ask("result", "jump")["status"], status, "{way}");
}

#[test]
fn with_no_unapplied_edit_every_way_leaves_at_once() {
    for (way, leave, quits) in WAYS {
        let mut player = Player::new();
        player.open("jump");
        // An edit that was undone is none.
        player.drag(60);
        player.click(UNDO);
        assert_eq!(leave(&mut player), quits, "{way}");
        left(&mut player, way, "closed");
        assert_eq!(player.repo.config(), CONFIG);
    }
}

#[test]
fn a_loaded_save_offers_apply_or_discard_only() {
    for (answer, file) in [(DISCARD, None), (DONE, Some(()))] {
        let (mut player, speed) = edited();
        let save = PlatformerConfig {
            run_speed: Fx(6554),
            ..PlatformerConfig::default()
        };
        player
            .live
            .load(Session::new(save, 1, 60).unwrap())
            .unwrap();
        let watch = Some(&player.watch);
        player.window.save_loaded(&mut player.live, watch);
        player.settle();
        assert!(player.asks() && player.rect(CANCEL).is_none());
        assert!(!player.click(answer));
        assert!(player.window.panel().is_none());
        let file = file.map_or(CONFIG.into(), |()| file_with(speed));
        assert_eq!(player.repo.config(), file);
        // The save keeps its own config.
        assert_eq!(player.live.session().state().config.run_speed, Fx(6554));
        assert_eq!(player.speed(), 27525);
    }
}

#[test]
fn the_saved_jump_tool_holds_the_default_config() {
    let config = serde_json::to_value(PlatformerConfig::default()).unwrap();
    assert_eq!(serde_json::from_str::<Value>(CONFIG).unwrap(), config);
    let tool: Value = serde_json::from_str(&jump()).unwrap();
    for block in tool["blocks"].as_array().unwrap() {
        let value = config.pointer(block["slider"].as_str().unwrap()).unwrap();
        let end = |key: &str| Fx::parse(block[key].as_str().unwrap()).unwrap().raw();
        let value = value.as_i64().unwrap() as i32;
        assert!(end("min") < value && value < end("max"), "{block}");
    }
    // The real panel takes it, which checks the rest, and finds it from the root of this repository.
    let mut player = Player::new();
    player.open("jump");
    let text = player.window.panel().unwrap().tree().describe();
    for shown in ["Jump speed: 0.42", "Fastest fall: 0.5", "Run speed: 0.12"] {
        assert!(text.contains(shown), "{text}");
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    player.engine = agent(&root);
    let command =
        r#"{"command": "tool", "action": "list", "game": "platformer", "dir": "crates/samples"}"#;
    let answer = player
        .engine
        .execute(parse_command(command).unwrap(), &NoProgress)
        .unwrap();
    let tools = serde_json::to_value(answer).unwrap()["tools"].clone();
    let jump = json!({"name": "jump", "title": "Jump"});
    assert!(tools.as_array().unwrap().contains(&jump), "{tools}");
}

#[test]
fn the_window_plays_with_the_samples_own_files() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let play = samples::platformer::play();
    let folder = cfg!(debug_assertions).then_some(here);
    assert_eq!(play.tools_dir(), folder);
    // An optimized build has its config built in, as it always had.
    let config = match folder {
        Some(dir) => {
            serde_json::from_str(&std::fs::read_to_string(dir.join("platformer.json")).unwrap())
        }
        None => serde_json::to_value(PlatformerConfig::default()),
    };
    let session = play.session().unwrap();
    let running = serde_json::to_value(&session.state().config).unwrap();
    assert_eq!(running, config.unwrap());
}
