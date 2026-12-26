use crate::{
    Delivery, Listing, Page, Player, Row, SocialAnswer, SocialBackend, SocialRequest, Unsent,
};
use game::progress::{Achievement, ScoreTable};
use game::social::{Asked, SocialOutcome};
use services::Sheet;
use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// A platform that is only in this program. Its clones share it, so a test or a host can keep one, choose who signs
/// in and read what arrived. It exists only in debug builds and with the `test-social` feature.
#[derive(Clone, Default)]
pub struct TestSocial(Arc<Mutex<Inner>>);

#[derive(Default)]
struct Inner {
    achievements: &'static [Achievement],
    tables: &'static [ScoreTable],
    player: Option<String>,
    /// What each player has, by name.
    earned: BTreeMap<String, BTreeMap<String, (u32, bool)>>,
    /// The best score of each player in each table.
    scores: BTreeMap<String, BTreeMap<String, i32>>,
    open: Option<Open>,
    offline: bool,
    private: bool,
    answers: VecDeque<SocialAnswer>,
}

/// The sheet over the game.
enum Open {
    SignIn,
    Page(String, Vec<String>),
}

const FREE: &str = "This build has no real platform.";
const NAMES: [&str; 2] = ["Ann", "Bob"];

impl TestSocial {
    /// A platform that knows `achievements` and `tables`, with nobody signed in.
    pub fn new(achievements: &'static [Achievement], tables: &'static [ScoreTable]) -> TestSocial {
        let platform = TestSocial::default();
        let mut inner = platform.inner();
        (inner.achievements, inner.tables) = (achievements, tables);
        drop(inner);
        platform
    }

    /// Signs `name` in, or nobody, as in the system's settings: the game was not asked.
    pub fn player_is(&self, name: Option<&str>) {
        let mut inner = self.inner();
        inner.player = name.map(Into::into);
        inner.say_player();
    }

    /// Cuts the platform off, or brings it back. Offline it still knows who is signed in.
    pub fn offline(&self, offline: bool) {
        self.inner().offline = offline;
    }

    /// The player does not let games see their friends, or does again.
    pub fn private(&self, private: bool) {
        self.inner().private = private;
    }

    /// Enters another player's score, to fill a table.
    pub fn enter(&self, name: &str, table: &str, score: i32) {
        self.inner().enter(name, table, score);
    }

    /// How far `name` came with an achievement, and whether they have it.
    pub fn achievement(&self, name: &str, id: &str) -> Option<(u32, bool)> {
        self.inner().earned.get(name)?.get(id).copied()
    }

    /// The best score of `name` in a table.
    pub fn score(&self, name: &str, table: &str) -> Option<i32> {
        self.inner().scores.get(table)?.get(name).copied()
    }

    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Inner {
    fn say_player(&mut self) {
        let player = self.player.as_ref().map(|name| Player {
            key: format!("test:{name}"),
            name: name.clone(),
        });
        self.answers.push_back(SocialAnswer::Player(player));
    }

    fn end(&mut self, asked: Asked, outcome: SocialOutcome) {
        self.answers
            .push_back(SocialAnswer::Ended { asked, outcome });
    }

    fn table(&self, id: &str) -> Option<&'static ScoreTable> {
        self.tables.iter().find(|table| table.id == id)
    }

    /// False when there is no such table.
    fn enter(&mut self, name: &str, table: &str, score: i32) -> bool {
        let Some(known) = self.table(table) else {
            return false;
        };
        let scores = self.scores.entry(table.into()).or_default();
        let best = scores.entry(name.into()).or_insert(score);
        if known.beats(score, *best) {
            *best = score;
        }
        true
    }

    fn take(&mut self, key: &str, unsent: Unsent) -> Delivery {
        let Some(name) = self.player.clone() else {
            return Delivery::Later("nobody is signed in".into());
        };
        if self.offline {
            return Delivery::Later("offline".into());
        }
        if key != format!("test:{name}") {
            return Delivery::Later("another player".into());
        }
        let known = match unsent {
            Unsent::Score { table, score } => self.enter(&name, &table, score),
            Unsent::Achievement {
                id, progress, done, ..
            } => {
                let known = self.achievements.iter().any(|a| a.id == id);
                if known {
                    let had = self.earned.entry(name).or_default().entry(id).or_default();
                    *had = (had.0.max(progress), had.1 || done);
                }
                known
            }
        };
        if known {
            Delivery::Taken
        } else {
            Delivery::Refused("the platform does not know it".into())
        }
    }

    /// A table's lines, best first.
    fn rows(&self, table: &ScoreTable) -> Vec<Row> {
        let scores = self.scores.get(table.id).into_iter().flatten();
        let mut scores: Vec<_> = scores.collect();
        scores
            .sort_by_key(|&(_, &score)| i64::from(score) * if table.beats(1, 0) { -1 } else { 1 });
        let row = |(at, (name, score)): (usize, (&String, &i32))| Row {
            rank: (at + 1).to_string(),
            name: name.clone(),
            score: score.to_string(),
            you: Some(name) == self.player.as_ref(),
        };
        scores.into_iter().enumerate().map(row).collect()
    }

    fn load(&mut self, ticket: u32, listing: &Listing) {
        let friends = matches!(listing, Listing::Friends(_) | Listing::FriendList);
        let rows = match listing {
            _ if self.offline => Err(SocialOutcome::Failed),
            _ if friends && self.private => Err(SocialOutcome::Denied),
            Listing::Top(table) | Listing::Around(table) | Listing::Friends(table) => {
                let table = self.table(table).ok_or(SocialOutcome::Failed);
                table.map(|table| self.rows(table))
            }
            Listing::FriendList => {
                let others = NAMES.iter().filter(|&&n| Some(n) != self.player.as_deref());
                let row = |name: &&str| Row {
                    name: (*name).into(),
                    ..Row::default()
                };
                Ok(others.map(row).collect())
            }
        };
        self.answers
            .push_back(SocialAnswer::Listed { ticket, rows });
    }

    fn show(&mut self, page: &Page) {
        let line = |row: Row| format!("{}. {}: {}", row.rank, row.name, row.score);
        let has = |a: &Achievement| {
            let earned = self.player.as_ref().and_then(|name| self.earned.get(name));
            let done = earned.and_then(|e| e.get(a.id)).is_some_and(|e| e.1);
            format!("{}: {}", a.title, if done { "yes" } else { "no" })
        };
        let (title, lines) = match page {
            Page::Boards => {
                let titles = self.tables.iter().map(|t| t.title.to_string());
                ("Boards".into(), titles.collect())
            }
            Page::Board(id) => match self.table(id) {
                Some(table) => {
                    let rows = self.rows(table).into_iter().take(10);
                    (table.title.to_string(), rows.map(line).collect())
                }
                None => return self.end(Asked::Show, SocialOutcome::Failed),
            },
            Page::Achievements => {
                let lines = self.achievements.iter().map(has);
                ("Achievements".into(), lines.collect())
            }
            Page::Friends => ("Friends".into(), Vec::new()),
        };
        self.open = Some(Open::Page(title, lines));
        self.answers.push_back(SocialAnswer::Covered(true));
        self.end(Asked::Show, SocialOutcome::Done);
    }
}

impl SocialBackend for TestSocial {
    fn id(&self) -> String {
        "test".into()
    }

    fn begin(&mut self, request: SocialRequest) {
        let mut inner = self.inner();
        match request {
            SocialRequest::Start => inner.say_player(),
            SocialRequest::SignIn if inner.player.is_some() => {
                inner.end(Asked::SignIn, SocialOutcome::Done);
            }
            SocialRequest::SignIn => {
                inner.open = Some(Open::SignIn);
                inner.answers.push_back(SocialAnswer::Covered(true));
            }
            SocialRequest::Send {
                ticket,
                player,
                unsent,
            } => {
                let delivery = inner.take(&player, unsent);
                let answer = SocialAnswer::Sent { ticket, delivery };
                inner.answers.push_back(answer);
            }
            SocialRequest::Show(page) => inner.show(&page),
            SocialRequest::Load { ticket, listing } => inner.load(ticket, &listing),
        }
    }

    fn poll(&mut self) -> Option<SocialAnswer> {
        self.inner().answers.pop_front()
    }

    fn sheet(&self) -> Option<Sheet> {
        let (title, mut lines, choices) = match self.inner().open.as_ref()? {
            Open::SignIn => {
                let names = NAMES.map(|name| format!("Sign in as {name}"));
                let choices = names.into_iter().chain(["Not now".into()]);
                ("Sign in".into(), Vec::new(), choices.collect())
            }
            Open::Page(title, lines) => (title.clone(), lines.clone(), vec!["Close".into()]),
        };
        lines.push(FREE.into());
        Some(Sheet {
            title: format!("Pretend platform: {title}"),
            lines,
            choices,
        })
    }

    fn choose(&mut self, choice: usize) {
        let mut inner = self.inner();
        match inner.open.take() {
            Some(Open::SignIn) => {
                let name = NAMES.get(choice);
                inner.player = name.map(|&name| name.into());
                inner.say_player();
                let outcome = match name {
                    Some(_) => SocialOutcome::Done,
                    None => SocialOutcome::Cancelled,
                };
                inner.end(Asked::SignIn, outcome);
            }
            Some(Open::Page(..)) => {}
            None => return,
        }
        inner.answers.push_back(SocialAnswer::Covered(false));
    }
}
