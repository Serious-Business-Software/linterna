//! The wrapped game's clips under the shell's menus: they pause with the pause menu, resume with play and stop
//! when the run is left. The shell records its own `video.*` events, so replays and rewinds agree.

use alloc::collections::BTreeMap;

use super::ShellPhase;
use crate::TickCtx;
use crate::video::{VideoCmd, VideoId};

/// The clips the game has started, and whether it has each one running.
#[derive(Clone, Default)]
pub(super) struct Clips(BTreeMap<VideoId, bool>);

impl Clips {
    /// Takes in the game's commands of this tick, then adds the shell's for a change of phase.
    pub(super) fn follow(&mut self, was: ShellPhase, now: ShellPhase, ctx: &mut TickCtx) {
        for cmd in ctx.events().iter().filter_map(|e| VideoCmd::from_event(*e)) {
            match cmd {
                VideoCmd::Play { video, .. } => {
                    self.0.insert(video, true);
                }
                VideoCmd::Seek { video, .. } => {
                    self.0.entry(video).or_insert(false);
                }
                VideoCmd::Pause { video } => {
                    self.0.entry(video).and_modify(|running| *running = false);
                }
                VideoCmd::Resume { video } => {
                    self.0.entry(video).and_modify(|running| *running = true);
                }
                VideoCmd::Stop { video } => {
                    self.0.remove(&video);
                }
                VideoCmd::Volume { .. } => {}
            }
        }
        if was == now {
            return;
        }
        let playing = |phase| matches!(phase, ShellPhase::Playing | ShellPhase::Replaying);
        let held = |phase| matches!(phase, ShellPhase::Paused | ShellPhase::Settings);
        let running = self.0.iter().filter(|(_, running)| **running);
        if playing(was) && held(now) {
            for (&video, _) in running {
                ctx.video(VideoCmd::Pause { video });
            }
        } else if held(was) && playing(now) {
            for (&video, _) in running {
                ctx.video(VideoCmd::Resume { video });
            }
        } else if matches!(now, ShellPhase::Title | ShellPhase::Ended) {
            for &video in self.0.keys() {
                ctx.video(VideoCmd::Stop { video });
            }
            self.0.clear();
        }
    }
}
