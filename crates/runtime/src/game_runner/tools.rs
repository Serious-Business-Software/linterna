//! The window's side of on-demand tools: what [`ToolWindow`] needs of it, and what it asks for. Desktop only.

use super::GameRunner;
use crate::tool_window::{ToolWindow, WindowFrame, mail};
use game::Game;
use std::path::Path;
use web_time::Instant;
use winit::event_loop::ActiveEventLoop;

/// The tools of the window, and when it started.
pub(super) struct Tools<G: Game> {
    pub window: ToolWindow<G>,
    began: Instant,
}

impl<G: Game> Tools<G> {
    /// Takes the tools in `dir`, where this build has them.
    pub fn start(dir: Option<&Path>) -> Option<Tools<G>> {
        let dir = dir.filter(|_| crate::tool_panel::AVAILABLE)?;
        Some(Tools {
            window: ToolWindow::new(dir, mail::start(dir, G::NAME)),
            began: Instant::now(),
        })
    }
}

impl<G: Game> GameRunner<G> {
    /// Begins the frame's input, less what the tools keep from the game, and does what they ask for. `true` when the
    /// game runs no tick this frame.
    pub(super) fn begin_input(&mut self, el: &ActiveEventLoop, viewport: [u32; 2]) -> bool {
        let Some(tools) = self.tools.as_mut() else {
            self.input.begin_frame();
            return false;
        };
        let (window, began) = (&mut tools.window, tools.began);
        window.set_escape_quits(self.escape_quits && !self.ui.host().editing());
        if self.console_opened {
            window.let_go();
        }
        let (live, watch) = (&mut self.live, self.watch_config.as_mut());
        let mut frame = WindowFrame::default();
        self.input.begin_frame_with(|events| {
            frame = window.frame(live, watch, events, viewport, || began.elapsed());
            *events = std::mem::take(&mut frame.events);
        });
        if self.live.take_cycled() {
            self.reset_session_state();
        } else if frame.retuned {
            if let Some(rewind) = self.rewind.as_mut() {
                rewind.close();
            }
            if frame.hold {
                // No tick draws the new state, so draw it here.
                self.redraw();
                self.redraw();
            }
        }
        for [title, line] in frame.notes {
            println!("{title}: {line}");
            self.toasts.push_message(title, line);
        }
        if frame.quit {
            el.exit();
        }
        frame.hold
    }

    /// Whether the open tool, if there is one, has taken in what changed in the config file.
    pub(super) fn tools_read_config(&mut self) -> bool {
        match (self.tools.as_mut(), self.watch_config.as_mut()) {
            (Some(tools), Some(watch)) => tools.window.poll_file(&mut self.live, watch),
            _ => false,
        }
    }
}
