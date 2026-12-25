//! Opening, closing and replacing a tool, and what waits while its panel asks about unapplied edits (rules 9, 17 and 18).

use super::mail::Post;
use super::{Open, ToolWindow};
use crate::config::ConfigWatch;
use crate::launch::{HostClock, LiveSession, ProfileStore};
use crate::tool_panel::{Ask, OpenError, ToolPanel};
use game::{DrawList, Game, ScreenSetup};
use tools::{PrefsWatch, Report, Status, Tool};

/// A tool to open. `asked` when an agent waits to hear of it.
pub(super) struct Offer {
    pub name: String,
    pub tool: Tool,
    pub asked: bool,
}

/// What happens once the open panel has closed.
pub(super) enum Next {
    Close { asked: bool },
    Open(Offer),
    Quit,
}

impl<G: Game> ToolWindow<G> {
    fn panel_for<S: ProfileStore, C: HostClock>(
        &self,
        live: &LiveSession<G, S, C>,
        watch: Option<&ConfigWatch>,
        tool: &Tool,
    ) -> Result<ToolPanel<G>, OpenError> {
        ToolPanel::open(tool.clone(), live, watch, PrefsWatch::new(&self.dir))
    }

    /// Opens a tool, once the open one may close. One that does not open leaves the open one alone.
    pub(super) fn offer<S: ProfileStore, C: HostClock>(
        &mut self,
        live: &mut LiveSession<G, S, C>,
        watch: Option<&ConfigWatch>,
        offer: Offer,
    ) {
        match self.panel_for(live, watch, &offer.tool) {
            Ok(panel) if self.open.is_none() => self.place(offer, panel),
            Ok(_) => self.want(live, watch, Next::Open(offer)),
            Err(why) => self.refuse(&offer, &why.to_string()),
        }
    }

    fn refuse(&mut self, offer: &Offer, why: &str) {
        self.note("Tool not opened", format!("{}: {why}", offer.name));
        if offer.asked {
            let report = Report::refused(&offer.name, why);
            self.mail.post(Post::Answer(Some(report)));
        }
    }

    fn place(&mut self, offer: Offer, mut panel: ToolPanel<G>) {
        panel.set_screen(self.setup);
        panel.holding(self.pointer, self.viewport, self.down.clone());
        // The list, and a tool F7 asked for, come too late.
        (self.list, self.asked.1) = (None, false);
        self.last = Some(offer.name.clone());
        let report = Report::of(&offer.name, Status::Open, panel.history());
        self.mail.post(match offer.asked {
            true => Post::Answer(Some(report.clone())),
            false => Post::Tell(report.clone()),
        });
        self.open = Some(Open {
            name: offer.name,
            panel,
            told: Some(report),
        });
    }

    /// Closes the open tool and goes on with `next`, now or once the user has answered for the unapplied edits. It takes
    /// the place of what waited until now.
    pub(super) fn want<S: ProfileStore, C: HostClock>(
        &mut self,
        live: &mut LiveSession<G, S, C>,
        watch: Option<&ConfigWatch>,
        next: Next,
    ) {
        self.stay("something else was asked for first");
        self.next = Some(next);
        self.leave(live, watch);
    }

    /// Goes on with what waits, if the panel may close now.
    fn leave<S: ProfileStore, C: HostClock>(
        &mut self,
        live: &mut LiveSession<G, S, C>,
        watch: Option<&ConfigWatch>,
    ) {
        if let Some(open) = &mut self.open {
            let may = open.panel.leave(live);
            self.frame.retuned |= open.panel.take_retuned();
            if !may {
                return;
            }
        }
        let next = self.next.take().unwrap_or(Next::Close { asked: false });
        self.close(matches!(next, Next::Close { asked: true }));
        match next {
            Next::Close { .. } => {}
            Next::Quit => self.frame.quit = true,
            // Closing the other may have changed the config it opens on.
            Next::Open(offer) => match self.panel_for(live, watch, &offer.tool) {
                Ok(panel) => self.place(offer, panel),
                Err(why) => self.refuse(&offer, &why.to_string()),
            },
        }
    }

    fn close(&mut self, asked: bool) {
        let Some(open) = self.open.take() else {
            return;
        };
        let status = match open.panel.is_done() {
            true => Status::Done,
            false => Status::Closed,
        };
        let report = Report::of(&open.name, status, open.panel.history());
        self.mail.post(match asked {
            true => Post::Answer(Some(report)),
            false => Post::Tell(report),
        });
        self.forget = true;
    }

    /// The window's close button. `true` when it may close at once; otherwise a later frame has
    /// [`super::WindowFrame::quit`].
    pub fn ask_quit(&mut self) -> bool {
        self.quit = self.open.is_some();
        !self.quit
    }

    /// The window is closing, and with it what is open: unapplied edits are dropped.
    pub fn finish(mut self) {
        self.stay("the window closed");
        self.close(false);
        self.mail.end();
    }

    /// A loaded save took the session's place, with a config of its own.
    pub fn save_loaded<S: ProfileStore, C: HostClock>(
        &mut self,
        live: &mut LiveSession<G, S, C>,
        watch: Option<&ConfigWatch>,
    ) {
        if let Some(open) = &mut self.open
            && open.panel.save_loaded()
        {
            self.leave(live, watch);
        }
    }

    /// Takes in a change to the config file in place of the restart it would make (rule 12). `false` with no tool
    /// open.
    pub fn poll_file<S: ProfileStore, C: HostClock>(
        &mut self,
        live: &mut LiveSession<G, S, C>,
        watch: &mut ConfigWatch,
    ) -> bool {
        let panel = self.open.as_mut().map(|open| &mut open.panel);
        panel.map(|panel| panel.poll_file(live, watch)).is_some()
    }

    /// Appends what is open to `out`, a copy of the frame's list, after everything else (rule 22). Never into a
    /// capture.
    pub fn draw(&mut self, out: &mut DrawList) {
        if let Some(open) = &mut self.open {
            open.panel.draw(out);
        } else if let Some(list) = &self.list {
            list.draw(out);
        }
    }

    /// Follows the window's screen, as it is placed on the drawable.
    pub fn set_screen(&mut self, setup: ScreenSetup) {
        self.setup = setup;
        if let Some(open) = &mut self.open {
            open.panel.set_screen(setup);
        }
        if let Some(list) = &mut self.list {
            list.set_screen(setup);
        }
    }

    /// What waited does not happen, and an agent that asked for it hears `why`.
    fn stay(&mut self, why: &str) {
        match self.next.take() {
            Some(Next::Open(offer)) if offer.asked => {
                let report = Report::refused(&offer.name, why);
                self.mail.post(Post::Answer(Some(report)));
            }
            Some(Next::Close { asked: true }) => {
                let report = self.open.as_ref().map(|open| Report {
                    reason: Some(format!("not closed: {why}")),
                    ..Report::of(&open.name, Status::Open, open.panel.history())
                });
                self.mail.post(Post::Answer(report));
            }
            _ => {}
        }
    }

    /// Does what the panel's user asked for.
    pub(super) fn does<S: ProfileStore, C: HostClock>(
        &mut self,
        live: &mut LiveSession<G, S, C>,
        mut watch: Option<&mut ConfigWatch>,
        asks: Vec<Ask>,
    ) {
        for ask in asks {
            // One that closed it may have come before.
            let Some(open) = &mut self.open else {
                return;
            };
            let leaves = match (ask, watch.as_deref_mut()) {
                (Ask::Apply, Some(watch)) => open.panel.write_file(live, watch),
                (Ask::Apply, None) => open.panel.applied(Err("there is no config file".into())),
                (Ask::Close, _) => true,
                (Ask::Stay, _) => {
                    self.stay("the user kept the open tool");
                    false
                }
                (Ask::SaveBefore, _) => {
                    self.save_before(live);
                    false
                }
            };
            if leaves {
                self.leave(live, watch.as_deref());
            }
        }
    }

    /// Saves the game as it was before the edits, as a bug report is saved.
    fn save_before<S: ProfileStore, C: HostClock>(&mut self, live: &LiveSession<G, S, C>) {
        let Some(before) = live.before_edits() else {
            return;
        };
        let dir = self.dir.join(crate::bug_report::DEFAULT_DIR);
        match crate::bug_report::write_any(before, &dir, None) {
            Ok(folder) => self.note(
                "Saved the game before the edits",
                folder.display().to_string(),
            ),
            Err(why) => self.note("Not saved", format!("{why:#}")),
        }
    }

    /// Reports the open tool, when something about it changed.
    pub(super) fn tell(&mut self) {
        if let Some(open) = &mut self.open {
            let report = Report::of(&open.name, Status::Open, open.panel.history());
            if open.told.as_ref() != Some(&report) {
                self.mail.post(Post::Tell(report.clone()));
                open.told = Some(report);
            }
        }
    }
}
