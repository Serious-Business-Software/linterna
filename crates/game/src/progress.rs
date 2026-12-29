//! Local achievements and high scores (Q-8). A game declares them with [`Game::achievements`](crate::Game::achievements)
//! and [`Game::score_tables`](crate::Game::score_tables), and reports them from `tick` through [`TickCtx`], which
//! emits them as events. They are output, never state: the window and web runners record them in the device's saves
//! (see `runtime::progress`), and headless runs, replays and the agent tools never write anything.

use crate::prelude::*;
use crate::{Event, TickCtx};

/// The event kind [`TickCtx::unlock`] emits: `id` is the achievement's index in `Game::achievements`.
pub const UNLOCK: &str = "achievement";
/// The event kind [`TickCtx::progress`] emits: `id` is the achievement's index, `value` the progress reached.
pub const PROGRESS: &str = "achievement_progress";
/// The event kind [`TickCtx::add_progress`] emits: `id` is the achievement's index, `value` the amount to add.
pub const ADD_PROGRESS: &str = "achievement_add";
/// The event kind [`TickCtx::submit_score`] emits: `id` is the table's index in `Game::score_tables`, `value` the
/// score.
pub const SCORE: &str = "high_score";

/// Whether an event of this kind reports an achievement or a score.
pub(crate) fn is_report(kind: &str) -> bool {
    [UNLOCK, PROGRESS, ADD_PROGRESS, SCORE].contains(&kind)
}

/// One achievement in a game's fixed list. Its `id` is what the save keeps, so it must never change once shipped;
/// the list may be reordered or grown freely.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Achievement {
    /// The saved name: letters, digits, `-` and `_` by convention.
    pub id: &'static str,
    /// The name a player sees.
    pub title: &'static str,
    /// What earns it.
    pub description: &'static str,
    /// Whether a list should show it only once it is unlocked.
    pub hidden: bool,
    /// For an achievement earned over time: the progress that unlocks it, such as 100 for "defeat 100 zombies".
    pub target: Option<u32>,
}

impl Achievement {
    /// A visible achievement unlocked all at once.
    pub const fn new(
        id: &'static str,
        title: &'static str,
        description: &'static str,
    ) -> Achievement {
        Achievement {
            id,
            title,
            description,
            hidden: false,
            target: None,
        }
    }

    /// The same achievement, hidden until unlocked.
    pub const fn hidden(mut self) -> Achievement {
        self.hidden = true;
        self
    }

    /// The same achievement, unlocked when its progress reaches `target`.
    pub const fn target(mut self, target: u32) -> Achievement {
        self.target = Some(target);
        self
    }
}

/// Which scores rank first in a [`ScoreTable`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Better {
    /// Higher scores rank first (points).
    Higher,
    /// Lower scores rank first (times, moves).
    Lower,
}

/// One high-score table: the best `size` scores, best first. A score equal to one already in the table ranks below
/// it, so whoever reached a score first keeps the higher place, and a score that only ties the last place stays out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScoreTable {
    /// The saved name; like an achievement's, it must never change once shipped.
    pub id: &'static str,
    /// The name a player sees.
    pub title: &'static str,
    /// How many entries the table keeps.
    pub size: u16,
    /// Which scores rank first.
    pub better: Better,
}

impl ScoreTable {
    /// A table of the `size` highest scores.
    pub const fn new(id: &'static str, title: &'static str, size: u16) -> ScoreTable {
        ScoreTable {
            id,
            title,
            size,
            better: Better::Higher,
        }
    }

    /// The same table, ranking the lowest scores first.
    pub const fn lower_is_better(mut self) -> ScoreTable {
        self.better = Better::Lower;
        self
    }

    /// Whether `score` ranks above `other` in this table.
    pub fn beats(&self, score: i32, other: i32) -> bool {
        match self.better {
            Better::Higher => score > other,
            Better::Lower => score < other,
        }
    }
}

/// An achievement or score report read back from a tick's events.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Report {
    /// Unlock the achievement at this index.
    Unlock { achievement: u32 },
    /// The achievement at this index has reached `value`.
    Progress { achievement: u32, value: u32 },
    /// Add `amount` to the achievement's progress, for counts kept across runs.
    AddProgress { achievement: u32, amount: u32 },
    /// A finished score for the table at this index.
    Score { table: u32, score: i32 },
}

impl Report {
    /// The report an event carries, if it is one.
    pub fn from_event(event: &Event) -> Option<Report> {
        let count = || u32::try_from(event.value).ok();
        Some(match event.kind {
            UNLOCK => Report::Unlock {
                achievement: event.id,
            },
            PROGRESS => Report::Progress {
                achievement: event.id,
                value: count()?,
            },
            ADD_PROGRESS => Report::AddProgress {
                achievement: event.id,
                amount: count()?,
            },
            SCORE => Report::Score {
                table: event.id,
                score: event.value,
            },
            _ => return None,
        })
    }
}

fn clamp(v: u32) -> i32 {
    i32::try_from(v).unwrap_or(i32::MAX)
}

impl TickCtx {
    /// Unlocks the achievement at `achievement` in `Game::achievements`. Reporting it again is harmless.
    pub fn unlock(&mut self, achievement: u32) {
        self.emit(UNLOCK, achievement, 0);
    }

    /// Reports that the achievement at `achievement` has reached `value`; the save keeps the highest value
    /// reported, and unlocks the achievement when it reaches the target.
    pub fn progress(&mut self, achievement: u32, value: u32) {
        self.emit(PROGRESS, achievement, clamp(value));
    }

    /// Adds `amount` to the achievement's saved progress, for counts kept across runs.
    pub fn add_progress(&mut self, achievement: u32, amount: u32) {
        self.emit(ADD_PROGRESS, achievement, clamp(amount));
    }

    /// Submits a finished score to the table at `table` in `Game::score_tables`.
    pub fn submit_score(&mut self, table: u32, score: i32) {
        self.emit(SCORE, table, score);
    }
}

/// One high-score entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ScoreEntry {
    /// The score.
    pub score: i32,
    /// When it was entered: entries made any table in this order, from 0.
    pub entry: u64,
}

/// The device's saved achievements and high scores, read-only, as drawing sees them through [`DrawCtx`]. A tick
/// never gets one, so a record can change what is drawn but never the state, a hash or a replay.
pub trait Record {
    /// Whether the achievement with this id is unlocked.
    fn is_unlocked(&self, id: &str) -> bool;
    /// The achievement's saved progress, 0 if it has none.
    fn progress(&self, id: &str) -> u32;
    /// The table's entries, best first; empty if it has none.
    fn scores(&self, table: &str) -> &[ScoreEntry];

    /// The title to show for `achievement` in a list: its own, or `???` while it is hidden and locked.
    fn shown_title(&self, achievement: &Achievement) -> &'static str {
        if achievement.hidden && !self.is_unlocked(achievement.id) {
            "???"
        } else {
            achievement.title
        }
    }
}

/// No saved record: what headless draws, screenshots and hosts without saves see.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NoRecord;

impl Record for NoRecord {
    fn is_unlocked(&self, _: &str) -> bool {
        false
    }

    fn progress(&self, _: &str) -> u32 {
        0
    }

    fn scores(&self, _: &str) -> &[ScoreEntry] {
        &[]
    }
}

/// What a frame is drawn for besides the state, for [`Game::draw_with`](crate::Game::draw_with): the device, the
/// safe part of the world view when the runner knows it, and the device's saved record. None of it is state.
#[derive(Clone, Copy)]
pub struct DrawCtx<'a> {
    /// The device, as `Game::draw_on` gets it.
    pub platform: crate::platform::Platform,
    /// The safe part of the world view, as `Game::draw_in` gets it; `None` where the runner does not work it out.
    pub view: Option<crate::platform::SafeView>,
    /// The device's achievements and high scores.
    pub record: &'a dyn Record,
    /// What the output shows of the virtual screen, in virtual pixels, when the runner knows it (E5); `None` means
    /// the frame exactly. With [`Screen::bleed`](crate::Screen::bleed) a game draws decoration over all of it.
    pub screen: Option<crate::ScreenView>,
    /// What the host's services know, such as the store's prices; `None` without services.
    pub services: Option<&'a dyn crate::signal::ServiceText>,
    /// The state tick the frame is drawn for: the number `Session::tick_index` returns after the step, the
    /// same number `GameFrame.tick` carries. 0 before any step and in [`DrawCtx::plain`].
    pub tick: u32,
    /// Where the touch controls are on this device, when the runner has any; a game that draws its own buttons reads
    /// [`DrawCtx::touch_controls`], which is never empty.
    pub touch: Option<crate::touch_controls::TouchControls>,
    /// The window this frame is drawn in, when the runner knows it; read it with [`DrawCtx::window_view`].
    pub window: Option<crate::WindowView>,
    /// What recent frames cost this device, for a game that asks with [`Game::FRAME_COST`](crate::Game::FRAME_COST).
    /// `None` until enough frames were drawn, and wherever a picture must come out the same again: in captures, clips
    /// and replays, and while a developer looks back at past ticks.
    pub cost: Option<&'a crate::FrameCost>,
    /// How much of ground that can be dug this device shows. It is [`Full`](crate::d3::Shapes3d::Full) where nothing is
    /// drawn, as in a test. It is no part of the state, so it must not change what a tick does.
    pub shapes_3d: crate::d3::Shapes3d,
}

impl DrawCtx<'_> {
    /// A desktop with no safe view and no record, which draws exactly as `Game::draw` does.
    pub fn plain() -> DrawCtx<'static> {
        DrawCtx {
            platform: crate::platform::Platform::default(),
            view: None,
            record: &NoRecord,
            screen: None,
            services: None,
            tick: 0,
            touch: None,
            window: None,
            cost: None,
            shapes_3d: crate::d3::Shapes3d::Full,
        }
    }

    /// The window as it is now: how much of the screen it shows, which part is clear of the camera and the system's
    /// bars, and where it folds. It is the frame itself where no window is known, as in a plain capture. Lay out what
    /// you only draw with it. Buttons are widgets, which are laid out in the tick, and stay in the frame.
    pub fn window_view<G: crate::Game>(&self) -> crate::WindowView {
        self.window.unwrap_or_else(|| {
            let shown = self.screen.unwrap_or(G::SCREEN.frame_view());
            crate::WindowView {
                shown,
                safe: shown,
                fold: None,
            }
        })
    }

    /// Where `G`'s touch controls are, for a game that draws its own buttons (`TouchMode::DualControls` or
    /// `Pinball`): as the player set them on a phone, and at their default spots anywhere else.
    pub fn touch_controls<G: crate::Game>(&self) -> crate::touch_controls::TouchControls {
        self.touch.unwrap_or_else(|| {
            let window = self.window_view::<G>();
            let view = crate::touch_controls::controls_view(G::TOUCH, G::SCREEN, &window);
            let layout = crate::touch_controls::TouchLayout::default();
            crate::touch_controls::TouchControls::resolve(G::TOUCH, G::SCREEN.size, view, &layout)
        })
    }

    /// What a [`TextRef::Service`](crate::widget::TextRef::Service) shows here; empty for any other text, which only
    /// widgets resolve.
    pub fn service_text(&self, text: &crate::widget::TextRef) -> String {
        let crate::widget::TextRef::Service {
            key,
            id,
            test,
            meanwhile,
        } = text
        else {
            return String::new();
        };
        match self.services {
            Some(services) => services.text(key, *id).unwrap_or_else(|| meanwhile.clone()),
            None => test.clone(),
        }
    }

    /// Draws `state` for this context the way the runners did before `draw_with`: `Game::draw_in` with the safe
    /// view when there is one, else `Game::draw_on`. The default `draw_with` is this.
    pub fn draw_without_record<G: crate::Game>(&self, state: &G::State, out: &mut crate::DrawList) {
        match &self.view {
            Some(view) => G::draw_in(state, &self.platform, view, out),
            None => G::draw_on(state, &self.platform, out),
        }
    }
}
