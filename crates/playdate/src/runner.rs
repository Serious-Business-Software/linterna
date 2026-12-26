//! Fixed-timestep Playdate game player driving a Linterna [`Game`] through [`SoftCanvas`].

use crate::display::{DisplayConfig, LCD_BUFFER_LEN, LCD_COLUMNS, LCD_ROWS, quantize_rgba_to_lcd};
use crate::input::{CrankMode, PlaydateRawInput, map_inputs};
use anyhow::{Context, anyhow, bail};
use game::session::Session;
use game::{DrawList, Game, RenderPlan};
use port::soft::SoftCanvas;
use port::{CanvasRenderer, Renderer, ScreenInfo};
use render_core::game_frame::GameFrame;

/// Maximum per-frame elapsed time accepted by the accumulator (`100 ms`).
const MAX_FRAME_DT_US: u64 = 100_000;
/// Maximum simulation ticks stepped in a single Playdate display frame.
const MAX_TICKS_PER_FRAME: u32 = 5;

/// Runtime configuration for [`PlaydatePlayer`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayerConfig {
    pub display: DisplayConfig,
    pub crank: CrankMode,
    pub fps: u32,
    pub seed: u64,
}

impl Default for PlayerConfig {
    fn default() -> Self {
        Self {
            display: DisplayConfig::default(),
            crank: CrankMode::default(),
            fps: 50,
            seed: 1,
        }
    }
}

/// Self-contained Playdate runtime hosting a deterministic Linterna [`Game`].
pub struct PlaydatePlayer<G: Game> {
    session: Session<G>,
    renderer: CanvasRenderer<SoftCanvas>,
    cfg: PlayerConfig,
    /// Accumulated `(dt_us * G::TICK_RATE)` toward the next simulation tick (`1_000_000` per tick).
    accum_tick_us: u64,
    lcd: [u8; LCD_BUFFER_LEN],
}

impl<G: Game> PlaydatePlayer<G> {
    /// Creates a new player from parsed game config JSON and player settings.
    pub fn from_json(config: serde_json::Value, cfg: PlayerConfig) -> anyhow::Result<Self> {
        if cfg.fps == 0 {
            bail!("Playdate player fps must be at least 1");
        }
        let seed = (cfg.seed as u32) ^ ((cfg.seed >> 32) as u32);
        let mut session = Session::<G>::from_json(config, seed, 60)
            .with_context(|| format!("initialize Playdate session for game `{}`", G::NAME))?;
        session.stop_recording();

        let mut renderer = CanvasRenderer::new(SoftCanvas::new());
        let mut screen = ScreenInfo::new([LCD_COLUMNS, LCD_ROWS]);
        screen.setup.screen = G::SCREEN;
        renderer.resize(screen);

        let mut player = Self {
            session,
            renderer,
            cfg,
            accum_tick_us: 0,
            lcd: [0u8; LCD_BUFFER_LEN],
        };
        player.render_lcd()?;
        Ok(player)
    }

    /// Creates a new player by parsing a JSON string config.
    pub fn from_json_str(json: &str, cfg: PlayerConfig) -> anyhow::Result<Self> {
        let config: serde_json::Value =
            serde_json::from_str(json).context("parse Playdate game config JSON")?;
        Self::from_json(config, cfg)
    }

    /// Whether the hosted game requests accelerometer/motion input (`G::MOTION`).
    pub fn wants_motion(&self) -> bool {
        G::MOTION
    }

    /// Target display refresh rate in frames per second.
    pub fn fps(&self) -> u32 {
        self.cfg.fps
    }

    /// Advances the simulation by `dt_us` microseconds (clamped to `100_000 µs`, at most 5 ticks)
    /// and returns the updated 1-bit Playdate LCD buffer.
    pub fn step_frame(
        &mut self,
        raw: &PlaydateRawInput,
        dt_us: u64,
    ) -> anyhow::Result<&[u8; LCD_BUFFER_LEN]> {
        let tick_rate = u64::from(G::TICK_RATE.max(1));
        let clamped_dt = dt_us.min(MAX_FRAME_DT_US);
        self.accum_tick_us = self
            .accum_tick_us
            .saturating_add(clamped_dt.saturating_mul(tick_rate));
        let due = self.accum_tick_us / 1_000_000;
        let steps = due.min(u64::from(MAX_TICKS_PER_FRAME)) as u32;
        self.accum_tick_us -= due * 1_000_000;

        if steps > 0 {
            let mut inputs = map_inputs(raw, self.cfg.crank, G::MOTION);
            for i in 0..steps {
                if i > 0 {
                    inputs.mouse = None;
                }
                self.session.step(&inputs);
            }
            self.render_lcd()?;
        }
        Ok(&self.lcd)
    }

    /// Current deterministic simulation tick count.
    pub fn tick_index(&self) -> u32 {
        self.session.tick_index()
    }

    /// 64-bit deterministic state hash of the current game state.
    pub fn state_hash(&self) -> u64 {
        let h = self.session.hash();
        (u64::from(h.a) << 32) | u64::from(h.b)
    }

    /// Most recently rendered 1-bit Playdate LCD framebuffer.
    pub fn lcd(&self) -> &[u8; LCD_BUFFER_LEN] {
        &self.lcd
    }

    fn render_lcd(&mut self) -> anyhow::Result<()> {
        let (mut list, mut plan) = (DrawList::default(), RenderPlan::default());
        let state = self.session.state();
        G::draw(state, &mut list);
        G::render(state, &mut plan);
        let frame = GameFrame::still(
            &list,
            &plan,
            G::view(state),
            G::background(state),
            G::ambient(state),
            self.session.tick_index(),
            G::TICK_RATE,
        );
        self.renderer
            .draw(&frame)
            .map_err(|e| anyhow!("Playdate software render failed: {e}"))?;
        let image = self
            .renderer
            .read()
            .ok_or_else(|| anyhow!("Playdate software renderer produced no image"))?;
        quantize_rgba_to_lcd(&image, self.cfg.display, &mut self.lcd)
    }
}
