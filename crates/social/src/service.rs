use crate::outbox::Outbox;
use crate::{Listing, Page, Player, Row, SocialBackend, SocialRequest};
use game::progress::{Achievement, Report, ScoreTable};
use game::save::SaveStore;
use game::social::{self, Asked, List, Screen, SocialOutcome};
use game::{Event, Signal, SignalKind};
use services::{Service, Sheet};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

mod answers;

/// How long a sign-in or a list may take before the game's button is freed.
const PATIENCE_MS: u64 = 2 * 60_000;
/// How long a platform may take to say who is signed in before the game hears that it is unavailable.
const START_MS: u64 = 10_000;
/// How many rows of a list are kept.
const ROWS: usize = 25;

/// The service named `social`: it answers a game's `Social` from a [`SocialBackend`], and sends on what the player
/// earned.
pub struct SocialService {
    tables: &'static [ScoreTable],
    backend: Box<dyn SocialBackend>,
    reach: Reach,
    player: Option<Player>,
    covered: bool,
    rows: Vec<Row>,
    /// The sign-in or the list under way and when it began.
    current: Option<(Asked, u64)>,
    /// The ticket of the last list that was asked for, so that an earlier one that comes late is shown to nobody.
    lists: u32,
    /// State as the game last heard it, so only a change is said.
    said: BTreeMap<SignalKind, i64>,
    results: VecDeque<Signal>,
    outbox: Option<Outbox>,
    problems: Vec<String>,
    logged: BTreeSet<String>,
}

/// Whether the platform has said who is signed in.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reach {
    /// Nothing was asked yet.
    New,
    /// Asked at this time, and still waiting.
    Asked(u64),
    Known,
    Unavailable,
}

impl SocialService {
    /// The service of a game that lists `tables`, on the platform behind `backend`.
    pub fn new(
        tables: &'static [ScoreTable],
        backend: impl SocialBackend + 'static,
    ) -> SocialService {
        SocialService {
            tables,
            backend: Box::new(backend),
            reach: Reach::New,
            player: None,
            covered: false,
            rows: Vec::new(),
            current: None,
            lists: 0,
            said: BTreeMap::new(),
            results: VecDeque::new(),
            outbox: None,
            problems: Vec::new(),
            logged: BTreeSet::new(),
        }
    }

    /// The same service, sending on the `achievements` and scores `game` reports. What each player earned is kept in
    /// `slots`, where the device's own record is too, until their platform has it.
    pub fn sending(
        mut self,
        game: &str,
        achievements: &'static [Achievement],
        slots: impl SaveStore + Send + 'static,
    ) -> SocialService {
        let slots = Box::new(slots);
        self.outbox = Some(Outbox::new(game, achievements, self.tables, slots));
        self
    }

    /// The state the game should have heard, the status last.
    fn state(&self) -> [(SignalKind, i64); 5] {
        let you = self.rows.iter().position(|row| row.you);
        let status = match (self.reach, &self.player) {
            (Reach::New | Reach::Asked(_), _) => 0,
            (Reach::Known, None) => 1,
            (Reach::Known, Some(_)) => 2,
            (Reach::Unavailable, _) => 3,
        };
        [
            (social::ROWS, self.rows.len() as i64),
            (social::YOU, you.map_or(0, |row| row as i64 + 1)),
            (social::COVERED, i64::from(self.covered)),
            (social::BUSY, i64::from(self.current.is_some())),
            (social::STATUS, status),
        ]
    }

    fn table(&self, index: u32) -> Option<String> {
        self.tables.get(index as usize).map(|table| table.id.into())
    }

    /// Starts a sign-in or a list, or answers at once why not.
    fn start(&mut self, asked: Asked, request: Option<SocialRequest>, now_ms: u64) {
        // The game believes it is busy from here on, so it must hear how it stands even if nothing changed.
        self.said.remove(&social::BUSY);
        let signed_in = self.player.is_some();
        match request {
            _ if self.reach != Reach::Known => self.tell(asked, SocialOutcome::Unavailable),
            _ if asked == Asked::SignIn && signed_in => self.tell(asked, SocialOutcome::Done),
            _ if asked != Asked::SignIn && !signed_in => {
                self.tell(asked, SocialOutcome::Unavailable);
            }
            Some(request) if asked == Asked::Show => self.backend.begin(request),
            Some(request) if self.current.is_none() => {
                self.current = Some((asked, now_ms));
                self.backend.begin(request);
            }
            _ => self.tell(asked, SocialOutcome::Failed),
        }
    }

    fn tell(&mut self, asked: Asked, outcome: SocialOutcome) {
        self.results.push_back(Signal {
            kind: social::RESULT,
            id: asked.code(),
            value: outcome.code(),
        });
    }

    /// Notes a problem for the developer's log, each one once.
    fn log(&mut self, problem: String) {
        if self.logged.insert(problem.clone()) {
            self.problems.push(problem);
        }
    }

    /// Everything that happens because time passed.
    fn clock(&mut self, now_ms: u64) {
        if matches!(self.reach, Reach::Asked(since) if now_ms - since >= START_MS) {
            self.reach = Reach::Unavailable;
        }
        if let Some((asked, since)) = self.current
            && now_ms - since >= PATIENCE_MS
        {
            self.current = None;
            self.tell(asked, SocialOutcome::Failed);
        }
    }
}

impl Service for SocialService {
    fn name(&self) -> &'static str {
        "social"
    }

    fn handle(&mut self, event: &Event, now_ms: u64) {
        match event.kind {
            social::SIGN_IN => self.start(Asked::SignIn, Some(SocialRequest::SignIn), now_ms),
            social::SHOW => {
                let page = match Screen::from_code(event.id, event.value) {
                    Some(Screen::Boards) => Some(Page::Boards),
                    Some(Screen::Board(table)) => self.table(table).map(Page::Board),
                    Some(Screen::Achievements) => Some(Page::Achievements),
                    Some(Screen::Friends) => Some(Page::Friends),
                    None => None,
                };
                self.start(Asked::Show, page.map(SocialRequest::Show), now_ms);
            }
            social::LOAD => {
                let listing = match List::from_code(event.id, event.value) {
                    Some(List::Top(table)) => self.table(table).map(Listing::Top),
                    Some(List::Around(table)) => self.table(table).map(Listing::Around),
                    Some(List::Friends(table)) => self.table(table).map(Listing::Friends),
                    Some(List::FriendList) => Some(Listing::FriendList),
                    None => None,
                };
                self.rows.clear();
                self.lists += u32::from(self.current.is_none());
                let ticket = self.lists;
                let load = listing.map(|listing| SocialRequest::Load { ticket, listing });
                self.start(Asked::Load, load, now_ms);
            }
            _ => {}
        }
    }

    fn report(&mut self, report: Report, now_ms: u64) {
        if let Some(outbox) = &mut self.outbox {
            outbox.report(report, now_ms);
        }
    }

    fn poll(&mut self, now_ms: u64) -> Option<Signal> {
        if self.reach == Reach::New {
            self.reach = Reach::Asked(now_ms);
            self.backend.begin(SocialRequest::Start);
        }
        self.listen(now_ms);
        self.clock(now_ms);
        if let Some(outbox) = &mut self.outbox
            && let Some(send) = outbox.next(self.player.as_ref(), now_ms)
        {
            self.backend.begin(send);
        }
        let first = self.said.is_empty().then_some((social::STATUS, 0));
        for (kind, value) in first.into_iter().chain(self.state()) {
            if self.said.insert(kind, value) != Some(value) {
                return Some(Signal { kind, id: 0, value });
            }
        }
        self.results.pop_front()
    }

    fn resumed(&mut self, _: u64) {
        self.outbox.iter_mut().for_each(Outbox::ask_again);
        if self.reach != Reach::New {
            self.backend.begin(SocialRequest::Start);
        }
    }

    fn sheet(&self) -> Option<Sheet> {
        self.backend.sheet()
    }

    fn choose(&mut self, choice: usize) {
        self.backend.choose(choice);
    }

    fn problems(&mut self) -> Vec<String> {
        for problem in self.outbox.iter_mut().flat_map(Outbox::problems) {
            if self.logged.insert(problem.clone()) {
                self.problems.push(problem);
            }
        }
        std::mem::take(&mut self.problems)
    }

    fn text(&self, key: &str, id: u32) -> Option<String> {
        let row = self.rows.get(id as usize);
        match key {
            social::ROW_NAME => row.map(|r| r.name.clone()),
            social::ROW_RANK => row.map(|r| r.rank.clone()),
            social::ROW_SCORE => row.map(|r| r.score.clone()),
            social::PLAYER_NAME => self.player.as_ref().map(|p| p.name.clone()),
            _ => None,
        }
    }
}
