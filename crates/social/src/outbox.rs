use crate::{Delivery, Earned, Player, SocialRequest, Unsent};
use game::progress::{Achievement, Report, ScoreTable};
use game::save::SaveStore;
use services::Retry;
use std::collections::{BTreeMap, BTreeSet};

/// How long something that was sent may go without an answer before it counts as not sent.
const ANSWER_MS: u64 = 30_000;
/// How long the next step towards the same achievement waits, unless it is done.
const PACE_MS: u64 = 10_000;
/// How many sends without an answer are remembered, in case it comes late.
const OPEN: usize = 32;

/// Sends on what the players of this device [`Earned`]: one thing at a time, again until their platform has it.
pub(crate) struct Outbox {
    game: String,
    achievements: &'static [Achievement],
    tables: &'static [ScoreTable],
    slots: Box<dyn SaveStore + Send>,
    earned: Earned,
    /// What was sent and not answered yet, by ticket, with the player's key.
    open: BTreeMap<u32, (String, Unsent)>,
    /// The ticket that is waited for, and since when.
    waiting: Option<(u32, u64)>,
    tickets: u32,
    /// What was tried last, so that one thing that keeps failing does not hold up the rest.
    tried: Option<String>,
    /// When each achievement that is not done was last sent.
    paced: BTreeMap<String, u64>,
    /// What the platform will not take in this session.
    refused: BTreeSet<String>,
    /// The last one did not work, so the next waits.
    held: bool,
    sending: Retry,
    /// There may be something to send.
    look: bool,
    /// The document has changes that could not be written yet.
    unsaved: bool,
    /// The written document could not be read, so it must not be replaced.
    unread: bool,
    saving: Retry,
    problems: Vec<String>,
}

impl Outbox {
    pub(crate) fn new(
        game: &str,
        achievements: &'static [Achievement],
        tables: &'static [ScoreTable],
        mut slots: Box<dyn SaveStore + Send>,
    ) -> Outbox {
        let (earned, problem, unread) = match Earned::load(&mut *slots, game, tables) {
            Ok((earned, problem)) => (earned, problem, false),
            Err(why) => (Earned::default(), Some(why), true),
        };
        Outbox {
            game: game.into(),
            achievements,
            tables,
            slots,
            earned,
            open: BTreeMap::new(),
            waiting: None,
            tickets: 0,
            tried: None,
            paced: BTreeMap::new(),
            refused: BTreeSet::new(),
            held: false,
            sending: Retry::after(5_000),
            look: true,
            unsaved: false,
            unread,
            saving: Retry::after(1_000),
            problems: problem.into_iter().collect(),
        }
    }

    pub(crate) fn report(&mut self, report: Report, now_ms: u64) {
        if self.earned.record(report, self.achievements, self.tables) {
            self.look = true;
            self.save(now_ms);
        }
    }

    /// The platform says who is there, perhaps the same as before. What did not work may work now.
    pub(crate) fn player_is(&mut self, player: Option<&Player>, now_ms: u64) {
        match player {
            Some(player) => self.earned.signed_in(&player.key),
            None => self.earned.signed_out(),
        }
        (self.held, self.look) = (false, true);
        let other = |(ticket, _)| {
            let sent = self.open.get(&ticket);
            sent.map(|(key, _)| key) != player.map(|p| &p.key)
        };
        if self.waiting.is_some_and(other) {
            self.waiting = None;
        }
        self.save(now_ms);
    }

    /// Somebody is there whom the platform will not know again.
    pub(crate) fn guest(&mut self, now_ms: u64) {
        self.earned.guest();
        self.waiting = None;
        self.save(now_ms);
    }

    /// The platform is asked again who is there, so nothing is sent and nothing given to anybody until it answers.
    pub(crate) fn ask_again(&mut self) {
        self.earned.ask_again();
    }

    /// Writes the document, or tries again later.
    fn save(&mut self, now_ms: u64) {
        if self.unread {
            return;
        }
        let result = self.earned.save(&mut *self.slots, &self.game);
        let failed = result.is_err();
        if let Err(why) = result {
            self.problems
                .push(format!("what was earned is not saved: {why}"));
        }
        if failed && !std::mem::replace(&mut self.unsaved, failed) {
            self.saving.restart(now_ms);
        }
        self.unsaved = failed;
    }

    /// The platform's answer to a send, which may be one that was given up on.
    pub(crate) fn delivered(&mut self, ticket: u32, delivery: Delivery, now_ms: u64) {
        let Some((key, unsent)) = self.open.remove(&ticket) else {
            return;
        };
        let waited = matches!(self.waiting, Some((waiting, _)) if waiting == ticket);
        match delivery {
            Delivery::Taken => {
                self.earned.taken(&key, &unsent);
                self.save(now_ms);
                self.held &= !waited;
            }
            Delivery::Later(why) => {
                self.problems.push(format!("not sent yet: {why}"));
                if waited {
                    self.hold(now_ms);
                }
            }
            Delivery::Refused(why) => {
                self.problems
                    .push(format!("{} is not sent: {why}", unsent.name()));
                self.refused.insert(unsent.name());
            }
        }
        if waited {
            self.waiting = None;
        }
        self.look = true;
    }

    /// The last one did not work, so the next waits, longer each time.
    fn hold(&mut self, now_ms: u64) {
        self.waiting = None;
        if !std::mem::replace(&mut self.held, true) {
            self.sending.restart(now_ms);
        }
    }

    /// The next thing to send for `player`, if one is due now.
    pub(crate) fn next(&mut self, player: Option<&Player>, now_ms: u64) -> Option<SocialRequest> {
        if self.unsaved && self.saving.due(now_ms) {
            self.save(now_ms);
        }
        if matches!(self.waiting, Some((_, since)) if now_ms - since >= ANSWER_MS) {
            self.hold(now_ms);
        }
        let player = player?.key.clone();
        if !self.look || self.waiting.is_some() || (self.held && !self.sending.due(now_ms)) {
            return None;
        }
        let mut all = self.earned.unsent(self.achievements, self.tables);
        all.retain(|one| !self.refused.contains(&one.name()));
        self.look = !all.is_empty();
        all.retain(|one| {
            let paced = self.paced.get(&one.name());
            one.finished() || paced.is_none_or(|&last| now_ms - last >= PACE_MS)
        });
        let last = all.iter().position(|one| Some(one.name()) == self.tried);
        let at = last.map_or(0, |at| (at + 1) % all.len().max(1));
        if all.is_empty() {
            return None;
        }
        let unsent = all.swap_remove(at);
        self.tickets = self.tickets.wrapping_add(1);
        let ticket = self.tickets;
        self.tried = Some(unsent.name());
        if !unsent.finished() {
            self.paced.insert(unsent.name(), now_ms);
        }
        self.waiting = Some((ticket, now_ms));
        self.open.insert(ticket, (player.clone(), unsent.clone()));
        while self.open.len() > OPEN {
            self.open.pop_first();
        }
        Some(SocialRequest::Send {
            ticket,
            player,
            unsent,
        })
    }

    pub(crate) fn problems(&mut self) -> Vec<String> {
        std::mem::take(&mut self.problems)
    }
}
